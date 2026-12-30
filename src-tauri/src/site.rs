//! A web site shown inside Vigil's overlay: the External Mapper window (mapper.rs,
//! docs/design/EXTERNAL_MAPPER.md), the zKillboard window (zkill.rs,
//! docs/design/ZKILL_WINDOW.md) and the four External Websites windows (websites.rs,
//! docs/design/EXTERNAL_WEBSITES.md). All are built here the same way, so they keep the same
//! security rules.
//!
//! One window, two web views:
//! - the bar (`mapper-bar`, `zkill-bar`, `site-N-bar`): Vigil's own page, the header and a thin frame. It is the
//!   only one with permissions (its own capability file, by web view label).
//! - the page (`mapper-page`, `zkill-page`, `site-N-page`): the remote site. It is in no capability, so it gets no
//!   Tauri IPC (Tauri also refuses IPC from any remote origin no capability names).
//!
//! Vigil reads nothing from the page. The page's own sign-in lives in its own web data folder in
//! Vigil's app data. Navigation stays on the site's allowed hosts; anything else opens in the
//! default browser. No downloads; camera, microphone, location and notification requests are
//! denied.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalSize, Url, WebviewUrl};

/// Header height and frame width around the page (logical px), as in mapper.css.
const HEADER: f64 = 30.0;
const FRAME: f64 = 4.0;
/// EVE's sign-in, which the mappers and zKillboard use.
pub const SIGN_IN_HOST: &str = "login.eveonline.com";

/// One kind of site window.
pub struct Site {
    pub window: &'static str,
    pub bar: &'static str,
    pub page: &'static str,
    pub title: &'static str,
    /// Vigil's own header page.
    pub html: &'static str,
    /// The page's web data folder in Vigil's app data.
    pub data: &'static str,
    pub default_size: (f64, f64),
    pub min_size: (f64, f64),
    /// The window is being made (on its own thread).
    pub creating: &'static AtomicBool,
    /// Folded to its header (a double click on it): the full height (physical px) to come back
    /// to. For this window only: a new window opens unfolded.
    pub folded_from: &'static Mutex<Option<u32>>,
}

/// The site windows, for the commands their header pages call.
pub fn by_bar(label: &str) -> Option<&'static Site> {
    all().find(|s| s.bar == label)
}

/// Every site window: the External Mapper, zKillboard and the four websites.
pub fn all() -> impl Iterator<Item = &'static Site> {
    [&crate::mapper::SITE, &crate::zkill::SITE].into_iter().chain(crate::websites::SITES.iter())
}

/// May the page go to `url`? Only https on these hosts (and about:blank).
pub fn allowed(url: &Url, hosts: &[&str]) -> bool {
    if url.scheme() == "about" {
        return true;
    }
    url.scheme() == "https" && url.host_str().is_some_and(|h| hosts.iter().any(|ok| h.eq_ignore_ascii_case(ok)))
}

impl Site {
    /// The page's own web data folder (its sign-in), apart from Vigil's other windows.
    pub fn data_dir(&self, app: &AppHandle) -> PathBuf {
        app.path().app_data_dir().unwrap_or_default().join(self.data)
    }

