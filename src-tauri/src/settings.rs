//! Settings kept between runs: tiles (layout, lock, sound, main character, sizes, positions)
//! the travel window (open, place and size, mini view size, numbers shown) and the context
//! window (open, place and size). The Rust side keeps the one copy;
//! each window sends only the fields it changed (see `merge`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "row" (horizontal), "column" (vertical) or "free" (each tile anywhere on the screen).
    pub layout: String,
    /// Position and size locked: no dragging, no resize grips.
    pub locked: bool,
    /// Sound on or off (the main tile's sound button): mutes everything. Visual cues stay.
    pub voice: bool,
    /// The main character; `None` = the first character found, alphabetically.
    pub main: Option<String>,
    /// Size of each character's tile (1.0 = design size).
    pub tile_scale: BTreeMap<String, f64>,
    /// Overlay window position (physical pixels); `None` = top centre of the main screen.
    pub position: Option<(i32, i32)>,
    /// "free" layout: each character's tile, in logical pixels from the top-left of the
    /// screen's work area (the screen without the taskbar).
    pub free_positions: BTreeMap<String, (f64, f64)>,
    /// The travel window is open (it opens again at the next start).
    pub travel_open: bool,
    /// Travel window place and size: x, y, width, height in physical pixels.
    pub travel_rect: Option<(i32, i32, u32, u32)>,
    /// Size of the travel window's mini view (the space the main left): width, height in
    /// CSS pixels; `None` = the default size.
    pub travel_mini: Option<(f64, f64)>,
    /// Known-space numbers shown on the travel map: "npc", "deaths" or "jumps" (last hour).
    pub travel_stat: String,
    /// The context window is open (it opens again at the next start).
    pub context_open: bool,
    /// Trip report window open, and its place and size (physical pixels).
    pub trips_open: bool,
    pub trips_rect: Option<(i32, i32, u32, u32)>,
    /// Settings window open, and its place and size (physical pixels).
    pub settings_open: bool,
    pub settings_rect: Option<(i32, i32, u32, u32)>,
    /// Folders the pilot picked; `None` = the default. EVE's logs (Documents\EVE\logs) and
    /// the trips folder (next to the settings) take effect at the next start; exports
    /// (Documents\Vigil\exports) at once.
    pub logs_dir: Option<String>,
    pub trips_dir: Option<String>,
    pub exports_dir: Option<String>,
    /// Context window place and size: x, y, width, height in physical pixels.
    pub context_rect: Option<(i32, i32, u32, u32)>,
    /// Context window text size (1.0 = design size).
    pub context_zoom: f64,
    /// Share links (SHARE.md) leave the system out.
    pub share_hide_system: bool,
    /// Skill level assumed for every skill when a copied fit is worked out (0-5).
    pub fit_skills: u8,
    /// Characters signed in for extras: character ID → name. Only who is signed in: the
    /// tokens are in the system's credential store, never here. Changed by the Rust side only.
    pub signed_in: BTreeMap<String, String>,
    /// Travel window route (known space): the destination, kept until reached or cleared.
    pub travel_dest: Option<String>,
    /// Systems to pass through on the way, in order; each is dropped once reached.
    pub travel_waypoints: Vec<String>,
    /// "Safer" route (high sec first) instead of the shortest.
    pub travel_safer: bool,
    /// The Thera/Turnur shortcut in use: its EVE-Scout connection IDs (empty = none).
    pub travel_holes: Vec<String>,
    /// Route around possible gate camps (route safety).
    pub travel_avoid: bool,

    // ---- settings window (docs/design/SETTINGS.md) ----
    /// 1 Overlay look: background opacity of the tiles, travel and context windows (0-1).
    pub tiles_opacity: f64,
    pub travel_opacity: f64,
    pub context_opacity: f64,
    /// No blinking outlines or pulses (photosensitivity).
    pub no_flashing: bool,
    /// Placement mode: every frame bright and movable until DONE (which locks).
    pub placing: bool,
    /// Vigil's own show/hide hotkey ("Ctrl+Shift+V", "off" = none). Nothing is sent to EVE.
    pub hotkey: String,
    /// Hide the overlay while no EVE client (and no Vigil window) is in front.
    pub hide_unless_front: bool,
    /// 2 Characters: tiles switched off (the main's tile always shows).
    pub hidden_tiles: Vec<String>,
    /// 4 Client Preview (docs/design/CLIENT_PREVIEW.md): a live picture of each EVE client, drawn
    /// by Windows, docked to its tile. Off by default.
    pub preview_on: bool,
    /// "top", "bottom", "left" or "right" of the tile, for every pilot.
    pub preview_side: String,
    /// Top and bottom: the preview's width as a share of the tile's (0.75-1.5).
    pub preview_size: f64,
    /// The picture's opacity (0.4-1); the tile keeps its own look.
    pub preview_opacity: f64,
    /// Zoom on hover: how many times bigger (1 = off, up to 10).
    pub preview_zoom: f64,
    /// Each pilot's own side or size, set on the tiles while unlocked (RESET clears them).
    pub preview_pilots: BTreeMap<String, PilotPreview>,
    /// 5 Voice: "silent", "tactical" or "copilot".
    pub voice_mode: String,
    /// The voice: "artaius" or "odette" (docs/design/VOICE.md).
    pub voice_name: String,
    /// Each clip's switch for the main character and for alts (missing = the default).
    pub voice_main: BTreeMap<String, bool>,
    pub voice_alts: BTreeMap<String, bool>,
    /// The switches before the voice pack (by callout kind): read once into both columns.
    #[serde(skip_serializing)]
    pub alerts: Option<BTreeMap<String, bool>>,
    /// Audio output (`None` = the system default).
    pub audio_device: Option<String>,
    pub volume: f64,
    /// "left", "both" or "right".
    pub ear: String,
    /// 6 Intel.
    pub intel_channels: Vec<String>,
    pub danger_zone: u32,
    pub clear_words: Vec<String>,
    pub ignore_words: Vec<String>,
    pub silenced_systems: Vec<String>,
    /// 7 D-Scan: corporation or alliance names or tickers never flagged as danger (nor WH).
    pub friendly_tags: Vec<String>,
    /// 8 External Mapper (EXTERNAL_MAPPER.md): the mapper's address (a setting, not a secret),
    /// and the window open, its place and size.
    pub mapper_url: String,
    pub mapper_open: bool,
    pub mapper_rect: Option<(i32, i32, u32, u32)>,
    /// The zKillboard window's place and size (ZKILL_WINDOW.md). Whether it is open is not saved:
    /// it opens only with a click on a zKillboard link.
    pub zkill_rect: Option<(i32, i32, u32, u32)>,
    /// 9 External Websites (EXTERNAL_WEBSITES.md): four websites, each with its address, tab
    /// letters and colour, and its window open, place and size. Changed one at a time through
    /// websites::apply (checked there), never by a whole-settings patch. A missing, short or broken
    /// list loads as the defaults.
    #[serde(deserialize_with = "crate::websites::lenient")]
    pub websites: [crate::websites::Website; crate::websites::COUNT],
    /// 12 About: every network call Vigil makes by itself (online.rs).
    pub online_features: bool,
    /// The version that ran last ("Updated to …" on the start-up screen). Set by the Rust side.
    pub last_version: Option<String>,
}

