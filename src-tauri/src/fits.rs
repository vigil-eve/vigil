//! A copied fit, turned into its ship's shield, armor and hull by EVEShipFit's dogma engine
//! (https://github.com/EVEShipFit/dogma-engine, MIT) with EVEShipFit's data files (CCP's
//! static data; `tools/fetch_esf_data.py`, bundled with the app).
//!
//! The copied text goes straight to EVEShipFit's EFT reader and is dropped: only the numbers
//! are kept (CLAUDE.md rule 6). Assumed: every skill at one level (V by default), no implants,
//! boosters, fleet bonuses or overheating, the ship at full health.
//!
//! A fit stays with its character until the logs show that character in another ship type.
//! Fits are saved (ship and numbers only) in `fits.json` next to the settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use esf_data::{InfoNameSde, Names, Sde};
use serde::{Deserialize, Serialize};

const SKILL_CATEGORY: i32 = 16;
const SHIELD: i32 = 263;
const ARMOR: i32 = 265;
const HULL: i32 = 9;
/// EVEShipFit's own attributes (negative IDs): effective HP against an even damage profile.
const SHIELD_EHP: i32 = -30;
const ARMOR_EHP: i32 = -28;
const HULL_EHP: i32 = -29;
const EHP: i32 = -43;
const CAPACITOR: i32 = 482;
/// Capacitor recharge time (ms).
const CAP_RECHARGE: i32 = 55;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitStats {
    /// The ship as the copied fit names it (the client's language, as in the logs).
    pub ship: String,
    /// The ship's English name, from the data.
    pub ship_en: String,
    pub ship_type_id: i32,
    pub shield: f64,
    pub armor: f64,
    pub hull: f64,
    pub shield_ehp: f64,
    pub armor_ehp: f64,
    pub hull_ehp: f64,
    pub ehp: f64,
    /// Capacitor (GJ) and its full recharge time (s); 0 in fits saved before they were kept.
    #[serde(default)]
    pub capacitor: f64,
    #[serde(default)]
    pub cap_recharge: f64,
    /// Skill level assumed for every skill.
    pub skills: u8,
    /// When it was copied (ms).
    pub at: i64,
}

impl FitStats {
    /// The ship the logs name is not this fit's ship.
    pub fn other_ship(&self, logged: &str) -> bool {
        let logged = logged.trim();
        !logged.eq_ignore_ascii_case(self.ship.trim()) && !logged.eq_ignore_ascii_case(self.ship_en.trim())
    }
}

// ---- the data, read once ---------------------------------------------------------------------------

struct Data {
    sde: Sde,
    names: Option<Names>,
}

static DIR: OnceLock<Vec<PathBuf>> = OnceLock::new();
static DATA: OnceLock<Option<Data>> = OnceLock::new();

/// Where to look for sde.dat, first found wins (set once at start). names.dat (fits from
/// non-English clients) is no longer shipped: Vigil supports English clients only; it is still
/// used if present.
pub fn set_data_dirs(dirs: Vec<PathBuf>) {
    let _ = DIR.set(dirs);
}

fn data() -> Option<&'static Data> {
    DATA.get_or_init(|| {
        let dir = DIR.get()?.iter().find(|d| d.join("sde.dat").is_file())?;
        let sde = Sde::new(std::fs::read(dir.join("sde.dat")).ok()?).ok()?;
        let names = std::fs::read(dir.join("names.dat")).ok().and_then(|b| Names::new(b).ok());
        Some(Data { sde, names })
    })
    .as_ref()
}

/// The numbers for an EFT fit (the text EVE copies), every skill at `skills`.
pub fn compute(eft: &str, skills: u8, at: i64) -> Result<FitStats, String> {
    let data = data().ok_or("the fit data files are missing (run tools/fetch_esf_data.py)")?;
    compute_with(&data.sde, data.names.as_ref(), eft, skills, at)
}

fn compute_with(sde: &Sde, names: Option<&Names>, eft: &str, skills: u8, at: i64) -> Result<FitStats, String> {
    let info = InfoNameSde::new(sde, names).map_err(|e| e.to_string())?;
    let mut fit = esf_format::eft::load_eft(&info, eft).map_err(|e| e.to_string())?;
    let level = skills.min(5);
    for t in sde.types() {
        if t.category_id() == SKILL_CATEGORY {
            fit.character.skills.insert(t.id(), level);
        }
    }
    let calc = esf_dogma_engine::calculate(sde, &fit, &esf_dogma_engine::Options::default());
    let get = |id: i32| calc.ship.attributes.get(&id).map_or(0.0, |a| a.value);
    // The ship's name as copied: the first line, "[Ship, Fit name]".
    let ship = eft
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .and_then(|l| l.strip_prefix('['))
        .and_then(|l| l.split(',').next())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    Ok(FitStats {
        ship_en: sde.get_type(fit.ship.type_id).map(|t| t.name().to_owned()).unwrap_or_else(|| ship.clone()),
        ship,
        ship_type_id: fit.ship.type_id,
        shield: get(SHIELD),
        armor: get(ARMOR),
        hull: get(HULL),
        shield_ehp: get(SHIELD_EHP),
        armor_ehp: get(ARMOR_EHP),
        hull_ehp: get(HULL_EHP),
        ehp: get(EHP),
        capacitor: get(CAPACITOR),
        cap_recharge: get(CAP_RECHARGE) / 1000.0,
        skills: level,
        at,
    })
}

// ---- the fits kept -----------------------------------------------------------------------------------

