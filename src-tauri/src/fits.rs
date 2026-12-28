//! A copied fit, turned into its ship's shield, armor and hull by EVEShipFit's dogma engine
//! (https://github.com/EVEShipFit/dogma-engine, MIT) with EVEShipFit's data files (CCP's
//! static data; `tools/fetch_esf_data.py`, bundled with the app).
//!
//! The copied text goes straight to EVEShipFit's EFT reader and is dropped: only the numbers
//! are kept (CLAUDE.md rule 6). Assumed: every skill at one level (V by default), no implants,
//! boosters, fleet bonuses or overheating, the ship at full health.
//!
//! The fit's own tank (local shield boosters, armor repairers, cap boosters and their charges,
//! the capacitor and shield recharge) is kept too, for the self repair model
//! (crates/rules/src/selfrep.rs): every number comes from the engine.
//!
//! A fit stays with its character until the logs show that character in another ship type.
//! Fits are saved (ship and numbers only) in `fits.json` next to the settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use esf_data::{InfoName, InfoNameSde, Names, Sde};
use esf_dogma_engine::{Calculation, Charge, Fit, Slot, State};
use rules::{CapBooster, Charges, LocalRep, LocalTank};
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
/// Shield recharge time (ms).
const SHIELD_RECHARGE: i32 = 479;

/// Module groups the self repair model runs.
const SHIELD_BOOSTER: i32 = 40;
const ARMOR_REPAIRER: i32 = 62;
const CAP_BOOSTER: i32 = 76;
const ANCILLARY_SHIELD_BOOSTER: i32 = 1156;
const ANCILLARY_ARMOR_REPAIRER: i32 = 1199;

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
    /// The fit's own tank for the self repair model; none in fits saved before it was kept
    /// (copy the fit again).
    #[serde(default)]
    pub tank: Option<LocalTank>,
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
    let assumed = assume_charges(sde, &info, &mut fit);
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
        tank: Some(local_tank(sde, &info, &fit, &calc, &assumed)),
        at,
    })
}

// ---- the fit's own tank --------------------------------------------------------------------------

fn group_of(sde: &Sde, type_id: i32) -> i32 {
    sde.get_type(type_id).map_or(0, |t| t.group_id())
}

fn type_name(sde: &Sde, type_id: i32) -> String {
    sde.get_type(type_id).map(|t| t.name().to_owned()).unwrap_or_default()
}

/// A base attribute of a type, by name.
fn base_attr(info: &InfoNameSde, type_id: i32, name: &str) -> Option<f64> {
    let id = info.attribute_name_to_id(name)?;
    info.get_dogma_attributes(type_id)?.iter().find(|a| a.attribute_id() == id).map(|a| f64::from(a.value()))
}

fn is_module(slot: &Slot) -> bool {
    matches!(slot, Slot::High(_) | Slot::Medium(_) | Slot::Low(_) | Slot::Rig(_) | Slot::Subsystem(_))
}

fn running(state: &State) -> bool {
    matches!(state, State::Active | State::Overload)
}

/// Loads the usual charge into each ancillary shield booster, ancillary armor repairer and cap
/// booster the copied fit left empty (owner, 2026-12-21): nanite paste, or the largest Navy Cap
/// Booster of the module's charge size that fits. Returns the items given one.
fn assume_charges(sde: &Sde, info: &InfoNameSde, fit: &mut Fit) -> Vec<usize> {
    let mut assumed = Vec::new();
    for i in 0..fit.items.len() {
        let item = &fit.items[i];
        if item.charge.is_some() || !is_module(&item.slot) || !running(&item.state) {
            continue;
        }
        let group = group_of(sde, item.type_id);
        let charge = match group {
            ANCILLARY_ARMOR_REPAIRER => info.type_name_to_id("Nanite Repair Paste"),
            ANCILLARY_SHIELD_BOOSTER | CAP_BOOSTER => {
                let size = base_attr(info, item.type_id, "chargeSize");
                let capacity = sde.get_type(item.type_id).and_then(|t| t.capacity()).map_or(0.0, f64::from);
                [25, 50, 75, 100, 150, 200, 400, 800, 3200]
                    .iter()
                    .filter_map(|n| info.type_name_to_id(&format!("Navy Cap Booster {n}")))
                    .filter(|&c| size.is_none() || base_attr(info, c, "chargeSize") == size)
                    .filter(|&c| sde.get_type(c).and_then(|t| t.volume()).is_some_and(|v| f64::from(v) <= capacity + 1e-6))
                    .max_by(|a, b| {
                        let v = |c: i32| sde.get_type(c).and_then(|t| t.volume()).unwrap_or(0.0);
                        v(*a).total_cmp(&v(*b))
                    })
            }
            _ => None,
        };
        if let Some(type_id) = charge {
            fit.items[i].charge = Some(Charge { type_id });
            assumed.push(i);
        }
    }
    assumed
}

