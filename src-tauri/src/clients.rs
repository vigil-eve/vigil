//! Running EVE clients: which characters have a window, which one is in front, and bringing
//! one to the front.
//!
//! Only window titles, window types and sizes are read, as Alt-Tab does. Nothing is sent to
//! an EVE client: switching is a plain Windows focus change (CLAUDE.md rule 1), plus a
//! restore when the client is minimized, as Alt-Tab does.

use serde::Serialize;

/// EVE's window type (class name), confirmed on a real client on 2026-12-09 with
/// `cargo run -p vigil --example eve_windows`. Keeps browser tabs titled "EVE - …" out.
pub const EVE_CLASS: Option<&str> = Some("trinityWindow");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    /// A normal window with a frame: the overlay can show on top.
    Windowed,
    /// Covers its whole screen with no frame: fine in Fixed Window mode, but in Fullscreen
    /// mode the overlay cannot show on top (the two look the same from outside).
    FillsScreen,
    Minimized,
}

/// One running EVE client window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Client {
    /// `None` while the client is at character selection (title "EVE").
    pub character: Option<String>,
    pub mode: WindowMode,
    #[serde(skip)]
    pub hwnd: isize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Clients {
    pub list: Vec<Client>,
    /// The character whose client is the foreground window.
    pub front: Option<String>,
    /// An EVE client (any, also at character selection) or one of Vigil's own windows (a
    /// text box, a dialog) is the foreground window.
    pub ours_in_front: bool,
}

impl Clients {
    /// There are EVE clients and every one of them is minimized: the overlay steps aside.
    pub fn all_minimized(&self) -> bool {
        !self.list.is_empty() && self.list.iter().all(|c| c.mode == WindowMode::Minimized)
    }

    /// "Hide when EVE is not in front": there are clients, and neither EVE nor Vigil is in front.
    pub fn eve_in_back(&self) -> bool {
        !self.list.is_empty() && !self.ours_in_front
    }

    /// Characters with a running client, sorted, without repeats.
    pub fn characters(&self) -> Vec<String> {
        let mut names: Vec<String> = self.list.iter().filter_map(|c| c.character.clone()).collect();
        names.sort();
        names.dedup();
        names
    }
}

/// Reads an EVE window title: `Some(None)` for "EVE" (character selection),
/// `Some(Some(name))` for "EVE - <name>", `None` for anything else.
pub fn parse_title(title: &str) -> Option<Option<String>> {
    if title == "EVE" {
        return Some(None);
    }
    let name = title.strip_prefix("EVE - ")?.trim();
    (!name.is_empty()).then(|| Some(name.to_owned()))
}

/// Whether a window class is EVE's.
pub fn is_eve_class(class: &str) -> bool {
    EVE_CLASS.is_none_or(|c| c == class)
}

/// A window's mode from its rectangle, its screen's rectangle (left, top, right, bottom),
/// whether it has a title bar and whether it is minimized.
pub fn window_mode(window: (i32, i32, i32, i32), screen: (i32, i32, i32, i32), caption: bool, minimized: bool) -> WindowMode {
    if minimized {
        return WindowMode::Minimized;
    }
    let covers = window.0 <= screen.0 && window.1 <= screen.1 && window.2 >= screen.2 && window.3 >= screen.3;
    if covers && !caption {
        WindowMode::FillsScreen
    } else {
        WindowMode::Windowed
    }
}

#[cfg(windows)]
pub use win::{bring_to_front, snapshot};

#[cfg(not(windows))]
pub fn snapshot() -> Clients {
    Clients::default()
}