/// The latest fit per character, saved in fits.json.
#[derive(Debug, Default)]
pub struct Fits {
    pub by_character: BTreeMap<String, FitStats>,
    path: Option<PathBuf>,
    /// Goes up with every change (the overlay is told).
    pub version: u64,
}

impl Fits {
    pub fn load(path: &Path) -> Fits {
        let by_character = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Fits { by_character, path: Some(path.to_owned()), version: 1 }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.by_character) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    pub fn set(&mut self, character: &str, stats: FitStats) {
        self.by_character.insert(character.to_owned(), stats);
        self.version += 1;
        self.save();
    }

    /// Drops the fit of each character the logs show in another ship. True if any went.
    /// Drops the fits of characters that ESI shows in another ship type (signed-in
    /// characters). Returns true when one was dropped.
    pub fn check_ship_types<'a>(&mut self, ships: impl IntoIterator<Item = (&'a str, u32)>) -> bool {
        let mut gone = false;
        for (character, type_id) in ships {
            if self.by_character.get(character).is_some_and(|f| i64::from(f.ship_type_id) != i64::from(type_id)) {
                self.by_character.remove(character);
                gone = true;
            }
        }
        if gone {
            self.version += 1;
            self.save();
        }
        gone
    }

    pub fn check_ships<'a>(&mut self, ships: impl IntoIterator<Item = (&'a str, &'a str)>) -> bool {
        let mut gone = false;
        for (character, ship) in ships {
            if self.by_character.get(character).is_some_and(|f| f.other_ship(ship)) {
                self.by_character.remove(character);
                gone = true;
            }
        }
        if gone {
            self.version += 1;
            self.save();
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(ship: &str, ship_en: &str) -> FitStats {
        FitStats {
            ship: ship.into(),
            ship_en: ship_en.into(),
            ship_type_id: 587,
            shield: 1.0,
            armor: 1.0,
            hull: 1.0,
            shield_ehp: 1.0,
            armor_ehp: 1.0,
            hull_ehp: 1.0,
            ehp: 3.0,
            capacitor: 0.0,
            cap_recharge: 0.0,
            skills: 5,
            at: 1,
        }
    }

    #[test]
    fn a_fit_stays_until_another_ship_is_seen_and_is_saved() {
        let dir = std::env::temp_dir().join(format!("vigil-fits-test-{}", std::process::id()));
        let path = dir.join("fits.json");
        let mut f = Fits::load(&path);
        f.set("Test Pilot Alpha", stats("Rifter", "Rifter"));
        f.set("Test Pilot Bravo", stats("Rifter", "Rifter"));
        assert!(!f.check_ships([("Test Pilot Alpha", "rifter")]), "same ship, any case");
        assert!(f.check_ships([("Test Pilot Alpha", "Tengu")]));
        assert!(!f.by_character.contains_key("Test Pilot Alpha"));
        let again = Fits::load(&path);
        assert_eq!(again.by_character.keys().collect::<Vec<_>>(), ["Test Pilot Bravo"], "kept across restarts");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn esi_ship_type_drops_a_fit_for_another_ship() {
        let dir = std::env::temp_dir().join(format!("vigil-fits-types-{}", std::process::id()));
        let mut f = Fits::load(&dir.join("fits.json"));
        f.set("Test Pilot Alpha", stats("Rifter", "Rifter"));
        assert!(!f.check_ship_types([("Test Pilot Alpha", 587)]), "same type");
        assert!(f.check_ship_types([("Test Pilot Alpha", 22544)]));
        assert!(f.by_character.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_logged_ship_may_be_in_the_clients_language() {
        let s = stats("Frelon", "Rifter");
        assert!(!s.other_ship("Frelon") && !s.other_ship("Rifter") && s.other_ship("Tengu"));
    }

    /// Needs data/esf (tools/fetch_esf_data.py); skipped without it.
    #[test]
    fn a_copied_fit_gives_shield_armor_and_hull() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/esf");
        let Ok(bytes) = std::fs::read(dir.join("sde.dat")) else {
            eprintln!("data/esf/sde.dat missing: skipped");
            return;
        };
        let sde = Sde::new(bytes).unwrap();
        let eft = "[Rifter, Test Fit]\r\nDamage Control II\r\n200mm Steel Plates II\r\n\r\n1MN Afterburner II\r\nWarp Scrambler II\r\n\r\n200mm AutoCannon II, EMP S\r\n\r\nSmall Trimark Armor Pump I\r\n";
        let s = compute_with(&sde, None, eft, 5, 7).unwrap();
        assert_eq!((s.ship.as_str(), s.ship_en.as_str(), s.ship_type_id, s.skills), ("Rifter", "Rifter", 587, 5));
        // Rifter: 450 shield, 350 hull; skills V add 25% (Shield Management, Mechanics).
        assert_eq!((s.shield, s.hull), (562.5, 437.5));
        assert!(s.armor > 1000.0, "the plate counts: {}", s.armor);
        assert!(s.ehp > s.shield + s.armor + s.hull, "resists raise EHP");
        assert!(s.capacitor > 0.0 && s.cap_recharge > 0.0, "capacitor {} GJ, {} s", s.capacitor, s.cap_recharge);
        let low = compute_with(&sde, None, eft, 0, 7).unwrap();
        assert_eq!((low.shield, low.hull), (450.0, 350.0), "no skills: base values");
        assert!(compute_with(&sde, None, "not a fit", 5, 7).is_err());
    }
}
