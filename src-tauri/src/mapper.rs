//! The External Mapper window (docs/design/EXTERNAL_MAPPER.md): the pilot's chain mapper web
//! page (Wanderer, Pathfinder, Tripwire…) inside Vigil, so they can paste probe results without
//! switching apps.
//!
//! One window, two web views:
//! - `mapper-bar`: Vigil's own page (mapper.html), the header and a thin frame. It is the only
//!   one with permissions (capabilities/mapper-bar.json, by web view label).
//! - `mapper-page`: the remote mapper page. It is in no capability, so it gets no Tauri IPC
//!   (Tauri also refuses IPC from any remote origin no capability names).
//!
//! Vigil reads nothing from the page and stores no mapper key. The page's own sign-in lives in
//! its own web data folder, `mapper-webview` in Vigil's app data. Navigation stays on the
//! mapper's host and EVE's sign-in; anything else opens in the default browser. No downloads;
//! camera, microphone, location and notification requests are denied.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalSize, Url, WebviewUrl};

use crate::settings::Settings;

pub const WINDOW: &str = "mapper";
pub const BAR: &str = "mapper-bar";
pub const PAGE: &str = "mapper-page";
/// EVE's sign-in, which mappers use.
pub const SIGN_IN_HOST: &str = "login.eveonline.com";
/// Header height and frame width around the page (logical px), as in mapper.css.
const HEADER: f64 = 30.0;
const FRAME: f64 = 4.0;
const DEFAULT_SIZE: (f64, f64) = (1100.0, 760.0);
const MIN_SIZE: (f64, f64) = (420.0, 300.0);
/// The window is being made (on its own thread).
static CREATING: AtomicBool = AtomicBool::new(false);
/// Folded to its header (a double click on it): the full height (physical px) to come back to.
/// For this window only: a new window opens unfolded.
static FOLDED_FROM: Mutex<Option<u32>> = Mutex::new(None);

/// The Mapper URL setting, if it is a usable address: `https://` with a host.
pub fn valid_url(s: &str) -> Option<Url> {
    let url = Url::parse(s.trim()).ok()?;
    (url.scheme() == "https" && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// May the mapper page go to `url`? Only the mapper's own host and EVE's sign-in, by https.
pub fn allowed(url: &Url, home: &str) -> bool {
    if url.scheme() == "about" {
        return true;
    }
    url.scheme() == "https" && url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(home) || h.eq_ignore_ascii_case(SIGN_IN_HOST))
}

/// The page's own web data folder (its sign-in), apart from Vigil's other windows.
pub fn data_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_default().join("mapper-webview")
}

/// A link the page may not follow: the pilot's default browser, http(s) only.
fn open_outside(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        use tauri_plugin_opener::OpenerExt;
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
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
            // Made on its own thread: on Windows, making a window or web view from a synchronous
            // command or event handler (the main thread) deadlocks (Tauri's docs, WebView2 issue),
            // which left a white window with no header.
            if CREATING.swap(true, Ordering::SeqCst) {
                return;
            }
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(_e) = create(&app, &s, url) {
                    #[cfg(debug_assertions)]
                    eprintln!("vigil: mapper window: {_e}");
                }
                CREATING.store(false, Ordering::SeqCst);
                // Settings may have changed meanwhile (closed, stepped aside, another address).
                let again = app.clone();
                let _ = app.run_on_main_thread(move || sync(&again));
            });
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

fn create(app: &AppHandle, s: &Settings, url: Url) -> tauri::Result<()> {
    *FOLDED_FROM.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let home = url.host_str().unwrap_or_default().to_owned();
    if let Ok(mut shown) = app.state::<crate::AppState>().mapper_url_shown.lock() {
        *shown = url.as_str().to_owned();
    }
    let mut builder = tauri::window::WindowBuilder::new(app, WINDOW)
        .title("Vigil · External Mapper")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    if s.mapper_rect.is_none() {
        builder = builder.center();
    }
    let window = builder.build()?;
    if let Some((x, y, w, h)) = s.mapper_rect {
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        let _ = window.set_size(tauri::PhysicalSize::new(w, h));
    }
    let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);

    // Vigil's header and frame: the whole window, under the page.
    window.add_child(
        tauri::webview::WebviewBuilder::new(BAR, WebviewUrl::App("mapper.html".into())),
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(size.width, size.height),
    )?;

    // The mapper page, in its own data folder, with the navigation, window and download rules.
    let (nav_app, nav_home) = (app.clone(), home.clone());
    let (win_app, win_home) = (app.clone(), home.clone());
    let page = tauri::webview::WebviewBuilder::new(PAGE, WebviewUrl::External(url))
        .data_directory(data_dir(app))
        .devtools(cfg!(debug_assertions))
        .on_navigation(move |u| {
            let ok = allowed(u, &nav_home);
            if !ok {
                open_outside(&nav_app, u);
            }
            ok
        })
        .on_new_window(move |u, _| {
            // Allowed hosts load in the page itself; anything else in the default browser.
            if allowed(&u, &win_home) {
                if let Some(page) = win_app.get_webview(PAGE) {
                    let _ = page.navigate(u);
                }
            } else {
                open_outside(&win_app, &u);
            }
            tauri::webview::NewWindowResponse::Deny
        })
        .on_download(|_, _| false);
    let (x, y, w, h) = page_bounds(size.width, size.height);
    let page = window.add_child(page, LogicalPosition::new(x, y), LogicalSize::new(w, h))?;
    deny_permissions(&page);

    // Keep the two web views laid out as the window is resized.
    let resized = window.clone();
    window.on_window_event(move |e| {
        if let tauri::WindowEvent::Resized(_) = e {
            layout(&resized);
        }
    });
    Ok(())
}

