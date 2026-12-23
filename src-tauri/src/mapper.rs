//! The External Mapper window (docs/design/EXTERNAL_MAPPER.md): the pilot's chain mapper web
//! page (Wanderer, Pathfinder, Tripwire…) inside Vigil, so they can paste probe results without
//! switching apps.
//!
//! Built by site.rs, like the zKillboard window. One window, two web views:
//! - `mapper-bar`: Vigil's own page (mapper.html), the header and a thin frame. It is the only
//!   one with permissions (capabilities/mapper-bar.json, by web view label).
//! - `mapper-page`: the remote mapper page. It is in no capability, so it gets no Tauri IPC
//!   (Tauri also refuses IPC from any remote origin no capability names).
//!
//! Vigil reads nothing from the page and stores no mapper key. The page's own sign-in lives in
//! its own web data folder, `mapper-webview` in Vigil's app data. Navigation stays on the
//! mapper's host and EVE's sign-in; anything else opens in the default browser. No downloads;
//! camera, microphone, location and notification requests are denied.

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Url};

#[cfg(test)]
use crate::site;
use crate::site::Site;
pub use crate::site::SIGN_IN_HOST;

pub const WINDOW: &str = "mapper";
pub const BAR: &str = "mapper-bar";
pub const PAGE: &str = "mapper-page";

static CREATING: AtomicBool = AtomicBool::new(false);
static FOLDED_FROM: Mutex<Option<u32>> = Mutex::new(None);

pub static SITE: Site = Site {
    window: WINDOW,
    bar: BAR,
    page: PAGE,
    title: "Vigil · External Mapper",
    html: "mapper.html",
    data: "mapper-webview",
    default_size: (1100.0, 760.0),
    min_size: (420.0, 300.0),
    creating: &CREATING,
    folded_from: &FOLDED_FROM,
};

/// The Mapper URL setting, if it is a usable address: `https://` with a host.
pub fn valid_url(s: &str) -> Option<Url> {
    let url = Url::parse(s.trim()).ok()?;
    (url.scheme() == "https" && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// May the mapper page go to `url`? Only the mapper's own host and EVE's sign-in, by https (the
/// hosts `sync` gives site.rs; this is the rule its tests check).
#[cfg(test)]
pub fn allowed(url: &Url, home: &str) -> bool {
    site::allowed(url, &[home, SIGN_IN_HOST])
}

/// Shows, hides, creates or closes the window to match the settings: open (and a valid URL), the
/// overlay started, not hidden by the hotkey, not stepped aside. A new URL is loaded.
pub fn sync(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let Some(s) = state.settings.lock().ok().map(|s| s.clone()) else { return };
    let started = state.started.load(std::sync::atomic::Ordering::SeqCst);
    let hidden = state.hidden.load(std::sync::atomic::Ordering::SeqCst);
    let aside = state.aside.load(std::sync::atomic::Ordering::SeqCst);
    let url = valid_url(&s.mapper_url);
    let window = app.get_window(WINDOW);
    match (s.mapper_open && started, url, window) {
        (true, Some(url), None) => {
            let home = url.host_str().unwrap_or_default().to_owned();
            if let Ok(mut shown) = state.mapper_url_shown.lock() {
                *shown = url.as_str().to_owned();
            }
            SITE.create_later(app, url, vec![home, SIGN_IN_HOST.to_owned()], s.mapper_rect, sync);
        }
        (true, Some(url), Some(w)) => {
            if hidden || aside {
                let _ = w.hide();
            } else if !w.is_visible().unwrap_or(true) {
                let _ = w.show();
            }
            // A new address in settings: the window opens again on it, with its host as the
            // allowed one.
            if state.mapper_url_shown.lock().is_ok_and(|u| *u != url.as_str()) {
                let _ = w.close();
                sync_later(app);
            }
        }
        (_, _, Some(w)) => {
            let _ = w.close();
        }
        _ => {}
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapper_urls_must_be_https_with_a_host() {
        assert!(valid_url("https://mapper.example.org/map/test-chain").is_some());
        assert!(valid_url("  https://mapper.example.org  ").is_some(), "spaces trimmed");
        assert!(valid_url("http://mapper.example.org").is_none());
        assert!(valid_url("mapper.example.org").is_none());
        assert!(valid_url("file:///C:/x.html").is_none());
        assert!(valid_url("").is_none());
    }

    #[test]
    fn navigation_stays_on_the_mapper_and_eve_sign_in() {
        let home = "mapper.example.org";
        let go = |u: &str| allowed(&Url::parse(u).unwrap(), home);
        assert!(go("https://mapper.example.org/map/other"));
        assert!(go("https://MAPPER.example.org/"), "host case ignored");
        assert!(go("https://login.eveonline.com/v2/oauth/authorize?state=x"));
        assert!(go("about:blank"));
        assert!(!go("http://mapper.example.org/"), "https only");
        assert!(!go("https://evil.example.com/"));
        assert!(!go("https://mapper.example.org.evil.example.com/"));
        assert!(!go("https://discord.com/invite/x"), "other links open in the browser");
    }

}
