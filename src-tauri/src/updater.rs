//! Signed, automatic updates (docs/design/SETTINGS.md, "Updates"): checked at start and every
//! 4 hours, downloaded in the background, then installed when the pilot quits Vigil (without
//! starting it again), with RESTART NOW in Settings › About, or at the next start.
//!
//! The network part is Vigil's own: `latest.json` and the installer come through the Online
//! features gate (online.rs), so with the switch off there is no check and no download. The
//! Tauri updater plugin never makes a request here: it only picks the release for this PC,
//! checks the signature (the public key is in tauri.conf.json) and runs the installer.
//!
//! The downloaded installer waits in `updates` in Vigil's local data folder: `update.exe` and
//! `update.json` (what `latest.json` said). Both are removed before the installer runs, so one
//! that fails is never tried in a loop.
//!
//! Only the power button's quit installs: a Windows shutdown, log-off, crash or killed process
//! never calls it, so an update left waiting then installs at the next start.

use crate::online::{self, Client, Why};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Fixed in every installed copy: it must not change after the first release (CLAUDE.md).
pub const LATEST: &str = "https://github.com/vigil-eve/vigil/releases/latest/download/latest.json";
const EVERY: Duration = Duration::from_secs(4 * 3600);
/// An installer is about 10 MB; anything past this is not one.
const LIMIT: u64 = 200 * 1024 * 1024;

/// Where a downloaded update waits for the next start.
struct Waiting(PathBuf);

impl Waiting {
    fn of(app: &AppHandle) -> Option<Waiting> {
        Some(Waiting(app.path().app_local_data_dir().ok()?.join("updates")))
    }

    fn info(&self) -> PathBuf {
        self.0.join("update.json")
    }

    fn package(&self) -> PathBuf {
        self.0.join("update.exe")
    }

    fn read(&self) -> Option<serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(self.info()).ok()?).ok()
    }

    /// The information goes last: without it there is no update, so half a download never counts.
    fn save(&self, info: &serde_json::Value, package: &[u8]) -> std::io::Result<()> {
        self.clear();
        std::fs::create_dir_all(&self.0)?;
        std::fs::write(self.package(), package)?;
        std::fs::write(self.info(), info.to_string())
    }

    /// The version of a complete download (the information is written last).
    fn version(&self) -> Option<String> {
        let info = self.read()?;
        self.package().is_file().then(|| info["version"].as_str().map(str::to_owned))?
    }

    /// Takes the update out of the folder (removed, whatever happens next).
    fn take(&self) -> Option<(serde_json::Value, Vec<u8>)> {
        let found = self.read().zip(std::fs::read(self.package()).ok());
        self.clear();
        found
    }

    fn clear(&self) {
        let _ = std::fs::remove_file(self.info());
        let _ = std::fs::remove_file(self.package());
    }
}

/// The update `info` describes, if it is newer than this Vigil. No network.
fn update(app: &AppHandle, info: serde_json::Value) -> Option<Update> {
    app.updater_builder().build().ok()?.restore_update(info).ok()?
}

/// Release builds that know the public key. A development build never updates itself.
fn enabled(app: &AppHandle) -> bool {
    let key = app.config().plugins.0.get("updater").and_then(|u| u["pubkey"].as_str()).unwrap_or_default();
    may_update(cfg!(debug_assertions), key)
}

fn may_update(debug_build: bool, public_key: &str) -> bool {
    !debug_build && !public_key.trim().is_empty()
}

/// The waiting update's files, taken out of the folder, when this build may install one. A
/// development build never takes them: they stay, and are never installed.
fn taken(enabled: bool, waiting: &Waiting) -> Option<(serde_json::Value, Vec<u8>)> {
    if enabled { waiting.take() } else { None }
}

pub const NOTHING_WAITING: &str = "No update is waiting.";

/// Installs the update that waits: the installer closes Vigil, shows a small progress bar and,
/// with `restart`, starts the new version. On success this does not return. No network, so it
/// also runs with Online features off. The signature is checked again first.
pub fn install(app: &AppHandle, restart: bool) -> Result<(), String> {
    let (info, package) = Waiting::of(app).and_then(|w| taken(enabled(app), &w)).ok_or(NOTHING_WAITING)?;
    let Some(u) = update(app, info) else { return Err(NOTHING_WAITING.into()) };
    let version = u.version.clone();
    u.restart_after_install(restart).install(package).map_err(|e| {
        let line = format!("update {version} not installed: {e}");
        eprintln!("vigil: {line}");
        line
    })
}

/// At start, before any window: installs the update that waits, if any, and starts Vigil again.
pub fn install_waiting(app: &AppHandle) {
    let _ = install(app, true);
}

/// The version of the verified update that waits, if it is newer than this Vigil and this build
/// may install it. Nothing else from `latest.json` leaves this module.
pub fn waiting(app: &AppHandle) -> Option<String> {
    if !enabled(app) {
        return None;
    }
    let w = Waiting::of(app)?;
    let version = w.version()?;
    update(app, w.read()?).map(|_| version)
}

