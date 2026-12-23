//! Clipboard reading (CLAUDE.md rule 6): only copies made while an EVE client is in front,
//! tied to that client's character. The copied text is parsed at once (crates/copies) and
//! dropped; only the parsed result is kept. Skipped without reading: copies made while
//! anything else is in front, Vigil's own copies, and copies a password manager marks as
//! not to be watched.

use copies::{dscan, Copy};
use crate::map::{Map, Space};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// One copy, parsed, with who made it and when.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Copied {
    pub character: String,
    /// The system the character was in (from the logs), if known.
    pub system: Option<String>,
    /// ms since 1970.
    pub at: i64,
    pub copy: Copy,
    /// For a d-scan: what it says (roles, signals, conditions, assessment).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dscan: Option<dscan::Report>,
    /// For a probe scan: the signature and anomaly IDs not seen in this system before, this
    /// session (the trip log will remember longer, in milestone 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_ids: Option<Vec<String>>,
    /// For a fit: its shield, armor and hull (EVEShipFit's dogma engine); none if it could not
    /// be worked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<crate::fits::FitStats>,
}

/// The d-scan dictionary and NPC list, read once on first use.
fn dictionary() -> &'static dscan::Dictionary {
    static DICT: std::sync::OnceLock<dscan::Dictionary> = std::sync::OnceLock::new();
    DICT.get_or_init(|| {
        dscan::Dictionary::from_json(
            include_str!("../../data/sde/vigil_dscan_dictionary.json"),
            include_str!("../../data/sde/vigil_npc_names.json"),
        )
        .expect("built-in d-scan data")
    })
}

/// The latest copy of each kind, per character (no history: the design keeps only the last).
#[derive(Debug, Default)]
pub struct Copies {
    latest: BTreeMap<(String, &'static str), Copied>,
    /// Where each character is now (the log loop keeps it up to date).
    positions: HashMap<String, String>,
    /// Signature and anomaly IDs seen per system, this session.
    seen: HashMap<String, std::collections::HashSet<String>>,
    /// Goes up with every new copy.
    pub version: u64,
}

impl Copies {
    pub fn set_positions(&mut self, positions: impl IntoIterator<Item = (String, String)>) {
        self.positions = positions.into_iter().collect();
    }

    /// The pilot's own characters (those the logs know).
    pub fn characters(&self) -> std::collections::HashSet<String> {
        self.positions.keys().cloned().collect()
    }

    pub fn position(&self, character: &str) -> Option<String> {
        self.positions.get(character).cloned()
    }

    /// Keeps a copy (a probe scan learns which of its IDs are new) and gives it back. A Locations
    /// copy is saved bookmarks, not a scan: it marks nothing as seen.
    pub fn add(&mut self, mut c: Copied) -> Copied {
        if let (Copy::Probes { sigs }, Some(system)) = (&c.copy, &c.system) {
            let seen = self.seen.entry(system.clone()).or_default();
            c.new_ids = Some(sigs.iter().filter(|s| !seen.contains(&s.id)).map(|s| s.id.clone()).collect());
            seen.extend(sigs.iter().map(|s| s.id.clone()));
        }
        self.latest.insert((c.character.clone(), c.copy.label()), c.clone());
        self.version += 1;
        c
    }