/// The local reps, cap boosters and capacitor of a calculated fit, for the self repair model.
fn local_tank(sde: &Sde, info: &InfoNameSde, fit: &Fit, calc: &Calculation, assumed: &[usize]) -> LocalTank {
    let id = |name: &str| info.attribute_name_to_id(name).unwrap_or(i32::MIN);
    let attr = |r: &esf_dogma_engine::ItemResult, name: &str| r.attributes.get(&id(name)).map(|a| a.value);
    let ship = |a: i32| calc.ship.attributes.get(&a).map_or(0.0, |a| a.value);
    // The same fit without the charges of ancillary modules: their numbers when empty.
    let charged = |g: i32| matches!(g, ANCILLARY_SHIELD_BOOSTER | ANCILLARY_ARMOR_REPAIRER);
    let mut dry_fit = fit.clone();
    for item in &mut dry_fit.items {
        if charged(group_of(sde, item.type_id)) {
            item.charge = None;
        }
    }
    let dry = esf_dogma_engine::calculate(sde, &dry_fit, &esf_dogma_engine::Options::default());

    let mut tank = LocalTank {
        capacitor: ship(CAPACITOR),
        cap_recharge: ship(CAP_RECHARGE) / 1000.0,
        shield_recharge: ship(SHIELD_RECHARGE) / 1000.0,
        ..LocalTank::default()
    };
    for (i, (item, r)) in fit.items.iter().zip(&calc.items).enumerate() {
        if matches!(item.slot, Slot::Cargo) {
            *tank.cargo.entry(item.type_id).or_default() += item.quantity;
            continue;
        }
        if !is_module(&item.slot) || !running(&r.state) {
            continue;
        }
        let group = group_of(sde, item.type_id);
        let module = type_name(sde, item.type_id);
        let cycle = attr(r, "duration").unwrap_or(0.0) / 1000.0;
        let charges = item.charge.as_ref().map(|c| {
            let volume = sde.get_type(c.type_id).and_then(|t| t.volume()).map_or(0.0, f64::from);
            let capacity = attr(r, "capacity").unwrap_or(0.0);
            Charges {
                charge_type: c.type_id,
                charge: type_name(sde, c.type_id),
                per_load: if volume > 0.0 { (capacity / volume + 1e-6).floor() as u32 } else { 0 },
                per_cycle: attr(r, "chargeRate").unwrap_or(1.0).max(1.0) as u32,
                reload: attr(r, "reloadTime").unwrap_or(0.0) / 1000.0,
                assumed: assumed.contains(&i),
            }
        });
        let layer = match group {
            SHIELD_BOOSTER | ANCILLARY_SHIELD_BOOSTER => Some((0, "shieldBonus")),
            ARMOR_REPAIRER | ANCILLARY_ARMOR_REPAIRER => Some((1, "armorDamageAmount")),
            _ => None,
        };
        if let Some((layer, amount)) = layer.filter(|_| cycle > 0.0) {
            let d = &dry.items[i];
            let has = |x: Option<f64>| x.unwrap_or(0.0);
            tank.reps.push(LocalRep {
                module,
                layer,
                amount: has(attr(r, amount)),
                amount_dry: if charged(group) { has(attr(d, amount)) } else { has(attr(r, amount)) },
                cap: has(attr(r, "capacitorNeed")),
                cap_dry: if charged(group) { has(attr(d, "capacitorNeed")) } else { has(attr(r, "capacitorNeed")) },
                cycle,
                charges: charges.filter(|_| charged(group)),
            });
        } else if group == CAP_BOOSTER {
            if let (Some(charges), Some(c)) = (charges, &r.charge) {
                let gj = c.attributes.get(&id("capacitorBonus")).map_or(0.0, |a| a.value);
                if gj > 0.0 && cycle > 0.0 {
                    tank.cap_boosters.push(CapBooster { module, gj, cycle, charges });
                }
            }
        } else {
            // Every other running module's capacitor use (a nosferatu's gain taken off).
            tank.other_cap += attr(r, "capacitorPeakLoad").unwrap_or(0.0);
        }
    }
    tank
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

    /// Drops the fit of each character the logs show in another ship: only when the line naming
    /// that ship came after the fit was copied (`at`, ms), so a stale ship (a capsule before a
    /// reship) never drops a newer fit. Returns true when one was dropped.
    pub fn check_ships<'a>(&mut self, ships: impl IntoIterator<Item = (&'a str, &'a str, i64)>) -> bool {
        let mut gone = false;
        for (character, ship, at) in ships {
            if self.by_character.get(character).is_some_and(|f| at > f.at && f.other_ship(ship)) {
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
            tank: None,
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
        // The fits were copied at 1 ms; ships named by log lines at 0 ms came before them.
        assert!(!f.check_ships([("Test Pilot Alpha", "Capsule", 0)]), "a ship named before the copy is stale");
        assert!(!f.check_ships([("Test Pilot Alpha", "rifter", 2)]), "same ship, any case");
        assert!(f.check_ships([("Test Pilot Alpha", "Tengu", 2)]));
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

/// The self repair numbers against pyfa (tests/selfrep, tools/selfrep_pyfa.py).
#[cfg(test)]
mod selfrep_vs_pyfa {
    use super::*;

    fn data() -> Option<Sde> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/esf");
        std::fs::read(dir.join("sde.dat")).ok().map(|b| Sde::new(b).unwrap())
    }

    fn cases() -> (PathBuf, serde_json::Value) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/selfrep");
        let pyfa = serde_json::from_str(&std::fs::read_to_string(dir.join("pyfa.json")).unwrap()).unwrap();
        (dir.join("fits"), pyfa)
    }

    /// Within 0.5% (pyfa and EVEShipFit round attributes a little differently).
    fn near(ours: f64, pyfa: f64, what: &str) {
        let tol = (pyfa.abs() * 0.005).max(1e-6);
        assert!((ours - pyfa).abs() <= tol, "{what}: ours {ours}, pyfa {pyfa}");
    }

    /// Every test fit: the reps, cap boosters, charges, capacitor and regen agree with pyfa
    /// within 0.5%; the time to cap out within 3 s or 5% (pyfa staggers each module's cycles,
    /// Vigil averages the other modules and counts whole seconds); a fit pyfa calls stable, or
    /// that lasts past Vigil's 10 minute look-ahead, holds.
    #[test]
    fn the_test_fits_agree_with_pyfa() {
        let Some(sde) = data() else {
            eprintln!("data/esf/sde.dat missing: skipped");
            return;
        };
        let (fits, pyfa) = cases();
        let all = pyfa["fits"].as_object().unwrap();
        assert!(all.len() >= 11, "the owner's list of fits");
        let f = |v: &serde_json::Value| v.as_f64().unwrap();
        for (file, p) in all {
            let eft = std::fs::read_to_string(fits.join(file)).unwrap();
            let s = compute_with(&sde, None, &eft, 5, 0).unwrap();
            let t = s.tank.as_ref().unwrap();
            let w = |x: &str| format!("{file} {x}");
            near(s.shield, f(&p["shield"]), &w("shield"));
            near(s.armor, f(&p["armor"]), &w("armor"));
            near(s.hull, f(&p["hull"]), &w("hull"));
            near(t.capacitor, f(&p["capacitor"]), &w("capacitor"));
            near(t.cap_recharge, f(&p["cap_recharge_s"]), &w("cap recharge"));
            near(t.shield_recharge, f(&p["shield_recharge_s"]), &w("shield recharge"));
            near(t.regen_peak(s.shield), f(&p["passive_shield_peak"]), &w("regen peak"));
            let [shield, armor] = t.rep_rates();
            near(shield, f(&p["shield_rep_hp_s"]), &w("shield HP/s"));
            near(armor, f(&p["armor_rep_hp_s"]), &w("armor HP/s"));

            // Module by module, in name order.
            let mut theirs: Vec<&serde_json::Value> = p["modules"].as_array().unwrap().iter().collect();
            theirs.sort_by_key(|m| m["module"].as_str().unwrap().to_owned());
            let mut reps: Vec<&LocalRep> = t.reps.iter().collect();
            reps.sort_by_key(|r| r.module.clone());
            let mut boosters: Vec<&CapBooster> = t.cap_boosters.iter().collect();
            boosters.sort_by_key(|b| b.module.clone());
            let (their_reps, their_boosters): (Vec<_>, Vec<_>) = theirs.into_iter().partition(|m| m.get("amount").is_some());
            assert_eq!(reps.len(), their_reps.len(), "{file}: local reps");
            assert_eq!(boosters.len(), their_boosters.len(), "{file}: cap boosters");
            for (r, m) in reps.iter().zip(&their_reps) {
                let w = |x: &str| format!("{file} {} {x}", r.module);
                assert_eq!(r.module, m["module"].as_str().unwrap());
                // pyfa's amount leaves out an AAR's paste bonus: compare it with ours empty.
                near(r.amount_dry, f(&m["amount"]), &w("amount"));
                near(r.cycle, f(&m["cycle_s"]), &w("cycle"));
                near(r.cap, f(&m["cap_per_cycle"]), &w("cap per cycle"));
                if let Some(c) = &r.charges {
                    assert_eq!(i64::from(c.per_load), m["charges_per_load"].as_i64().unwrap(), "{}", w("charges per load"));
                    near(c.reload, f(&m["reload_s"]), &w("reload"));
                }
            }
            for (b, m) in boosters.iter().zip(&their_boosters) {
                let w = |x: &str| format!("{file} {} {x}", b.module);
                assert_eq!(b.module, m["module"].as_str().unwrap());
                near(b.gj, f(&m["cap_per_charge"]), &w("GJ per charge"));
                near(b.cycle, f(&m["cycle_s"]), &w("cycle"));
                assert_eq!(i64::from(b.charges.per_load), m["charges_per_load"].as_i64().unwrap(), "{}", w("charges per load"));
            }

            let ours = t.cap_empty_in(0.0);
            let state = f(&p["cap_state"]);
            if p["cap_stable"].as_bool().unwrap() || state > 600.0 {
                assert_eq!(ours, None, "{file}: pyfa says it holds ({state})");
            } else {
                let ours = ours.unwrap_or_else(|| panic!("{file}: pyfa says empty in {state} s, ours holds"));
                assert!((ours - state).abs() <= (state * 0.05).max(3.0), "{file}: empty in {ours} s, pyfa {state} s");
            }
        }
    }

    #[test]
    fn a_fit_without_local_reps_has_none() {
        let Some(sde) = data() else { return };
        let (fits, _) = cases();
        let eft = std::fs::read_to_string(fits.join("11-rifter-no-reps.txt")).unwrap();
        let t = compute_with(&sde, None, &eft, 5, 0).unwrap().tank.unwrap();
        assert!(t.reps.is_empty() && t.cap_boosters.is_empty());
    }

    /// The passive Gila (owner, 2026-12-23): its spare relay and DDAs in cargo are not fitted.
    /// With the spare relay fitted instead, the recharge would be shorter.
    #[test]
    fn spare_modules_in_cargo_are_not_counted_as_fitted() {
        let Some(sde) = data() else { return };
        let (fits, _) = cases();
        // Line endings as checked out (CRLF on Windows runners).
        let eft = std::fs::read_to_string(fits.join("12-gila-passive-shield.txt")).unwrap().replace("\r\n", "\n");
        let s = compute_with(&sde, None, &eft, 5, 0).unwrap();
        let t = s.tank.as_ref().unwrap();
        assert!(t.reps.is_empty() && t.cap_boosters.is_empty(), "a passive fit");
        let info = InfoNameSde::new(&sde, None).unwrap();
        let id = |n: &str| info.type_name_to_id(n).unwrap();
        assert_eq!(t.cargo.get(&id("Shield Power Relay II")), Some(&1));
        assert_eq!(t.cargo.get(&id("Drone Damage Amplifier II")), Some(&2));
        let three = eft.replacen("Shield Power Relay II\n", "Shield Power Relay II\nShield Power Relay II\n", 1);
        let more = compute_with(&sde, None, &three, 5, 0).unwrap();
        assert!(more.tank.unwrap().shield_recharge < t.shield_recharge - 1.0, "a third relay would show");
    }

    #[test]
    fn empty_ancillary_modules_get_the_usual_charge() {
        let Some(sde) = data() else { return };
        let eft = "[Hawk, Test Empty ASB]\nMedium Ancillary Shield Booster\n";
        let t = compute_with(&sde, None, eft, 5, 0).unwrap().tank.unwrap();
        let c = t.reps[0].charges.as_ref().expect("a charge is assumed");
        assert!(c.assumed && c.charge.starts_with("Navy Cap Booster") && c.per_load > 0, "{c:?}");
        assert_eq!(t.reps[0].cap, 0.0, "charged: no capacitor");
        assert!(t.reps[0].cap_dry > 0.0, "empty: it runs on capacitor");
        let eft = "[Myrmidon, Test Empty AAR]\nMedium Ancillary Armor Repairer\n";
        let t = compute_with(&sde, None, eft, 5, 0).unwrap().tank.unwrap();
        let (r, c) = (&t.reps[0], t.reps[0].charges.as_ref().unwrap());
        assert_eq!((c.charge.as_str(), c.per_load, c.per_cycle, c.assumed), ("Nanite Repair Paste", 32, 4, true));
        assert!((r.amount / r.amount_dry - 3.0).abs() < 1e-9, "paste triples it");
    }
}
