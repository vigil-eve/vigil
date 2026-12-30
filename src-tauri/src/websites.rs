//! External Websites (docs/design/EXTERNAL_WEBSITES.md; owner, 2026-12-29): up to four websites
//! the pilot chooses in Settings › External Websites, each opened by its own tab on top of the
//! main tile, in a window built like the External Mapper's (site.rs).
//!
//! - One window per website: `site-1` … `site-4`, each with Vigil's header page `site-N-bar` (the
//!   only one with permissions, capabilities/website-bars.json, by web view label) and the remote
//!   page `site-N-page` (in no capability, so no Tauri IPC).
//! - Each website has its own web data folder, `site-N-webview` in Vigil's app data, so it keeps
//!   its own sign-in. Settings › Files and data › CLEAR WEBSITE SIGN-INS deletes these four (the
//!   External Mapper's and zKillboard's are left alone).
//! - Navigation stays on the address's host and EVE's sign-in; anything else opens in the default
//!   browser. No downloads; camera, microphone, location and notification requests denied. Vigil
//!   reads nothing from the page.
//! - The address is read from the settings here; a page never gives Vigil an address.
//! - Opened by the pilot's click (listed in PRIVACY.md, not gated); like the mapper, an open
//!   window reopens at the next start only while Online features is on.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use serde::{Deserialize, Deserializer, Serialize};
use tauri::{AppHandle, Manager, Url};

use crate::settings::Settings;
#[cfg(test)]
use crate::site;
use crate::site::{Site, SIGN_IN_HOST};

/// How many websites.
pub const COUNT: usize = 4;

/// The tab colours: name, border / lit colour, dark fill at rest (as in src/sitetabs.ts).
pub const COLOURS: [(&str, &str, &str); 8] = [
    ("cyan", "#3fc6d8", "#0e3b44"),
    ("green", "#4fd08a", "#16422c"),
    ("amber", "#f5b94e", "#4a3a14"),
    ("red", "#e06a5a", "#4a1e19"),
    ("violet", "#a88bf0", "#33285a"),
    ("blue", "#5aa2f0", "#1a3352"),
    ("pink", "#e07ab8", "#4a2140"),
    ("grey", "#9aa8ad", "#2a3438"),
];

/// Website 1 to 4's colour until the pilot picks one.
pub const DEFAULT_COLOURS: [&str; COUNT] = ["cyan", "green", "amber", "violet"];

/// The red line under an address that cannot be saved.
pub const BAD_ADDRESS: &str = "The address must start with https://";

/// One website in the settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Website {
    /// `https://` with a host, or empty (no tab).
    pub url: String,
    /// Up to 3 capitals or digits; empty: from the address's host.
    pub letters: String,
    /// One of `COLOURS`.
    pub colour: String,
    /// The window is open (it opens again at the next start while Online features is on).
    pub open: bool,
    /// The window's place and size: x, y, width, height in physical pixels.
    pub rect: Option<(i32, i32, u32, u32)>,
}

impl Default for Website {
    fn default() -> Self {
        Website::coloured(DEFAULT_COLOURS[0])
    }
}

impl Website {
    fn coloured(colour: &str) -> Website {
        Website { url: String::new(), letters: String::new(), colour: colour.into(), open: false, rect: None }
    }

    /// The tab's letters: the ones set, else the host's first three letters or digits.
    pub fn shown_letters(&self) -> String {
        if !self.letters.is_empty() {
            return self.letters.clone();
        }
        valid_url(&self.url).and_then(|u| u.host_str().map(|h| clean_letters(h.strip_prefix("www.").unwrap_or(h)))).unwrap_or_default()
    }

    /// Border / lit colour and dark fill.
    pub fn palette(&self) -> (&'static str, &'static str) {
        COLOURS.iter().find(|c| c.0 == self.colour).map(|c| (c.1, c.2)).unwrap_or((COLOURS[0].1, COLOURS[0].2))
    }
}

/// The four websites with their default colours.
pub fn defaults() -> [Website; COUNT] {
    DEFAULT_COLOURS.map(Website::coloured)
}

