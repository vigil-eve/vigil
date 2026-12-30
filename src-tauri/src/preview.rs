//! Client previews (docs/design/CLIENT_PREVIEW.md, CLAUDE.md rule 4): a live picture of each EVE
//! client next to its tile, drawn by Windows itself (DWM thumbnails).
//!
//! - The picture is always the **whole** client area, scaled (`fSourceClientAreaOnly`, never a
//!   source rectangle): never cropped or zoomed to a part of the EVE interface.
//! - Vigil never reads, stores, logs or sends its pixels: Windows composes it on the GPU.
//! - A click on a preview only brings that client to the front (clients::bring_to_front).
//!
//! The overlay says where each picture goes (`set_previews`, CSS pixels in its window); one thread
//! here makes every DWM call, follows the clients every 500 ms, and tells the overlay each
//! client's shape ("vigil-preview-sizes"). Hovering a preview shows it bigger in its own window
//! (`preview_zoom`, the "preview-zoom" window), which takes no clicks.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

/// The zoom window's label (tauri.conf.json); a Vigil page, never a remote one.
pub const ZOOM_WINDOW: &str = "preview-zoom";
/// The frame around the picture in the zoom window (CSS px: 1 px border, 2 px of frame), as
/// src/preview.ts INSET.
const INSET: f64 = 3.0;
/// How often the clients are looked at again (window titles and sizes only, as Alt-Tab does).
const TICK: Duration = Duration::from_millis(500);

/// One picture the overlay wants: the character's client, where (x, y, width, height in CSS
/// pixels inside the overlay window) and how opaque (0-1).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Want {
    pub character: String,
    pub rect: [f64; 4],
    pub opacity: f64,
}

/// The zoomed preview: the window's place and size on the screen (physical pixels), the
/// preview's own area in the overlay (CSS pixels: the zoom ends when the pointer leaves it), its
/// opacity, and the tile's look for the frame (colour, front).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Zoom {
    pub character: String,
    pub rect: [i32; 4],
    pub from: [f64; 4],
    pub opacity: f64,
    pub look: serde_json::Value,
}

enum Ask {
    Set(Vec<Want>),
    Zoom(Option<Zoom>),
}

/// The thread's mailbox, and the zoomed preview's own area for the cursor thread.
pub struct Previews {
    asks: Mutex<Option<Sender<Ask>>>,
    zoom_from: Mutex<Option<[f64; 4]>>,
}

impl Previews {
    pub fn new() -> Previews {
        Previews { asks: Mutex::new(None), zoom_from: Mutex::new(None) }
    }

    fn send(&self, ask: Ask) {
        if let Some(tx) = self.asks.lock().ok().and_then(|a| a.clone()) {
            let _ = tx.send(ask);
        }
    }

    /// The zoomed preview's own area in the overlay (CSS pixels), while one is zoomed.
    pub fn zoom_from(&self) -> Option<[f64; 4]> {
        self.zoom_from.lock().ok().and_then(|z| *z)
    }

    /// The pointer left the zoomed preview (seen by the cursor thread): shrink it back.
    pub fn unzoom(&self, app: &AppHandle) {
        let was = self.zoom_from.lock().ok().and_then(|mut z| z.take());
        if was.is_some() {
            self.send(Ask::Zoom(None));
            let _ = app.emit_to("overlay", "vigil-preview-unzoom", ());
        }
    }
}

/// Where the overlay wants the pictures (an empty list: none, e.g. while it steps aside).
#[tauri::command]
pub fn set_previews(previews: tauri::State<'_, Previews>, list: Vec<Want>) {
    previews.send(Ask::Set(list));
}

/// Shows a preview bigger in the zoom window, or (None) hides it.
#[tauri::command]
pub fn preview_zoom(previews: tauri::State<'_, Previews>, zoom: Option<Zoom>) {
    if let Ok(mut from) = previews.zoom_from.lock() {
        *from = zoom.as_ref().map(|z| z.from);
    }
    previews.send(Ask::Zoom(zoom));
}

/// Each running client's size (width, height of its client area), by character: the shape of
/// its preview. Only while client previews are on.
#[tauri::command]
pub fn preview_sizes(sizes: tauri::State<'_, Sizes>) -> BTreeMap<String, (i32, i32)> {
    sizes.0.lock().map(|s| s.clone()).unwrap_or_default()
}

/// The latest client sizes, shared with `preview_sizes`.
#[derive(Default)]
pub struct Sizes(pub Mutex<BTreeMap<String, (i32, i32)>>);

