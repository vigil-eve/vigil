//! Prints what Vigil needs to know about running EVE windows, to confirm EVE's window type.
//!
//! Run with EVE open: `cargo run -p vigil --example eve_windows`
//!
//! For every visible window whose title starts with "EVE", prints its window class (type),
//! whether a character is logged in (the name itself is not printed), whether it has a title
//! bar, and whether it covers its screen. Reads window titles and sizes only.

#[cfg(windows)]
fn main() {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsIconic, IsWindowVisible,
        GWL_STYLE, WS_CAPTION,
    };

    unsafe extern "system" fn each(hwnd: HWND, count: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
            let title = String::from_utf16_lossy(&buf[..n]);
            if !title.starts_with("EVE") {
                return BOOL(1);
            }
            let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
            let class = String::from_utf16_lossy(&buf[..n]);
            let kind = if title == "EVE" {
                "character selection".to_string()
            } else if title.starts_with("EVE - ") {
                "character logged in".to_string()
            } else {
                format!("other EVE window ({} characters of title)", title.chars().count())
            };
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let m = info.rcMonitor;
            let covers = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
            let caption = (GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0) == WS_CAPTION.0;
            println!(
                "class: {class:<20} {kind:<22} title bar: {:<3} covers screen: {:<3} minimized: {}",
                if caption { "yes" } else { "no" },
                if covers { "yes" } else { "no" },
                if IsIconic(hwnd).as_bool() { "yes" } else { "no" },
            );
            *(count.0 as *mut usize) += 1;
        }
        BOOL(1)
    }

    let mut count = 0usize;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut count as *mut usize as isize));
    }
    if count == 0 {
        println!("No visible window with a title starting with \"EVE\". Start an EVE client and run this again.");
    }
}

#[cfg(not(windows))]
fn main() {
    println!("Windows only.");
}