/// The page's place inside the window (logical px): under the header, inside the frame.
pub fn page_bounds(width: f64, height: f64) -> (f64, f64, f64, f64) {
    (FRAME, HEADER, (width - 2.0 * FRAME).max(1.0), (height - HEADER - FRAME).max(1.0))
}

/// The folded window's height (physical px): the header and the frame's border under it.
pub fn folded_height(scale: f64) -> u32 {
    ((HEADER + 1.0) * scale).ceil() as u32
}

/// Only Vigil's own header page may fold the window (the remote page has no IPC at all).
pub fn may_fold(webview_label: &str) -> bool {
    webview_label == BAR
}

/// Folds the window to its header, or unfolds it. Folded: the mapper page is hidden (not closed
/// or reloaded, so it stays loaded and signed in), the minimum height is lifted and the window
/// keeps its width and place. Unfolded: the height it had, then the page laid out and shown.
/// Hiding and showing the window (hotkey, stepping aside) keep the page as it is, so a folded
/// window comes back folded.
pub fn fold(app: &AppHandle, folded: bool) -> tauri::Result<()> {
    let (Some(window), Some(page)) = (app.get_window(WINDOW), app.get_webview(PAGE)) else { return Ok(()) };
    let size = window.inner_size()?;
    let mut from = FOLDED_FROM.lock().unwrap_or_else(|e| e.into_inner());
    if folded {
        if from.is_some() {
            return Ok(());
        }
        *from = Some(size.height);
        page.hide()?;
        window.set_min_size(Some(LogicalSize::new(MIN_SIZE.0, 1.0)))?;
        window.set_size(PhysicalSize::new(size.width, folded_height(window.scale_factor()?)))?;
    } else {
        let Some(height) = from.take() else { return Ok(()) };
        window.set_size(PhysicalSize::new(size.width, height))?;
        window.set_min_size(Some(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1)))?;
        layout(&window);
        page.show()?;
    }
    Ok(())
}

fn layout(window: &tauri::Window) {
    let Ok(scale) = window.scale_factor() else { return };
    let Ok(size) = window.inner_size().map(|s| s.to_logical::<f64>(scale)) else { return };
    let app = window.app_handle();
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.set_bounds(tauri::Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(size.width, size.height).into() });
    }
    if let Some(page) = app.get_webview(PAGE) {
        let (x, y, w, h) = page_bounds(size.width, size.height);
        let _ = page.set_bounds(tauri::Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w, h).into() });
    }
}

/// Camera, microphone, location, notifications and the rest: denied. Reading the clipboard is
/// left to WebView2's own question to the pilot, so a mapper's "paste" button can still work
/// (pasting with Ctrl+V needs no permission at all).
fn deny_permissions(page: &tauri::Webview) {
    #[cfg(windows)]
    {
        let _ = page.with_webview(|pw| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_STATE_DENY,
            };
            use webview2_com::PermissionRequestedEventHandler;
            let Ok(core) = pw.controller().CoreWebView2() else { return };
            let handler = PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    args.PermissionKind(&mut kind)?;
                    if kind != COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                }
                Ok(())
            }));
            let mut token = 0i64;
            let _ = core.add_PermissionRequested(&handler, &mut token);
        });
    }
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

    #[test]
    fn the_page_sits_under_the_header_inside_the_frame() {
        assert_eq!(page_bounds(1100.0, 760.0), (4.0, 30.0, 1092.0, 726.0));
    }

    #[test]
    fn folded_is_the_header_and_its_border() {
        assert_eq!(folded_height(1.0), 31);
        assert_eq!(folded_height(1.25), 39, "38.75 rounded up: the border is never cut");
        assert_eq!(folded_height(1.5), 47);
        assert_eq!(folded_height(2.0), 62);
    }

    #[test]
    fn only_the_header_page_may_fold() {
        assert!(may_fold(BAR));
        assert!(!may_fold(PAGE));
        assert!(!may_fold("main"));
        assert!(!may_fold("travel"));
    }

    /// The remote page must have no access to Vigil (EXTERNAL_MAPPER.md, security 1): no
    /// capability may name the mapper's window or page, use a wildcard, or allow a remote URL.
    /// Only `mapper-bar` (Vigil's own header page) is named, by web view label.
    #[test]
    fn no_capability_reaches_the_mapper_page() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let mut seen_bar = false;
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            let cap: serde_json::Value = serde_json::from_str(&text).unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let list = |k: &str| cap[k].as_array().cloned().unwrap_or_default().into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>();
            let (windows, webviews) = (list("windows"), list("webviews"));
            for w in windows.iter().chain(&webviews) {
                assert!(!w.contains('*'), "{name}: wildcard {w}");
            }
            assert!(!windows.iter().any(|w| w == WINDOW || w == PAGE || w == BAR), "{name}: a capability by window would reach the page too");
            assert!(!webviews.iter().any(|w| w == PAGE || w == WINDOW), "{name}: names the mapper page");
            assert!(cap.get("remote").is_none(), "{name}: remote URLs get no IPC");
            seen_bar |= webviews.iter().any(|w| w == BAR);
        }
        assert!(seen_bar, "the header page has its own capability, by web view label");
    }
}