/// A picture's place in physical pixels: CSS pixels times the window's scale, rounded.
pub fn dest_rect(rect: [f64; 4], scale: f64) -> [i32; 4] {
    let left = (rect[0] * scale).round() as i32;
    let top = (rect[1] * scale).round() as i32;
    let right = ((rect[0] + rect[2]) * scale).round() as i32;
    let bottom = ((rect[1] + rect[3]) * scale).round() as i32;
    [left, top, right.max(left), bottom.max(top)]
}

/// An opacity 0-1 as Windows takes it (0-255).
pub fn opacity_byte(o: f64) -> u8 {
    (o.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The picture inside the zoom window (physical pixels): the window less the frame.
pub fn zoom_picture(size: (u32, u32), scale: f64) -> [i32; 4] {
    let inset = (INSET * scale).round() as i32;
    [inset, inset, (size.0 as i32 - inset).max(inset), (size.1 as i32 - inset).max(inset)]
}

/// Starts the preview thread. It waits quietly while client previews are off.
pub fn run(app: AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Ok(mut asks) = app.state::<Previews>().asks.lock() {
        *asks = Some(tx);
    }
    std::thread::Builder::new()
        .name("vigil-previews".into())
        .spawn(move || work(app, rx))
        .expect("start the preview thread");
}

fn previews_on(app: &AppHandle) -> bool {
    app.state::<crate::AppState>().settings.lock().is_ok_and(|s| s.preview_on)
}

fn work(app: AppHandle, rx: Receiver<Ask>) {
    let mut dwm = Dwm::default();
    let mut wants: Vec<Want> = Vec::new();
    let mut zoom: Option<Zoom> = None;
    let mut clients = crate::clients::Clients::default();
    loop {
        let tick = match rx.recv_timeout(TICK) {
            Ok(Ask::Set(list)) => {
                wants = list;
                false
            }
            Ok(Ask::Zoom(z)) => {
                zoom = z;
                show_zoom(&app, &mut dwm, zoom.as_ref(), &clients);
                false
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let on = previews_on(&app);
        if tick {
            clients = if on { crate::clients::snapshot() } else { crate::clients::Clients::default() };
            let sizes = if on { dwm.sizes(&clients) } else { BTreeMap::new() };
            let shared = &app.state::<Sizes>().0;
            let changed = shared.lock().map(|mut s| {
                let changed = *s != sizes;
                *s = sizes.clone();
                changed
            });
            if changed.unwrap_or(false) {
                let _ = app.emit_to("overlay", "vigil-preview-sizes", &sizes);
            }
            if !on && zoom.is_some() {
                zoom = None;
                show_zoom(&app, &mut dwm, None, &clients);
            }
        }
        let shown: &[Want] = if on { &wants } else { &[] };
        dwm.place(&app, shown, &clients);
    }
}

/// Shows (or hides) the zoom window with its picture.
fn show_zoom(app: &AppHandle, dwm: &mut Dwm, zoom: Option<&Zoom>, clients: &crate::clients::Clients) {
    let Some(win) = app.get_webview_window(ZOOM_WINDOW) else { return };
    match zoom {
        Some(z) if previews_on(app) => {
            let _ = win.set_position(PhysicalPosition::new(z.rect[0], z.rect[1]));
            let _ = win.set_size(PhysicalSize::new(z.rect[2].max(1) as u32, z.rect[3].max(1) as u32));
            let _ = win.emit_to(ZOOM_WINDOW, "vigil-zoom", &z.look);
            if !win.is_visible().unwrap_or(false) {
                let _ = win.set_ignore_cursor_events(true);
                let _ = win.show();
                // Above the overlay (both stay on top; the latest asked goes first).
                let _ = win.set_always_on_top(true);
            }
            let scale = win.scale_factor().unwrap_or(1.0);
            let picture = zoom_picture((z.rect[2].max(1) as u32, z.rect[3].max(1) as u32), scale);
            dwm.zoom(&win, z, picture, clients);
        }
        _ => {
            dwm.unzoom();
            let _ = win.hide();
        }
    }
}

#[cfg(windows)]
use win::Dwm;

#[cfg(not(windows))]
#[derive(Default)]
struct Dwm;

#[cfg(not(windows))]
impl Dwm {
    fn sizes(&mut self, _clients: &crate::clients::Clients) -> BTreeMap<String, (i32, i32)> {
        BTreeMap::new()
    }
    fn place(&mut self, _app: &AppHandle, _wants: &[Want], _clients: &crate::clients::Clients) {}
    fn zoom(&mut self, _win: &tauri::WebviewWindow, _z: &Zoom, _picture: [i32; 4], _clients: &crate::clients::Clients) {}
    fn unzoom(&mut self) {}
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsWindow};

    /// The thumbnail properties Vigil ever sets: where, how opaque, visible, and the **whole
    /// client area** as the source. There is no source rectangle (DWM_TNP_RECTSOURCE), so the
    /// picture can never be a part of the client (CLAUDE.md rule 4).
    pub fn whole_client(dest: [i32; 4], opacity: u8) -> DWM_THUMBNAIL_PROPERTIES {
        DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY | DWM_TNP_OPACITY,
            rcDestination: RECT { left: dest[0], top: dest[1], right: dest[2], bottom: dest[3] },
            rcSource: RECT::default(),
            opacity,
            fVisible: true.into(),
            fSourceClientAreaOnly: true.into(),
        }
    }

    /// One registered thumbnail: a client (window) drawn into a Vigil window.
    struct Thumb {
        character: String,
        source: isize,
        dest: isize,
        id: isize,
        /// The last properties set (dest rect, opacity), so unchanged ones are not sent again.
        last: Option<([i32; 4], u8)>,
    }

    impl Drop for Thumb {
        fn drop(&mut self) {
            let _ = unsafe { DwmUnregisterThumbnail(self.id) };
        }
    }

    fn register(dest: isize, source: isize, character: &str) -> Option<Thumb> {
        match unsafe { DwmRegisterThumbnail(HWND(dest as *mut _), HWND(source as *mut _)) } {
            Ok(id) => Some(Thumb { character: character.to_owned(), source, dest, id, last: None }),
            Err(e) => {
                eprintln!("vigil: client preview not shown: {e}");
                None
            }
        }
    }

    fn update(t: &mut Thumb, dest: [i32; 4], opacity: u8) {
        if t.last == Some((dest, opacity)) {
            return;
        }
        if unsafe { DwmUpdateThumbnailProperties(t.id, &whole_client(dest, opacity)) }.is_ok() {
            t.last = Some((dest, opacity));
        }
    }

    fn alive(hwnd: isize) -> bool {
        unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool()
    }

    #[derive(Default)]
    pub struct Dwm {
        thumbs: Vec<Thumb>,
        zoomed: Option<Thumb>,
        /// Each client's last known size: a minimized client keeps the one it had.
        known: BTreeMap<String, (i32, i32)>,
    }

    impl Dwm {
        /// Each running client's size, by character (a minimized one keeps its last size).
        pub fn sizes(&mut self, clients: &crate::clients::Clients) -> BTreeMap<String, (i32, i32)> {
            let mut out = BTreeMap::new();
            for c in &clients.list {
                let Some(name) = &c.character else { continue };
                let registered = self.thumbs.iter().find(|t| t.source == c.hwnd);
                let size = match registered {
                    Some(t) => unsafe { DwmQueryThumbnailSourceSize(t.id) }.ok().map(|s| (s.cx, s.cy)),
                    None => {
                        let mut r = RECT::default();
                        unsafe { GetClientRect(HWND(c.hwnd as *mut _), &mut r) }.ok().map(|_| (r.right - r.left, r.bottom - r.top))
                    }
                };
                match size.filter(|s| s.0 > 0 && s.1 > 0) {
                    Some(s) => {
                        self.known.insert(name.clone(), s);
                        out.insert(name.clone(), s);
                    }
                    None => {
                        if let Some(s) = self.known.get(name) {
                            out.insert(name.clone(), *s);
                        }
                    }
                }
            }
            self.known.retain(|name, _| out.contains_key(name));
            out
        }

        /// Draws each wanted picture into the overlay; drops the others (a closed client's too).
        pub fn place(&mut self, app: &AppHandle, wants: &[Want], clients: &crate::clients::Clients) {
            let Some(overlay) = app.get_webview_window("overlay") else { return };
            let (Ok(hwnd), Ok(scale)) = (overlay.hwnd(), overlay.scale_factor()) else { return };
            let dest = hwnd.0 as isize;
            let source_of = |name: &str| clients.list.iter().find(|c| c.character.as_deref() == Some(name)).map(|c| c.hwnd);
            // Dropping a Thumb unregisters it.
            self.thumbs.retain(|t| {
                t.dest == dest && alive(t.source) && wants.iter().any(|w| w.character == t.character && source_of(&w.character) == Some(t.source))
            });
            for w in wants {
                let Some(source) = source_of(&w.character) else { continue };
                if !self.thumbs.iter().any(|t| t.character == w.character) {
                    match register(dest, source, &w.character) {
                        Some(t) => self.thumbs.push(t),
                        None => continue,
                    }
                }
                if let Some(t) = self.thumbs.iter_mut().find(|t| t.character == w.character) {
                    update(t, dest_rect(w.rect, scale), opacity_byte(w.opacity));
                }
            }
        }

        /// Draws a client into the zoom window, over the whole window but its frame.
        pub fn zoom(&mut self, win: &tauri::WebviewWindow, z: &Zoom, picture: [i32; 4], clients: &crate::clients::Clients) {
            let Ok(hwnd) = win.hwnd() else { return };
            let dest = hwnd.0 as isize;
            let source = clients
                .list
                .iter()
                .find(|c| c.character.as_deref() == Some(z.character.as_str()))
                .map(|c| c.hwnd)
                .or_else(|| crate::clients::snapshot().list.iter().find(|c| c.character.as_deref() == Some(z.character.as_str())).map(|c| c.hwnd));
            let Some(source) = source else { return self.unzoom() };
            if self.zoomed.as_ref().is_none_or(|t| t.source != source || t.dest != dest || !alive(t.source)) {
                self.zoomed = register(dest, source, &z.character);
            }
            if let Some(t) = &mut self.zoomed {
                update(t, picture, opacity_byte(z.opacity));
            }
        }

        pub fn unzoom(&mut self) {
            self.zoomed = None;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::Graphics::Dwm::DWM_TNP_RECTSOURCE;

        #[test]
        fn the_source_is_always_the_whole_client_area() {
            for (dest, opacity) in [([0, 0, 320, 180], 255u8), ([10, -5, 4000, 2250], 102), ([0, 0, 0, 0], 0)] {
                let p = whole_client(dest, opacity);
                // The struct is packed: copy each field out before looking at it.
                let (flags, source, whole, to, alpha) = ({ p.dwFlags }, { p.rcSource }, { p.fSourceClientAreaOnly }, { p.rcDestination }, { p.opacity });
                assert_eq!(flags & DWM_TNP_RECTSOURCE, 0, "never a part of the client");
                assert_eq!(source, RECT::default());
                assert!(whole.as_bool(), "the client area: the whole game, no Windows frame");
                assert_ne!(flags & DWM_TNP_SOURCECLIENTAREAONLY, 0);
                assert_eq!((to.left, to.top, to.right, to.bottom), (dest[0], dest[1], dest[2], dest[3]));
                assert_eq!(alpha, opacity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_placed_in_physical_pixels() {
        assert_eq!(dest_rect([10.0, 20.0, 320.0, 180.0], 1.0), [10, 20, 330, 200]);
        assert_eq!(dest_rect([10.0, 20.0, 320.0, 180.0], 1.25), [13, 25, 413, 250]);
        assert_eq!(dest_rect([10.0, 20.0, 320.0, 180.0], 1.5), [15, 30, 495, 300]);
        assert_eq!(dest_rect([5.0, 5.0, -3.0, 0.0], 1.0), [5, 5, 5, 5], "never an inside-out rectangle");
    }

    #[test]
    fn opacity_and_the_zoom_frame() {
        assert_eq!((opacity_byte(1.0), opacity_byte(0.4), opacity_byte(-1.0), opacity_byte(2.0)), (255, 102, 0, 255));
        assert_eq!(zoom_picture((966, 546), 1.0), [3, 3, 963, 543]);
        assert_eq!(zoom_picture((966, 546), 1.5), [5, 5, 961, 541]);
        assert_eq!(zoom_picture((4, 4), 2.0), [6, 6, 6, 6]);
    }

    #[test]
    fn the_zoom_window_is_a_vigil_page_with_no_remote_address() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let zoom = conf["app"]["windows"].as_array().unwrap().iter().find(|w| w["label"] == ZOOM_WINDOW).expect("the zoom window");
        assert_eq!(zoom["url"], "zoom.html");
        assert_eq!(zoom["focusable"], false, "never takes focus from EVE");
        assert_eq!(zoom["visible"], false, "shown only while a preview is hovered");
    }
}