/// Reads the four websites from a settings file: a missing, short or broken list gives the
/// defaults for what is missing (never fails, so the other settings always load). What was
/// edited by hand is cleaned as if typed in Settings.
pub fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<[Website; COUNT], D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let list = value.as_array().cloned().unwrap_or_default();
    let mut out = defaults();
    for (i, w) in out.iter_mut().enumerate() {
        let Some(serde_json::Value::Object(fields)) = list.get(i) else { continue };
        // Over this website's defaults, so a missing field keeps its own default colour.
        let mut v = serde_json::to_value(&*w).unwrap_or_default();
        if let serde_json::Value::Object(base) = &mut v {
            base.extend(fields.clone());
        }
        let Ok(mut read) = serde_json::from_value::<Website>(v) else { continue };
        read.url = read.url.trim().to_owned();
        if valid_url(&read.url).is_none() {
            read.url.clear();
            read.open = false;
        }
        read.letters = clean_letters(&read.letters);
        if !COLOURS.iter().any(|c| c.0 == read.colour) {
            read.colour = DEFAULT_COLOURS[i].into();
        }
        *w = read;
    }
    Ok(out)
}

/// A usable address: `https://` with a host (the Mapper URL's rule).
pub fn valid_url(s: &str) -> Option<Url> {
    crate::mapper::valid_url(s)
}

/// Tab letters as saved: letters and digits only, capitals, at most 3.
pub fn clean_letters(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).take(3).map(|c| c.to_ascii_uppercase()).collect()
}

/// Changes one website (Settings, its tab, its window's header) and checks it: the address is
/// `https://` with a host or empty, the letters are cleaned, the colour is one of the eight. An
/// empty address closes the window. Only `url`, `letters`, `colour`, `open` and `rect` are read.
pub fn apply(settings: &Settings, index: usize, patch: serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
    let current = settings.websites.get(index).ok_or("no such website")?;
    let mut value = serde_json::to_value(current).map_err(|e| e.to_string())?;
    if let serde_json::Value::Object(fields) = &mut value {
        fields.extend(patch.into_iter().filter(|(k, _)| matches!(k.as_str(), "url" | "letters" | "colour" | "open" | "rect")));
    }
    let mut w: Website = serde_json::from_value(value).map_err(|e| e.to_string())?;
    w.url = w.url.trim().to_owned();
    if !w.url.is_empty() && valid_url(&w.url).is_none() {
        return Err(BAD_ADDRESS.into());
    }
    if w.url.is_empty() {
        w.open = false;
    }
    w.letters = clean_letters(&w.letters);
    if !COLOURS.iter().any(|c| c.0 == w.colour) {
        return Err("no such colour".into());
    }
    let mut next = settings.clone();
    next.websites[index] = w;
    Ok(next)
}

// ---- the windows ------------------------------------------------------------------------------

static CREATING: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
static FOLDED_FROM: [Mutex<Option<u32>>; COUNT] = [const { Mutex::new(None) }; COUNT];
/// The address each window was opened on (a new one in settings opens it again).
static SHOWN: Mutex<[String; COUNT]> = Mutex::new([const { String::new() }; COUNT]);

macro_rules! website_site {
    ($i:literal, $n:literal) => {
        Site {
            window: concat!("site-", $n),
            bar: concat!("site-", $n, "-bar"),
            page: concat!("site-", $n, "-page"),
            title: concat!("Vigil · Website ", $n),
            html: "website.html",
            data: concat!("site-", $n, "-webview"),
            default_size: (1100.0, 760.0),
            min_size: (420.0, 300.0),
            creating: &CREATING[$i],
            folded_from: &FOLDED_FROM[$i],
        }
    };
}

/// The four website windows, in Settings order.
pub static SITES: [Site; COUNT] = [website_site!(0, "1"), website_site!(1, "2"), website_site!(2, "3"), website_site!(3, "4")];

/// Which website a header page (`site-N-bar`) belongs to.
pub fn index_of_bar(label: &str) -> Option<usize> {
    SITES.iter().position(|s| s.bar == label)
}

/// May website `w`'s page go to `url`? Its own host and EVE's sign-in, by https (the hosts
/// `sync` gives site.rs; this is the rule its tests check).
#[cfg(test)]
pub fn allowed(url: &Url, w: &Website) -> bool {
    let home = valid_url(&w.url).and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    !home.is_empty() && site::allowed(url, &[&home, SIGN_IN_HOST])
}