    pub fn all(&self) -> Vec<Copied> {
        self.latest.values().cloned().collect()
    }
}

/// Turns copied text into a kept copy: only with an EVE character in front, only if it is a
/// copy Vigil reads. The text itself is not kept. `names`: the site guides' names, to read a
/// Locations copy (only the IDs, site names and systems it recognises are kept).
pub fn take(text: &str, front: Option<&str>, system: Option<String>, at: i64, names: &crate::sites::Names) -> Option<Copied> {
    let character = front?;
    let site = |t: &str| names.find(t);
    let solar = |t: &str| Map::get().system(t).map(|s| s.name.clone());
    let copy = copies::parse_with(text, &site, &solar)?;
    let dscan = match &copy {
        Copy::Dscan { rows } => {
            let jspace = system.as_deref().and_then(|s| Map::get().system(s)).is_some_and(|s| s.space == Space::J);
            Some(dscan::analyse(rows, dictionary(), jspace))
        }
        _ => None,
    };
    Some(Copied { character: character.to_owned(), system, at, copy, dscan, new_ids: None, fit: None })
}

/// Starts watching the clipboard for the life of the app; each copy read goes to the context
/// window ("vigil-copy").
/// A Local copy is also handed to the Local lookup (`local`).
pub fn run(store: Arc<Mutex<Copies>>, app: tauri::AppHandle, local: std::sync::mpsc::Sender<crate::local::Ask>) {
    #[cfg(windows)]
    win::watch(store, app, local);
    #[cfg(not(windows))]
    let _ = (store, app, local);
}

/// Puts Vigil's own text on the clipboard (share links). The clipboard's owner is then the
/// watcher's window, so the watcher knows the text is Vigil's and does not read it.
pub fn write(text: &str) -> Result<(), String> {
    #[cfg(windows)]
    return win::write(text);
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("not on this system".into())
    }
}