    /// Makes the window on its own thread, then calls `then` on the main thread. On Windows,
    /// making a window or web view from a synchronous command or event handler (the main thread)
    /// deadlocks (Tauri's docs, WebView2 issue), which left a white window with no header.
    pub fn create_later(&'static self, app: &AppHandle, url: Url, hosts: Vec<String>, rect: Option<(i32, i32, u32, u32)>, then: fn(&AppHandle)) {
        if self.creating.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(_e) = self.create(&app, url, hosts, rect) {
                #[cfg(debug_assertions)]
                eprintln!("vigil: {} window: {_e}", self.window);
            }
            self.creating.store(false, Ordering::SeqCst);
            // Things may have changed meanwhile (closed, stepped aside, another address).
            let again = app.clone();
            let _ = app.run_on_main_thread(move || then(&again));
        });
    }

    fn create(&'static self, app: &AppHandle, url: Url, hosts: Vec<String>, rect: Option<(i32, i32, u32, u32)>) -> tauri::Result<()> {
        *self.folded_from.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let mut builder = tauri::window::WindowBuilder::new(app, self.window)
            .title(self.title)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .min_inner_size(self.min_size.0, self.min_size.1)
            .inner_size(self.default_size.0, self.default_size.1);
        if rect.is_none() {
            builder = builder.center();
        }
        let window = builder.build()?;
        if let Some((x, y, w, h)) = rect {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
            let _ = window.set_size(tauri::PhysicalSize::new(w, h));
        }
        let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);

        // Vigil's header and frame: the whole window, under the page.
        window.add_child(
            tauri::webview::WebviewBuilder::new(self.bar, WebviewUrl::App(self.html.into())),
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(size.width, size.height),
        )?;

        // The remote page, in its own data folder, with the navigation, window and download rules.
        let (nav_app, nav_hosts) = (app.clone(), hosts.clone());
        let (win_app, win_hosts) = (app.clone(), hosts);
        let page_label = self.page;
        let ok = |u: &Url, hosts: &[String]| allowed(u, &hosts.iter().map(String::as_str).collect::<Vec<_>>());
        let page = tauri::webview::WebviewBuilder::new(self.page, WebviewUrl::External(url))
            .data_directory(self.data_dir(app))
            .devtools(cfg!(debug_assertions))
            .on_navigation(move |u| {
                let go = ok(u, &nav_hosts);
                if !go {
                    open_outside(&nav_app, u);
                }
                go
            })
            .on_new_window(move |u, _| {
                // Allowed hosts load in the page itself; anything else in the default browser.
                if ok(&u, &win_hosts) {
                    if let Some(page) = win_app.get_webview(page_label) {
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
                self.layout(&resized);
            }
        });
        Ok(())
    }

    /// Folds the window to its header, or unfolds it. Folded: the page is hidden (not closed or
    /// reloaded, so it stays loaded and signed in), the minimum height is lifted and the window
    /// keeps its width and place. Unfolded: the height it had, then the page laid out and shown.
    /// Hiding and showing the window (hotkey, stepping aside) keep the page as it is, so a folded
    /// window comes back folded.
    pub fn fold(&self, app: &AppHandle, folded: bool) -> tauri::Result<()> {
        let (Some(window), Some(page)) = (app.get_window(self.window), app.get_webview(self.page)) else { return Ok(()) };
        let size = window.inner_size()?;
        let mut from = self.folded_from.lock().unwrap_or_else(|e| e.into_inner());
        if folded {
            if from.is_some() {
                return Ok(());
            }
            *from = Some(size.height);
            page.hide()?;
            window.set_min_size(Some(LogicalSize::new(self.min_size.0, 1.0)))?;
            window.set_size(PhysicalSize::new(size.width, folded_height(window.scale_factor()?)))?;
        } else {
            let Some(height) = from.take() else { return Ok(()) };
            window.set_size(PhysicalSize::new(size.width, height))?;
            window.set_min_size(Some(LogicalSize::new(self.min_size.0, self.min_size.1)))?;
            self.layout(&window);
            page.show()?;
        }
        Ok(())
    }

    pub fn folded(&self) -> bool {
        self.folded_from.lock().is_ok_and(|f| f.is_some())
    }

    fn layout(&self, window: &tauri::Window) {
        let Ok(scale) = window.scale_factor() else { return };
        let Ok(size) = window.inner_size().map(|s| s.to_logical::<f64>(scale)) else { return };
        let app = window.app_handle();
        if let Some(bar) = app.get_webview(self.bar) {
            let _ = bar.set_bounds(tauri::Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(size.width, size.height).into() });
        }
        if let Some(page) = app.get_webview(self.page) {
            let (x, y, w, h) = page_bounds(size.width, size.height);
            let _ = page.set_bounds(tauri::Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w, h).into() });
        }
    }
}

/// A link the page may not follow: the pilot's default browser, http(s) only.
pub fn open_outside(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        use tauri_plugin_opener::OpenerExt;
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

/// The page's place inside the window (logical px): under the header, inside the frame.
pub fn page_bounds(width: f64, height: f64) -> (f64, f64, f64, f64) {
    (FRAME, HEADER, (width - 2.0 * FRAME).max(1.0), (height - HEADER - FRAME).max(1.0))
}

/// The folded window's height (physical px): the header and the frame's border under it.
pub fn folded_height(scale: f64) -> u32 {
    ((HEADER + 1.0) * scale).ceil() as u32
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
    fn only_a_header_page_is_a_site_bar() {
        assert_eq!(by_bar("mapper-bar").map(|s| s.window), Some("mapper"));
        assert_eq!(by_bar("zkill-bar").map(|s| s.window), Some("zkill"));
        assert_eq!(by_bar("site-2-bar").map(|s| s.window), Some("site-2"));
        for label in ["mapper-page", "zkill-page", "mapper", "zkill", "site-2", "site-2-page", "main", "travel", "context"] {
            assert!(by_bar(label).is_none(), "{label}");
        }
    }

    /// The remote pages must have no access to Vigil (EXTERNAL_MAPPER.md, ZKILL_WINDOW.md and
    /// EXTERNAL_WEBSITES.md, security 1): no capability may name a site window or page, use a wildcard, or allow a
    /// remote URL. Only the header pages are named, each by web view label.
    #[test]
    fn no_capability_reaches_a_site_page() {
        let sites: Vec<&Site> = all().collect();
        assert_eq!(sites.len(), 6, "the mapper, zKillboard and four websites");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let mut seen_bars = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            let cap: serde_json::Value = serde_json::from_str(&text).unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let list = |k: &str| cap[k].as_array().cloned().unwrap_or_default().into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>();
            let (windows, webviews) = (list("windows"), list("webviews"));
            for w in windows.iter().chain(&webviews) {
                assert!(!w.contains('*'), "{name}: wildcard {w}");
            }
            for s in &sites {
                assert!(!windows.iter().any(|w| w == s.window || w == s.page || w == s.bar), "{name}: a capability by window would reach the page too");
                assert!(!webviews.iter().any(|w| w == s.page || w == s.window), "{name}: names {}", s.page);
            }
            assert!(cap.get("remote").is_none(), "{name}: remote URLs get no IPC");
            seen_bars.extend(webviews.into_iter().filter(|w| sites.iter().any(|s| s.bar == w)));
        }
        for s in &sites {
            assert!(seen_bars.iter().any(|b| b == s.bar), "{} has its own capability, by web view label", s.bar);
        }
    }
}