#[cfg(not(windows))]
pub fn bring_to_front(_character: &str) -> Result<(), String> {
    Err("switching clients is only available on Windows for now".into())
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsIconic,
        GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_STYLE, SW_RESTORE, WS_CAPTION,
    };

    fn text(buf: &[u16], len: i32) -> String {
        String::from_utf16_lossy(&buf[..len.max(0) as usize])
    }

    fn title(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
        text(&buf, len)
    }

    fn class(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        text(&buf, len)
    }

    fn mode(hwnd: HWND) -> WindowMode {
        unsafe {
            let minimized = IsIconic(hwnd).as_bool();
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let m = info.rcMonitor;
            let caption = (GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0) == WS_CAPTION.0;
            window_mode((r.left, r.top, r.right, r.bottom), (m.left, m.top, m.right, m.bottom), caption, minimized)
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<Client>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            if let Some(character) = parse_title(&title(hwnd)) {
                if is_eve_class(&class(hwnd)) {
                    list.push(Client { character, mode: mode(hwnd), hwnd: hwnd.0 as isize });
                }
            }
        }
        BOOL(1)
    }

    /// Lists the running EVE clients and finds the one in front.
    pub fn snapshot() -> Clients {
        let mut list: Vec<Client> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut Vec<Client> as isize));
        }
        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg = fg_hwnd.0 as isize;
        let front = list.iter().find(|c| c.hwnd == fg).and_then(|c| c.character.clone());
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg_hwnd, Some(&mut pid)) };
        let ours_in_front = list.iter().any(|c| c.hwnd == fg) || (pid != 0 && pid == std::process::id());
        Clients { list, front, ours_in_front }
    }

    /// Brings a character's client to the front (restoring it if minimized). Works because
    /// it follows the player's own click on Vigil's window; no input is sent.
    pub fn bring_to_front(character: &str) -> Result<(), String> {
        let client = snapshot()
            .list
            .into_iter()
            .find(|c| c.character.as_deref() == Some(character))
            .ok_or_else(|| format!("no running client for {character}"))?;
        let hwnd = HWND(client.hwnd as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err("Windows did not allow the switch".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(parse_title("EVE"), Some(None));
        assert_eq!(parse_title("EVE - Test Pilot Alpha"), Some(Some("Test Pilot Alpha".into())));
        assert_eq!(parse_title("EVE - "), None);
        assert_eq!(parse_title("EVE Online Launcher"), None);
        assert_eq!(parse_title("Notes - EVE - plan.txt"), None);
        assert_eq!(parse_title("eve - Test Pilot Alpha"), None);
    }

    #[test]
    fn modes() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(window_mode((0, 0, 1920, 1080), screen, false, false), WindowMode::FillsScreen);
        assert_eq!(window_mode((-8, -8, 1928, 1088), screen, true, false), WindowMode::Windowed, "maximized with a frame");
        assert_eq!(window_mode((100, 100, 1380, 820), screen, true, false), WindowMode::Windowed);
        assert_eq!(window_mode((100, 100, 1380, 820), screen, false, false), WindowMode::Windowed, "small and frameless");
        assert_eq!(window_mode((0, 0, 1920, 1080), screen, false, true), WindowMode::Minimized);
        let second = (1920, 0, 4480, 1440);
        assert_eq!(window_mode((1920, 0, 4480, 1440), second, false, false), WindowMode::FillsScreen, "second screen");
    }

    #[test]
    fn only_eve_window_types_count() {
        assert!(is_eve_class("trinityWindow"));
        assert!(!is_eve_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn all_minimized_needs_at_least_one_client() {
        let c = |mode| Client { character: Some("A".into()), mode, hwnd: 0 };
        assert!(!Clients::default().all_minimized(), "no client: the overlay stays (it holds Quit)");
        assert!(Clients { list: vec![c(WindowMode::Minimized), c(WindowMode::Minimized)], front: None, ours_in_front: false }.all_minimized());
        assert!(!Clients { list: vec![c(WindowMode::Minimized), c(WindowMode::Windowed)], front: None, ours_in_front: false }.all_minimized());
        assert!(!Clients { list: vec![c(WindowMode::FillsScreen)], front: None, ours_in_front: false }.all_minimized());
    }

    #[test]
    fn characters_are_sorted_without_repeats() {
        let c = |name: Option<&str>| Client { character: name.map(Into::into), mode: WindowMode::Windowed, hwnd: 0 };
        let clients = Clients { list: vec![c(Some("B")), c(None), c(Some("A")), c(Some("B"))], front: None, ours_in_front: false };
        assert_eq!(clients.characters(), ["A", "B"]);
    }

    #[cfg(windows)]
    #[test]
    fn listing_windows_works_without_eve() {
        // Runs the real enumeration; on a machine without EVE it simply finds no clients.
        let clients = snapshot();
        assert!(clients.list.iter().all(|c| c.character.as_deref() != Some("")));
    }
}