/// One pilot's own client preview (missing: the settings for every pilot).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PilotPreview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}

/// The old alert switches (callout kinds) and the clips they became.
const OLD_ALERTS: [(&str, &str); 9] = [
    ("under_attack", "under_attack"),
    ("decloaked", "decloak"),
    ("neuted", "neuted"),
    ("scrambled", "warp_scramble"),
    ("pointed", "warp_disruption"),
    ("tackled", "tackled"),
    ("jammed", "ecm_jam"),
    ("bubble", "warp_bubble"),
    ("hold_full", "hold_full"),
];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            layout: "row".into(),
            locked: false,
            voice: true,
            main: None,
            tile_scale: BTreeMap::new(),
            position: None,
            free_positions: BTreeMap::new(),
            travel_open: false,
            travel_rect: None,
            travel_mini: None,
            travel_stat: "npc".into(),
            context_open: false,
            trips_open: false,
            trips_rect: None,
            settings_open: false,
            settings_rect: None,
            logs_dir: None,
            trips_dir: None,
            exports_dir: None,
            context_rect: None,
            context_zoom: 1.0,
            share_hide_system: false,
            fit_skills: 4,
            signed_in: BTreeMap::new(),
            travel_dest: None,
            travel_waypoints: Vec::new(),
            travel_safer: false,
            travel_holes: Vec::new(),
            travel_avoid: false,
            tiles_opacity: 0.12,
            travel_opacity: 0.18,
            context_opacity: 0.18,
            no_flashing: false,
            placing: false,
            hotkey: "Ctrl+Shift+V".into(),
            hide_unless_front: true,
            hidden_tiles: Vec::new(),
            preview_on: false,
            preview_side: "top".into(),
            preview_size: 1.0,
            preview_opacity: 1.0,
            preview_zoom: 3.0,
            preview_pilots: BTreeMap::new(),
            voice_mode: "tactical".into(),
            voice_name: "artaius".into(),
            voice_main: crate::voice::DEFAULTS.iter().map(|(id, main, _)| ((*id).to_owned(), *main)).collect(),
            voice_alts: crate::voice::DEFAULTS.iter().map(|(id, _, alts)| ((*id).to_owned(), *alts)).collect(),
            alerts: None,
            audio_device: None,
            volume: 0.7,
            ear: "both".into(),
            intel_channels: Vec::new(),
            danger_zone: 5,
            clear_words: vec!["clr".into(), "clear".into(), "nv".into()],
            ignore_words: vec!["status".into(), "?".into()],
            silenced_systems: Vec::new(),
            friendly_tags: Vec::new(),
            mapper_url: String::new(),
            mapper_open: false,
            mapper_rect: None,
            zkill_rect: None,
            websites: crate::websites::defaults(),
            online_features: true,
            last_version: None,
        }
    }
}