#[cfg(windows)]
mod win {
    use super::{take, Copies};
    use crate::clients;
    use std::sync::{Arc, Mutex, OnceLock};
    use tauri::{AppHandle, Emitter};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowThreadProcessId, RegisterClassW,
        HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
    };

    type Shared = (Arc<Mutex<Copies>>, AppHandle, std::sync::mpsc::Sender<crate::local::Ask>);
    static STORE: OnceLock<Shared> = OnceLock::new();

    /// The watcher's window: the owner of what Vigil copies.
    static WINDOW: OnceLock<isize> = OnceLock::new();

    pub fn write(text: &str) -> Result<(), String> {
        let hwnd = HWND(*WINDOW.get().ok_or("the clipboard is not ready")? as *mut _);
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            if !open(hwnd) {
                return Err("another program is using the clipboard".into());
            }
            let done = (|| {
                EmptyClipboard()?;
                let mem = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2)?;
                let ptr = GlobalLock(mem) as *mut u16;
                if ptr.is_null() {
                    return Err(windows::core::Error::from_thread());
                }
                std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
                let _ = GlobalUnlock(mem);
                // Windows owns the memory from here.
                SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(mem.0)))
            })();
            let _ = CloseClipboard();
            done.map(|_| ()).map_err(|e| e.message())
        }
    }

    /// Opens the clipboard; another program may hold it for a moment.
    unsafe fn open(hwnd: HWND) -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    pub fn watch(store: Arc<Mutex<Copies>>, app: AppHandle, local: std::sync::mpsc::Sender<crate::local::Ask>) {
        if STORE.set((store, app, local)).is_err() {
            return;
        }
        std::thread::Builder::new()
            .name("vigil-clipboard".into())
            .spawn(|| unsafe {
                let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("VigilClipboard"), ..Default::default() };
                RegisterClassW(&class);
                let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("VigilClipboard"),
                    w!("Vigil clipboard"),
                    WINDOW_STYLE::default(),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                ) else {
                    return;
                };
                let _ = WINDOW.set(hwnd.0 as isize);
                if AddClipboardFormatListener(hwnd).is_err() {
                    return;
                }
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    DispatchMessageW(&msg);
                }
            })
            .expect("start the clipboard thread");
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_CLIPBOARDUPDATE {
            changed(hwnd);
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn changed(hwnd: HWND) {
        // Nothing is read unless an EVE client with a character is in front.
        let Some(front) = clients::snapshot().front else { return };
        let Some((store, app, local)) = STORE.get() else { return };
        let Some(text) = read_text(hwnd) else { return };
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let system = store.lock().ok().and_then(|s| s.position(&front));
        let names = &tauri::Manager::state::<crate::AppState>(app).inner().site_names;
        let mut copied = take(&text, Some(&front), system, at, names);
        // A fit is worked out while its text is still here; only the numbers are kept.
        if let Some(c) = copied.as_mut().filter(|c| matches!(c.copy, copies::Copy::Fit(_))) {
            fit_copied(app, c, &text);
        }
        drop(text);
        if let Some(c) = copied {
            #[cfg(debug_assertions)]
            eprintln!("clip: {} read for {}", c.copy.label(), c.character);
            let Ok((c, own)) = store.lock().map(|mut s| (s.add(c), s.characters())) else { return };
            let _ = app.emit_to("context", "vigil-copy", &c);
            if let copies::Copy::Local { pilots } = &c.copy {
                let _ = local.send(crate::local::Ask::Copy(crate::local::Job { character: c.character.clone(), at: c.at, pilots: pilots.clone(), own }));
            }
        }
    }

    fn fit_copied(app: &AppHandle, c: &mut super::Copied, text: &str) {
        use tauri::Manager;
        let state = app.state::<crate::AppState>();
        let skills = state.settings.lock().map_or(5, |s| s.fit_skills);
        match crate::fits::compute(text, skills, c.at) {
            Ok(stats) => {
                if let Ok(mut fits) = state.fits.lock() {
                    fits.set(&c.character, stats.clone());
                    let _ = app.emit_to("overlay", "vigil-fits", &fits.by_character);
                }
                c.fit = Some(stats);
            }
            Err(_e) => {
                #[cfg(debug_assertions)]
                eprintln!("clip: fit not worked out: {_e}");
            }
        }
    }

    /// The clipboard's text, unless it is Vigil's own or marked as not to be watched.
    fn read_text(hwnd: HWND) -> Option<String> {
        unsafe {
            // Vigil's own copy.
            if let Ok(owner) = GetClipboardOwner() {
                let mut pid = 0;
                GetWindowThreadProcessId(owner, Some(&mut pid));
                if pid != 0 && pid == GetCurrentProcessId() {
                    return None;
                }
            }
            // Password managers and others ask clipboard watchers to look away.
            for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")] {
                if available(name) {
                    return None;
                }
            }
            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
                return None;
            }
            if !open(hwnd) {
                return None;
            }
            let text = (|| {
                // "Don't add to clipboard history" (value 0) is also a request to look away.
                let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
                if let Ok(h) = GetClipboardData(history) {
                    if read_u32(h) == Some(0) {
                        return None;
                    }
                }
                let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
                let mem = HGLOBAL(h.0);
                let size = GlobalSize(mem) / 2;
                let ptr = GlobalLock(mem) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let units = std::slice::from_raw_parts(ptr, size);
                let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
                let s = String::from_utf16_lossy(&units[..end]);
                let _ = GlobalUnlock(mem);
                Some(s)
            })();
            let _ = CloseClipboard();
            text
        }
    }

    unsafe fn available(name: PCWSTR) -> bool {
        unsafe {
            let format = RegisterClipboardFormatW(name);
            format != 0 && IsClipboardFormatAvailable(format).is_ok()
        }
    }

    unsafe fn read_u32(h: HANDLE) -> Option<u32> {
        unsafe {
            let mem = HGLOBAL(h.0);
            if GlobalSize(mem) < 4 {
                return None;
            }
            let ptr = GlobalLock(mem) as *const u32;
            if ptr.is_null() {
                return None;
            }
            let v = ptr.read_unaligned();
            let _ = GlobalUnlock(mem);
            Some(v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::Names;

    /// `take` with no site guides (no Locations copies).
    fn take4(text: &str, front: Option<&str>, system: Option<String>, at: i64) -> Option<Copied> {
        take(text, front, system, at, &Names::default())
    }

    const LOCAL: &str = "Test Pilot Alpha\r\nTest Pilot Bravo\r\n";

    #[test]
    fn only_eve_copies_are_kept() {
        assert_eq!(take4(LOCAL, None, None, 1), None, "nothing in front: not read");
        assert_eq!(take4("hello there, pilot", Some("Test Pilot Alpha"), None, 1), None, "not a copy Vigil reads");
        let c = take4(LOCAL, Some("Test Pilot Alpha"), Some("Perimeter".into()), 5).unwrap();
        assert_eq!((c.character.as_str(), c.at, c.copy.label()), ("Test Pilot Alpha", 5, "LOCAL"));
        assert_eq!(c.system.as_deref(), Some("Perimeter"), "where it was copied");
    }

    #[test]
    fn probe_ids_are_new_only_the_first_time_in_a_system() {
        let scan = |ids: &[&str]| ids.iter().map(|id| format!("{id}\tCosmic Signature\t\t\t12.5%\t4.10 AU\r\n")).collect::<String>();
        let mut s = Copies::default();
        let a = s.add(take4(&scan(&["ABC-123", "DEF-456"]), Some("Test Pilot Alpha"), Some("J114342".into()), 1).unwrap());
        assert_eq!(a.new_ids.unwrap(), ["ABC-123", "DEF-456"]);
        let b = s.add(take4(&scan(&["ABC-123", "GHI-789"]), Some("Test Pilot Bravo"), Some("J114342".into()), 2).unwrap());
        assert_eq!(b.new_ids.unwrap(), ["GHI-789"], "seen by any character counts");
        let c = s.add(take4(&scan(&["ABC-123"]), Some("Test Pilot Alpha"), Some("Jita".into()), 3).unwrap());
        assert_eq!(c.new_ids.unwrap(), ["ABC-123"], "per system");
        let d = s.add(take4(&scan(&["ABC-123"]), Some("Test Pilot Alpha"), None, 4).unwrap());
        assert!(d.new_ids.is_none(), "system unknown: no NEW/SEEN");
    }

    #[test]
    fn a_dscan_comes_with_its_report_and_knows_wormholes() {
        let scan = "22456\tTest Item 1\tSabre\t1,200 km\r\n17738\tTest Item 2\tMachariel\t-\r\n";
        let k = take4(scan, Some("Test Pilot Alpha"), Some("Jita".into()), 1).unwrap();
        assert_eq!(k.dscan.unwrap().fleet.as_deref(), Some("Gate camp"));
        let j = take4(scan, Some("Test Pilot Alpha"), Some("J114342".into()), 1).unwrap();
        assert_eq!(j.dscan.unwrap().fleet.as_deref(), Some("Tackle gang"), "no gates in a wormhole");
        assert!(take4(LOCAL, Some("Test Pilot Alpha"), None, 1).unwrap().dscan.is_none());
    }

    /// Both site guides as shipped.
    fn shipped() -> (crate::sites::Sites, crate::sites::Guide) {
        use crate::sites::{guide_path, rykki_path, Guide, Sites};
        (Sites::load(&rykki_path(None)).unwrap(), Guide::load(&guide_path(None)).unwrap())
    }

    const LOCATIONS: &str = "LQB-260 Barren Perimeter Reservoir\tTest Pilot Alpha / Test Folder\t2026.12.23 16:20\r\n\
MHU-126 Forgotten Frontier Evacuation Center\tTest Pilot Alpha / Test Folder\t2026.12.23 16:17\r\n";

    #[test]
    fn a_locations_copy_is_read_with_the_shipped_guides() {
        let (rykki, guide) = shipped();
        let names = Names::new(Some(&rykki), Some(&guide));
        let c = take(LOCATIONS, Some("Test Pilot Alpha"), Some("J114342".into()), 1, &names).unwrap();
        let Copy::Locations { sites, others } = &c.copy else { panic!("{:?}", c.copy) };
        assert_eq!((sites.len(), *others), (2, 0));
        assert_eq!((sites[0].id.as_deref(), sites[0].name.as_str(), sites[0].group.as_deref()), (Some("LQB-260"), "Barren Perimeter Reservoir", Some("Gas Site")));
        assert_eq!(sites[1].group.as_deref(), Some("Relic Site"));
        assert!(take4(LOCATIONS, Some("Test Pilot Alpha"), None, 1).is_none(), "without the guides: not read (and never as Local)");
        // Punctuation in a name, any case.
        assert_eq!(names.find("ABC-123 dread assault occupied industry").map(|m| m.name), Some("Dread Assault: Occupied Industry".into()));
    }

    /// J-space or not: from the line's own solar system column, else where the character is.
    #[test]
    fn the_guide_follows_the_lines_system_else_the_characters() {
        let (rykki, guide) = shipped();
        let names = Names::new(Some(&rykki), Some(&guide));
        let jspace = |system: &str| Map::get().system(system).is_some_and(|s| s.space == Space::J);
        let card = |system: &str| crate::sites::cards(Some(&rykki), Some(&guide), &["Barren Perimeter Reservoir".into()], jspace(system), None).cards.into_values().next();
        let with_column = "LQB-260 Barren Perimeter Reservoir\tJ114342\r\n";
        let c = take(with_column, Some("Test Pilot Alpha"), Some("Jita".into()), 1, &names).unwrap();
        let Copy::Locations { sites, .. } = &c.copy else { panic!() };
        let system = sites[0].system.clone().or(c.system.clone()).unwrap();
        assert_eq!(system, "J114342", "the column wins over where the character is");
        assert!(matches!(card(&system), Some(crate::sites::Card::Gas(_))), "J-space: Rykki's Guide");
        let c = take("LQB-260 Barren Perimeter Reservoir\r\n", Some("Test Pilot Alpha"), Some("Jita".into()), 1, &names).unwrap();
        let Copy::Locations { sites, .. } = &c.copy else { panic!() };
        let system = sites[0].system.clone().or(c.system.clone()).unwrap();
        assert_eq!(system, "Jita");
        assert!(!matches!(card(&system), Some(crate::sites::Card::Gas(_))), "known space: the site guide");
    }

    #[test]
    fn a_locations_copy_marks_nothing_as_seen() {
        let (rykki, guide) = shipped();
        let names = Names::new(Some(&rykki), Some(&guide));
        let mut s = Copies::default();
        let l = s.add(take(LOCATIONS, Some("Test Pilot Alpha"), Some("J114342".into()), 1, &names).unwrap());
        assert!(l.new_ids.is_none(), "no NEW/SEEN on bookmarks");
        let scan = "LQB-260\tCosmic Signature\t\t\t12.5%\t4.10 AU\r\n";
        let p = s.add(take4(scan, Some("Test Pilot Alpha"), Some("J114342".into()), 2).unwrap());
        assert_eq!(p.new_ids.unwrap(), ["LQB-260"], "still new to the scanner");
        assert_eq!(s.all().len(), 2, "kept apart from the scanner copy");
    }

    #[test]
    fn only_the_latest_copy_of_each_kind_per_character() {
        let mut s = Copies::default();
        s.set_positions([("Test Pilot Alpha".to_string(), "Jita".to_string())]);
        assert_eq!(s.position("Test Pilot Alpha").as_deref(), Some("Jita"));
        assert_eq!(s.position("Test Pilot Bravo"), None);
        s.add(take4(LOCAL, Some("Test Pilot Alpha"), None, 1).unwrap());
        s.add(take4("Test Pilot Charlie", Some("Test Pilot Alpha"), None, 2).unwrap());
        s.add(take4(LOCAL, Some("Test Pilot Bravo"), None, 3).unwrap());
        let all = s.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].at, 2, "the newer Local list replaced the older one");
        assert_eq!(s.version, 3);
    }
}