/// Shows, hides, creates or closes each window to match the settings: open (and a valid
/// address), the overlay started, not hidden by the hotkey, not stepped aside. A new address is
/// loaded (the window opens again on it, with its host as the allowed one).
pub fn sync(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let Some(s) = state.settings.lock().ok().map(|s| s.clone()) else { return };
    let started = state.started.load(std::sync::atomic::Ordering::SeqCst);
    let hidden = state.hidden.load(std::sync::atomic::Ordering::SeqCst);
    let aside = state.aside.load(std::sync::atomic::Ordering::SeqCst);
    let mut again = false;
    for (i, (site, w)) in SITES.iter().zip(&s.websites).enumerate() {
        let url = valid_url(&w.url);
        match (w.open && started, url, app.get_window(site.window)) {
            (true, Some(url), None) => {
                let home = url.host_str().unwrap_or_default().to_owned();
                if let Ok(mut shown) = SHOWN.lock() {
                    shown[i] = url.as_str().to_owned();
                }
                site.create_later(app, url, vec![home, SIGN_IN_HOST.to_owned()], w.rect, sync);
            }
            (true, Some(url), Some(win)) => {
                if hidden || aside {
                    let _ = win.hide();
                } else if !win.is_visible().unwrap_or(true) {
                    let _ = win.show();
                }
                if SHOWN.lock().is_ok_and(|u| u[i] != url.as_str()) {
                    let _ = win.close();
                    again = true;
                }
            }
            (_, _, Some(win)) => {
                let _ = win.close();
            }
            _ => {}
        }
    }
    if again {
        sync_later(app);
    }
}

/// Runs `sync` again shortly (after a window has finished closing).
fn sync_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let inner = app.clone();
        let _ = app.run_on_main_thread(move || sync(&inner));
    });
}

/// The four web data folders.
pub fn data_dirs(app: &AppHandle) -> Vec<PathBuf> {
    SITES.iter().map(|s| s.data_dir(app)).collect()
}