/// Checks now and every 4 hours, for the life of the app. Switched on again: checks at once.
/// Every 5 s it also tells the windows when the waiting update changes (`vigil-update-ready`:
/// the version, or null once nothing waits), with or without Online features.
pub fn run(app: AppHandle) {
    if !enabled(&app) {
        return;
    }
    let _ = std::thread::Builder::new().name("vigil-updates".into()).spawn(move || {
        let mut checked: Option<Instant> = None;
        let mut told: Option<String> = None;
        loop {
            if !online::on() {
                checked = None;
            } else if checked.is_none_or(|t| t.elapsed() >= EVERY) {
                checked = Some(Instant::now());
                // Nothing to say when it fails: the next check tries again.
                let _ = fetch(&app);
            }
            let now = waiting(&app);
            if now != told {
                let _ = app.emit("vigil-update-ready", &now);
                told = now;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// Downloads the newest version if it is newer than this one and not waiting already.
fn fetch(app: &AppHandle) -> Option<()> {
    let waiting = Waiting::of(app)?;
    let client = Client::new()?;
    let latest = client.get(LATEST).send(Why::Background).ok().filter(|r| r.ok())?;
    let info: serde_json::Value = serde_json::from_str(&latest.body).ok()?;
    let new = update(app, info.clone())?;
    if waiting.read().is_some_and(|w| w["version"] == info["version"]) {
        return None;
    }
    let package = client.get(new.download_url.as_str()).send_file(Why::Background, LIMIT).ok()?;
    new.verify(&package).ok()?;
    waiting.save(&info, &package).ok()
}

/// "0.1.1", when this start is the first of a newer version than `last`.
pub fn updated_from(last: Option<&str>, now: &str) -> Option<String> {
    let parts = |v: &str| v.split('.').map(|n| n.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    (parts(last?)? < parts(now)?).then(|| now.to_owned())
}

/// Used by the tests of online.rs too: the hosts of the first request.
#[cfg(test)]
pub fn config_endpoints() -> Vec<String> {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    serde_json::from_value(conf["plugins"]["updater"]["endpoints"].clone()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_the_one_in_the_config_and_the_instructions() {
        assert_eq!(config_endpoints(), [LATEST]);
        assert!(include_str!("../../CLAUDE.md").contains(LATEST));
    }

    /// Per user, so no update asks for admin rights; signed for the version it announces.
    #[test]
    fn the_installer_needs_no_admin_rights() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["bundle"]["targets"], serde_json::json!(["nsis"]), "an MSI would need admin rights");
        assert_eq!(conf["bundle"]["windows"]["nsis"]["installMode"], "currentUser");
        assert_eq!(conf["plugins"]["updater"]["requireSignedVersion"], true);
        assert!(conf["plugins"]["updater"].get("dangerousInsecureTransportProtocol").is_none());
    }

    #[test]
    fn a_waiting_update_is_taken_once_and_half_a_download_never_counts() {
        let dir = std::env::temp_dir().join(format!("vigil-updates-{}", std::process::id()));
        let w = Waiting(dir.clone());
        assert!(w.take().is_none());
        let info = serde_json::json!({ "version": "0.1.1" });
        w.save(&info, b"installer").unwrap();
        assert_eq!(w.read().unwrap()["version"], "0.1.1");
        assert_eq!(w.take(), Some((info.clone(), b"installer".to_vec())));
        assert!(w.take().is_none(), "never tried twice");
        assert!(!w.package().exists());
        std::fs::write(w.package(), b"half").unwrap();
        assert!(w.take().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_verified_download_is_ready_with_its_version_and_half_a_download_never_is() {
        let dir = std::env::temp_dir().join(format!("vigil-ready-{}", std::process::id()));
        let w = Waiting(dir.clone());
        assert_eq!(w.version(), None);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(w.package(), b"half").unwrap();
        assert_eq!(w.version(), None, "the installer alone is half a download");
        w.save(&serde_json::json!({ "version": "0.2.0", "signature": "s", "platforms": {} }), b"installer").unwrap();
        assert_eq!(w.version().as_deref(), Some("0.2.0"));
        std::fs::remove_file(w.package()).unwrap();
        assert_eq!(w.version(), None, "the information alone is not an update either");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Quit and the next start both go through `taken`: whichever comes first installs, the
    /// other finds nothing; with nothing waiting, quit only exits.
    #[test]
    fn quit_installs_a_waiting_update_once_and_a_development_build_never() {
        let dir = std::env::temp_dir().join(format!("vigil-quit-{}", std::process::id()));
        let w = Waiting(dir.clone());
        assert!(taken(true, &w).is_none(), "nothing waiting: quit is a plain exit");
        w.save(&serde_json::json!({ "version": "0.2.0" }), b"installer").unwrap();
        assert!(taken(false, &w).is_none(), "a development build never installs");
        assert!(w.version().is_some(), "and leaves the files alone");
        assert_eq!(taken(true, &w).map(|t| t.1), Some(b"installer".to_vec()), "quit takes it");
        assert!(taken(true, &w).is_none(), "the next start finds nothing");
        assert!(!w.info().exists() && !w.package().exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_development_build_never_updates_itself() {
        assert!(!may_update(true, "a public key"));
        assert!(!may_update(false, ""), "a build without the public key");
        assert!(may_update(false, "a public key"));
    }

    #[test]
    fn updated_shows_once_after_a_newer_version() {
        assert_eq!(updated_from(Some("0.1.0"), "0.1.1").as_deref(), Some("0.1.1"));
        assert_eq!(updated_from(Some("0.9.0"), "0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(updated_from(Some("0.1.1"), "0.1.1"), None);
        assert_eq!(updated_from(Some("0.2.0"), "0.1.1"), None, "an older version put back by hand");
        assert_eq!(updated_from(None, "0.1.1"), None, "a first install");
    }
}
