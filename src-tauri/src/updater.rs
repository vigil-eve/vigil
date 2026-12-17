//! Signed, automatic updates (docs/design/SETTINGS.md, "Updates"): checked at start and every
//! 4 hours, downloaded in the background, installed at the next start.
//!
//! The network part is Vigil's own: `latest.json` and the installer come through the Online
//! features gate (online.rs), so with the switch off there is no check and no download. The
//! Tauri updater plugin never makes a request here: it only picks the release for this PC,
//! checks the signature (the public key is in tauri.conf.json) and runs the installer.
//!
//! The downloaded installer waits in `updates` in Vigil's local data folder: `update.exe` and
//! `update.json` (what `latest.json` said). Both are removed before the installer runs, so one
//! that fails is never tried in a loop.

use crate::online::{self, Client, Why};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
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
    !cfg!(debug_assertions) && !key.is_empty()
}

/// At start, before any window: installs the update that waits, if any. The installer closes
/// Vigil, shows a small progress bar and starts the new version; this then does not return.
/// No network, so it also runs with Online features off.
pub fn install_waiting(app: &AppHandle) {
    if !enabled(app) {
        return;
    }
    let Some((info, package)) = Waiting::of(app).and_then(|w| w.take()) else { return };
    if let Some(u) = update(app, info) {
        // Checks the signature again first.
        if let Err(e) = u.install(package) {
            eprintln!("vigil: update {} not installed: {e}", u.version);
        }
    }
}

/// Checks now and every 4 hours, for the life of the app. Switched on again: checks at once.
pub fn run(app: AppHandle) {
    if !enabled(&app) {
        return;
    }
    let _ = std::thread::Builder::new().name("vigil-updates".into()).spawn(move || {
        let mut checked: Option<Instant> = None;
        loop {
            if !online::on() {
                checked = None;
            } else if checked.is_none_or(|t| t.elapsed() >= EVERY) {
                checked = Some(Instant::now());
                // Nothing to say when it fails: the next check tries again.
                let _ = fetch(&app);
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
    fn updated_shows_once_after_a_newer_version() {
        assert_eq!(updated_from(Some("0.1.0"), "0.1.1").as_deref(), Some("0.1.1"));
        assert_eq!(updated_from(Some("0.9.0"), "0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(updated_from(Some("0.1.1"), "0.1.1"), None);
        assert_eq!(updated_from(Some("0.2.0"), "0.1.1"), None, "an older version put back by hand");
        assert_eq!(updated_from(None, "0.1.1"), None, "a first install");
    }
}