/// Deletes these folders, waiting for WebView2 to let go of them after their windows closed
/// (up to about 5 s). Returns how many were deleted; an error if one is still in use.
pub fn delete_dirs(dirs: &[PathBuf]) -> Result<usize, String> {
    let mut deleted = 0;
    for dir in dirs {
        let mut tries = 0;
        loop {
            if !dir.exists() {
                break;
            }
            match std::fs::remove_dir_all(dir) {
                Ok(()) => {
                    deleted += 1;
                    break;
                }
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                Err(_) => return Err("A website's sign-in is still in use: try again in a moment.".into()),
            }
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(url: &str) -> Website {
        Website { url: url.into(), ..Website::default() }
    }

    fn patch(v: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn addresses_must_be_https_with_a_host() {
        let s = Settings::default();
        let ok = apply(&s, 0, patch(serde_json::json!({ "url": "  https://maps.example.org/region/Test  " }))).unwrap();
        assert_eq!(ok.websites[0].url, "https://maps.example.org/region/Test", "trimmed");
        for bad in ["http://maps.example.org", "maps.example.org", "file:///C:/x.html", "javascript:alert(1)", "data:text/html,x", "https://"] {
            assert_eq!(apply(&s, 0, patch(serde_json::json!({ "url": bad }))), Err(BAD_ADDRESS.into()), "{bad}");
        }
        assert!(apply(&s, 4, patch(serde_json::json!({ "url": "https://maps.example.org" }))).is_err(), "only four");
    }

    #[test]
    fn emptying_the_address_closes_the_window() {
        let mut s = Settings::default();
        s.websites[1] = Website { url: "https://maps.example.org".into(), open: true, ..Website::coloured("green") };
        let next = apply(&s, 1, patch(serde_json::json!({ "url": "" }))).unwrap();
        assert_eq!(next.websites[1].url, "");
        assert!(!next.websites[1].open);
        assert_eq!(next.websites[1].colour, "green", "the rest stays");
        assert_eq!(next.websites[0], s.websites[0], "the other websites stay");
    }

    #[test]
    fn letters_become_three_capitals_or_digits() {
        assert_eq!(clean_letters("dot"), "DOT");
        assert_eq!(clean_letters("a-b c9z"), "ABC");
        assert_eq!(clean_letters("z1"), "Z1");
        assert_eq!(clean_letters("éé!"), "");
        let s = Settings::default();
        assert_eq!(apply(&s, 2, patch(serde_json::json!({ "letters": "w h 2 x" }))).unwrap().websites[2].letters, "WH2");
    }

    #[test]
    fn blank_letters_come_from_the_host() {
        assert_eq!(site("https://maps.example.org/x").shown_letters(), "MAP");
        assert_eq!(site("https://www.example.org").shown_letters(), "EXA", "without www.");
        assert_eq!(site("https://q-1.example.org").shown_letters(), "Q1E");
        assert_eq!(Website { letters: "DOT".into(), ..site("https://maps.example.org") }.shown_letters(), "DOT");
        assert_eq!(site("").shown_letters(), "");
    }

    #[test]
    fn colours_are_one_of_the_eight() {
        let s = Settings::default();
        assert_eq!(s.websites.iter().map(|w| w.colour.as_str()).collect::<Vec<_>>(), DEFAULT_COLOURS);
        assert_eq!(apply(&s, 0, patch(serde_json::json!({ "colour": "pink" }))).unwrap().websites[0].colour, "pink");
        assert!(apply(&s, 0, patch(serde_json::json!({ "colour": "#ff0000" }))).is_err());
        assert_eq!(site("https://x.example.org").palette(), ("#3fc6d8", "#0e3b44"));
    }

    #[test]
    fn only_the_website_fields_are_read() {
        let s = Settings::default();
        let next = apply(&s, 0, patch(serde_json::json!({ "open": true, "url": "https://x.example.org", "locked": true }))).unwrap();
        assert!(next.websites[0].open);
        assert!(!next.locked, "a patch for one website cannot change other settings");
    }

    #[test]
    fn older_or_broken_files_load_four_empty_websites() {
        let dir = std::env::temp_dir().join(format!("vigil-websites-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"locked": true}"#).unwrap();
        let s = Settings::load(&path);
        assert!(s.locked);
        assert_eq!(s.websites, defaults());
        std::fs::write(&path, r#"{"locked": true, "websites": [{"url": "https://maps.example.org", "letters": "do t!", "colour": "teal", "open": true}, 7]}"#).unwrap();
        let s = Settings::load(&path);
        assert!(s.locked, "a short or broken list never loses the other settings");
        assert_eq!(s.websites[0].letters, "DOT");
        assert_eq!(s.websites[0].colour, "cyan", "an unknown colour: the default");
        assert!(s.websites[0].open);
        assert_eq!(&s.websites[1..], &defaults()[1..]);
        std::fs::write(&path, r#"{"websites": [{"url": "http://maps.example.org", "open": true}], "online_features": true}"#).unwrap();
        assert_eq!(Settings::load(&path).websites[0], defaults()[0], "an address edited by hand is checked too");
        std::fs::write(&path, r#"{"websites": [{"url": "https://maps.example.org", "open": true}], "online_features": false}"#).unwrap();
        assert!(!Settings::load(&path).websites[0].open, "Online features off: no window reopens by itself");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn navigation_stays_on_the_website_and_eve_sign_in() {
        let w = site("https://maps.example.org/region/Test");
        let go = |u: &str| allowed(&Url::parse(u).unwrap(), &w);
        assert!(go("https://maps.example.org/system/Other"));
        assert!(go("https://MAPS.example.org/"), "host case ignored");
        assert!(go("https://login.eveonline.com/v2/oauth/authorize?state=x"));
        assert!(go("about:blank"));
        assert!(!go("http://maps.example.org/"), "https only");
        assert!(!go("https://example.org/"), "not the parent domain");
        assert!(!go("https://maps.example.org.evil.example.com/"));
        assert!(!go("https://other.example.net/"), "other links open in the browser");
        assert!(!allowed(&Url::parse("https://maps.example.org/").unwrap(), &site("")), "no address, nothing allowed");
    }

    #[test]
    fn four_windows_each_with_its_own_data_folder() {
        let labels: Vec<_> = SITES.iter().map(|s| (s.window, s.bar, s.page, s.data)).collect();
        assert_eq!(labels[0], ("site-1", "site-1-bar", "site-1-page", "site-1-webview"));
        assert_eq!(labels[3], ("site-4", "site-4-bar", "site-4-page", "site-4-webview"));
        let mut data: Vec<_> = SITES.iter().map(|s| s.data).chain([crate::mapper::SITE.data, crate::zkill::SITE.data]).collect();
        data.sort();
        data.dedup();
        assert_eq!(data.len(), 6, "never shared with each other, the mapper or zKillboard");
        assert_eq!(index_of_bar("site-3-bar"), Some(2));
        assert_eq!(index_of_bar("site-3-page"), None);
        assert_eq!(index_of_bar("mapper-bar"), None);
    }

    #[test]
    fn clearing_deletes_only_the_folders_given() {
        let root = std::env::temp_dir().join(format!("vigil-clear-{}", std::process::id()));
        let (a, b, keep) = (root.join("site-1-webview"), root.join("site-2-webview"), root.join("mapper-webview"));
        for d in [&a, &keep] {
            std::fs::create_dir_all(d.join("Default")).unwrap();
            std::fs::write(d.join("Default").join("Cookies"), "x").unwrap();
        }
        assert_eq!(delete_dirs(&[a.clone(), b.clone()]), Ok(1), "a missing folder is fine");
        assert!(!a.exists());
        assert!(keep.join("Default").join("Cookies").exists(), "the mapper's is left alone");
        let _ = std::fs::remove_dir_all(&root);
    }
}