impl Settings {
    /// Reads the settings file; a missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Settings {
        let mut s: Settings = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // Placement mode lasts until DONE, never across a restart.
        s.placing = false;
        // Online features off: no page loads without a click, so the mapper does not reopen.
        s.mapper_open &= s.online_features;
        for w in &mut s.websites {
            w.open &= s.online_features;
        }
        if let Some(old) = s.alerts.take() {
            for (kind, clip) in OLD_ALERTS {
                if let Some(&on) = old.get(kind) {
                    s.voice_main.insert(clip.into(), on);
                    s.voice_alts.insert(clip.into(), on);
                }
            }
        }
        s
    }

    /// These settings with the fields in `patch` replaced (other fields are kept).
    pub fn merge(&self, patch: serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
        let mut value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let serde_json::Value::Object(fields) = &mut value {
            fields.extend(patch);
        }
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Write then rename, so a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_bad_file_gives_defaults_and_save_round_trips() {
        let dir = std::env::temp_dir().join(format!("vigil-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());

        let mut s = Settings { layout: "column".into(), locked: true, voice: false, ..Settings::default() };
        s.main = Some("Test Pilot Bravo".into());
        s.tile_scale.insert("Test Pilot Alpha".into(), 1.25);
        s.position = Some((100, -20));
        s.layout = "free".into();
        s.free_positions.insert("Test Pilot Alpha".into(), (40.0, 812.5));
        s.travel_open = true;
        s.travel_rect = Some((-1200, 300, 480, 330));
        s.travel_mini = Some((200.0, 140.0));
        s.travel_stat = "deaths".into();
        s.context_open = true;
        s.context_rect = Some((40, 60, 300, 405));
        s.context_zoom = 1.25;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);

        // Unknown or missing fields: the rest still loads (`sites_path` was removed 2026-12-16).
        std::fs::write(&path, r#"{"locked": true, "future": 1, "sites_path": "C:\\Sites\\sites.json"}"#).unwrap();
        assert_eq!(Settings::load(&path), Settings { locked: true, ..Settings::default() });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_window_defaults_follow_the_spec() {
        let s = Settings::default();
        assert_eq!((s.tiles_opacity, s.travel_opacity, s.context_opacity), (0.12, 0.18, 0.18));
        assert!(!s.no_flashing && s.hide_unless_front);
        assert_eq!(s.hotkey, "Ctrl+Shift+V");
        assert_eq!((s.voice_mode.as_str(), s.volume, s.ear.as_str()), ("tactical", 0.7, "both"));
        assert_eq!(s.voice_name, "artaius");
        assert_eq!((s.voice_main.len(), s.voice_alts.len()), (23, 23));
        assert_eq!(s.voice_main.values().filter(|on| **on).count(), 22, "every clip on for the main but Hold full");
        assert_eq!(s.voice_alts.values().filter(|on| **on).count(), 12, "11 + intel Hostiles");
        assert!(!s.voice_main["hold_full"] && s.voice_main["jumped"] && !s.voice_alts["jumped"]);
        assert_eq!(s.danger_zone, 5);
        assert_eq!(s.clear_words, ["clr", "clear", "nv"]);
        assert_eq!(s.ignore_words, ["status", "?"]);
        assert_eq!(s.fit_skills, 4, "IV");
        assert!(s.friendly_tags.is_empty() && s.intel_channels.is_empty());
    }

    #[test]
    fn old_alert_switches_carry_over_to_both_columns() {
        let dir = std::env::temp_dir().join(format!("vigil-settings-old-{}", std::process::id()));
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"alerts": {"scrambled": false, "hold_full": true}}"#).unwrap();
        let s = Settings::load(&path);
        assert!(!s.voice_main["warp_scramble"] && !s.voice_alts["warp_scramble"]);
        assert!(s.voice_main["hold_full"] && s.voice_alts["hold_full"]);
        assert!(s.voice_main["under_attack"] && s.alerts.is_none());
        s.save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("\"alerts\""), "not written back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_features_are_on_by_default_and_off_keeps_the_mapper_closed() {
        let path = std::env::temp_dir().join(format!("vigil-settings-online-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"mapper_open": true}"#).unwrap();
        let s = Settings::load(&path);
        assert!(s.online_features && s.mapper_open, "an older file: on");
        std::fs::write(&path, r#"{"mapper_open": true, "online_features": false}"#).unwrap();
        let s = Settings::load(&path);
        assert!(!s.online_features && !s.mapper_open);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn client_previews_are_off_by_default_and_an_old_file_loads_with_them_off() {
        let s = Settings::default();
        assert!(!s.preview_on);
        assert_eq!((s.preview_side.as_str(), s.preview_size, s.preview_opacity, s.preview_zoom), ("top", 1.0, 1.0, 3.0));
        assert!(s.preview_pilots.is_empty());
        let path = std::env::temp_dir().join(format!("vigil-settings-preview-{}.json", std::process::id()));
        // A settings file from before client previews (0.1.10).
        std::fs::write(&path, r#"{"layout": "column", "tile_scale": {"Test Pilot Alpha": 1.2}}"#).unwrap();
        let old = Settings::load(&path);
        assert!(!old.preview_on && old.preview_pilots.is_empty() && old.layout == "column");
        // A pilot's own side and size round-trip; RESET (an empty map) clears them.
        let mut s = Settings { preview_on: true, ..Settings::default() };
        s.preview_pilots.insert("Test Pilot Alpha".into(), PilotPreview { side: Some("left".into()), size: None });
        s.preview_pilots.insert("Test Pilot Bravo".into(), PilotPreview { side: None, size: Some(1.4) });
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let reset = s.merge(serde_json::json!({ "preview_pilots": {} }).as_object().unwrap().clone()).unwrap();
        assert!(reset.preview_pilots.is_empty() && reset.preview_on);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn merge_replaces_only_the_fields_sent() {
        let s = Settings { locked: true, travel_mini: Some((200.0, 150.0)), ..Settings::default() };
        let patch = serde_json::json!({ "travel_open": true, "travel_rect": [10, 20, 480, 330], "travel_mini": [180.5, 120] });
        let merged = s.merge(patch.as_object().unwrap().clone()).unwrap();
        assert_eq!(
            merged,
            Settings { travel_open: true, travel_rect: Some((10, 20, 480, 330)), travel_mini: Some((180.5, 120.0)), ..s.clone() }
        );
        let bad = serde_json::json!({ "locked": "yes" });
        assert!(s.merge(bad.as_object().unwrap().clone()).is_err(), "a wrong type is refused, nothing changes");
    }
}
