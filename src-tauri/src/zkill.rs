//! The zKillboard window (docs/design/ZKILL_WINDOW.md; owner, 2026-12-23): every zKillboard link
//! in Vigil opens its page here, inside the overlay, built like the External Mapper window
//! (site.rs).
//!
//! - One window, reused: a click shows that page, opening the window if needed.
//! - Opened only by a click: it does not reopen at the next start. It remembers its place and
//!   size (`zkill_rect`).
//! - Two web views: `zkill-bar` (Vigil's own zkill.html, the only one with permissions,
//!   capabilities/zkill-bar.json) and `zkill-page` (zkillboard.com, in no capability, so no IPC).
//! - Navigation stays on zkillboard.com and EVE's sign-in (zKillboard's own login); any other link
//!   opens in the default browser. No downloads; camera, microphone, location and notification
//!   requests denied. Vigil reads nothing from the page.
//! - Addresses are built here from IDs, never taken from a page.
//!
//! The page loads zkillboard.com and whatever that page loads itself; Vigil makes no call for it.
//! Opening it is started by a click, so it is listed in PRIVACY.md but not gated.

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Url};

use crate::site::{self, Site, SIGN_IN_HOST};

pub const WINDOW: &str = "zkill";
pub const BAR: &str = "zkill-bar";
pub const PAGE: &str = "zkill-page";
pub const HOST: &str = "zkillboard.com";

static CREATING: AtomicBool = AtomicBool::new(false);
static FOLDED_FROM: Mutex<Option<u32>> = Mutex::new(None);

pub static SITE: Site = Site {
    window: WINDOW,
    bar: BAR,
    page: PAGE,
    title: "Vigil · zKillboard",
    html: "zkill.html",
    data: "zkill-webview",
    default_size: (1100.0, 760.0),
    min_size: (420.0, 300.0),
    creating: &CREATING,
    folded_from: &FOLDED_FROM,
};

/// A zKillboard page Vigil links to, built from its ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Pilot(u64),
    Corp(u64),
    Kill(u64),
    System(u32),
}

impl Page {
    pub fn url(self) -> Url {
        let path = match self {
            Page::Home => String::new(),
            Page::Pilot(id) => format!("character/{id}/"),
            Page::Corp(id) => format!("corporation/{id}/"),
            Page::Kill(id) => format!("kill/{id}/"),
            Page::System(id) => format!("system/{id}/"),
        };
        Url::parse(&format!("https://{HOST}/{path}")).expect("a zKillboard address")
    }
}

/// May the page go to `url`? zkillboard.com and EVE's sign-in, by https.
pub fn allowed(url: &Url) -> bool {
    site::allowed(url, &[HOST, SIGN_IN_HOST])
}

/// Shows this page in the zKillboard window, opening it if needed, unfolded and in front.
pub fn open(app: &AppHandle, page: Page) {
    let url = page.url();
    let state = app.state::<crate::AppState>();
    if let Ok(mut wanted) = state.zkill_page.lock() {
        *wanted = Some(url.clone());
    }
    match (app.get_window(WINDOW), app.get_webview(PAGE)) {
        (Some(window), Some(view)) => {
            let _ = view.navigate(url);
            if SITE.folded() {
                let _ = SITE.fold(app, false);
                let _ = app.emit_to(tauri::EventTarget::webview(BAR), "vigil-site-unfolded", ());
            }
            // Re-asserting "on top" puts it above Vigil's other always-on-top windows.
            let _ = window.set_always_on_top(true);
            sync(app);
        }
        _ => sync(app),
    }
}

/// Closes the window (its × button). It opens again with the next click on a zKillboard link.
pub fn close(app: &AppHandle) {
    if let Ok(mut wanted) = app.state::<crate::AppState>().zkill_page.lock() {
        *wanted = None;
    }
    sync(app);
}

/// Shows, hides, creates or closes the window: open after a click, the overlay started, not
/// hidden by the hotkey, not stepped aside.
pub fn sync(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let Some(rect) = state.settings.lock().ok().map(|s| s.zkill_rect) else { return };
    let started = state.started.load(std::sync::atomic::Ordering::SeqCst);
    let hidden = state.hidden.load(std::sync::atomic::Ordering::SeqCst);
    let aside = state.aside.load(std::sync::atomic::Ordering::SeqCst);
    let wanted = state.zkill_page.lock().ok().and_then(|w| w.clone());
    match (wanted.filter(|_| started), app.get_window(WINDOW)) {
        (Some(url), None) => SITE.create_later(app, url, vec![HOST.to_owned(), SIGN_IN_HOST.to_owned()], rect, sync),
        (Some(_), Some(w)) => {
            if hidden || aside {
                let _ = w.hide();
            } else if !w.is_visible().unwrap_or(true) {
                let _ = w.show();
            }
        }
        (None, Some(w)) => {
            let _ = w.close();
        }
        (None, None) => {}
    }
}

/// The header's "Open in browser": the page shown now, in the default browser, if it is still
/// on zKillboard (only its address is used, nothing from the page).
pub fn open_in_browser(app: &AppHandle) {
    if let Some(url) = app.get_webview(PAGE).and_then(|p| p.url().ok()).filter(|u| allowed(u) && u.host_str() == Some(HOST)) {
        site::open_outside(app, &url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_built_from_ids() {
        assert_eq!(Page::Pilot(90000001).url().as_str(), "https://zkillboard.com/character/90000001/");
        assert_eq!(Page::Corp(98000001).url().as_str(), "https://zkillboard.com/corporation/98000001/");
        assert_eq!(Page::Kill(123456789).url().as_str(), "https://zkillboard.com/kill/123456789/");
        assert_eq!(Page::System(31001482).url().as_str(), "https://zkillboard.com/system/31001482/");
        assert_eq!(Page::Home.url().as_str(), "https://zkillboard.com/");
    }

    #[test]
    fn navigation_stays_on_zkillboard_and_eve_sign_in() {
        let go = |u: &str| allowed(&Url::parse(u).unwrap());
        assert!(go("https://zkillboard.com/character/90000001/"));
        assert!(go("https://ZKILLBOARD.com/kill/1/"), "host case ignored");
        assert!(go("https://login.eveonline.com/v2/oauth/authorize?state=x"), "zKillboard's own login");
        assert!(go("about:blank"));
        assert!(!go("http://zkillboard.com/"), "https only");
        assert!(!go("https://zkillboard.com.evil.example.com/"));
        assert!(!go("https://evewho.com/character/90000001"), "other sites open in the browser");
        assert!(!go("https://evemaps.dotlan.net/system/Jita"));
        assert!(!go("https://www.zkillboard.com/"), "only the exact host");
    }

    #[test]
    fn the_header_folds_only_its_own_window() {
        assert_eq!(site::by_bar(BAR).map(|s| s.window), Some(WINDOW));
        assert!(site::by_bar(PAGE).is_none(), "the page has no IPC, and is no bar either");
    }
}
