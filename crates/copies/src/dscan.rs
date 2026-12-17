//! What a d-scan says: ships by role, hulls worth knowing about, things in space that tell a
//! story (probes, bubbles, tractors, cynos), and a one-line assessment.
//!
//! The rules (roles, signals of interest, field conditions, fleet types, logistics ratio and
//! threat by fleet size) are adapted from Haruspex, rewritten in Rust with Vigil's wording.
//! Types are sorted by type ID with CCP's static data (data/sde) instead of Haruspex's ship
//! list.
//!
//! Haruspex: https://github.com/mogglemoss/haruspex, by mogglemoss (Cormorant Fell).
//! MIT, as stated in its README (the repository has no separate licence file):
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! software and associated documentation files (the "Software"), to deal in the Software
//! without restriction, including without limitation the rights to use, copy, modify, merge,
//! publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
//! to whom the Software is furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies or
//! substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
//! INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
//! PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
//! FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
//! OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
//! DEALINGS IN THE SOFTWARE.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::DscanRow;

// ---- the static data -------------------------------------------------------------------------

/// What Vigil knows about each type that can show on d-scan (vigil_dscan_dictionary.json) and
/// which types are NPCs (vigil_npc_names.json).
pub struct Dictionary {
    types: HashMap<u32, TypeInfo>,
    npcs: HashSet<u32>,
}

#[derive(Deserialize)]
struct TypeFile {
    types: Vec<TypeInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeInfo {
    id: u32,
    name: String,
    group: String,
    vigil_class: String,
}

#[derive(Deserialize)]
struct NpcFile {
    npcs: Vec<Npc>,
}

#[derive(Deserialize)]
struct Npc {
    id: u32,
}

impl Dictionary {
    pub fn from_json(dscan: &str, npcs: &str) -> Result<Dictionary, String> {
        let t: TypeFile = serde_json::from_str(dscan).map_err(|e| format!("d-scan dictionary: {e}"))?;
        let n: NpcFile = serde_json::from_str(npcs).map_err(|e| format!("NPC names: {e}"))?;
        Ok(Dictionary {
            types: t.types.into_iter().map(|x| (x.id, x)).collect(),
            npcs: n.npcs.into_iter().map(|x| x.id).collect(),
        })
    }
}

// ---- the report --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    None,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Combat,
    Recon,
    Logi,
    Hauler,
    Other,
}

pub const ROLES: [Role; 5] = [Role::Combat, Role::Recon, Role::Logi, Role::Hauler, Role::Other];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub ships: u32,
    /// Everything on scan that is not a ship.
    pub others: u32,
    /// Ships per role, in the order of ROLES.
    pub roles: Vec<(Role, u32)>,
    /// Hulls worth knowing about, most threatening group first.
    pub signals: Vec<Signal>,
    pub conditions: Vec<Condition>,
    /// What the group looks like ("Gate camp"), when it looks like something.
    pub fleet: Option<String>,
    /// Plain lines under the fleet type: size, logistics, what the conditions add up to.
    pub lines: Vec<String>,
    /// The same lines as codes (share links carry these, not the words).
    #[serde(skip)]
    pub line_codes: Vec<Line>,
    pub threat: Level,
    pub drones: u32,
    pub fighters: u32,
    pub structures: u32,
    pub wrecks: u32,
    pub npcs: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Signal {
    /// Short chip text ("HIC").
    pub chip: &'static str,
    pub label: &'static str,
    pub level: Level,
    /// Hull name and count, most first.
    pub hulls: Vec<(String, u32)>,
    /// Each hull's type ID, in the order of `hulls` (share links).
    #[serde(skip)]
    pub ids: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Condition {
    /// "Combat Scanner Probe ×4", "Mobile Tractor Unit + 7 wrecks".
    pub what: String,
    /// Why it matters, short.
    pub why: &'static str,
    pub level: Level,
    /// Which condition, and how many (share links): never renumber.
    #[serde(skip)]
    pub code: u8,
    #[serde(skip)]
    pub count: u32,
}

/// The group types. Share links number them by place: add new ones at the end only.
pub const FLEETS: [&str; 10] = [
    "Capital escalation",
    "Black ops drop",
    "Tackle gang",
    "Gate camp",
    "Wormhole hunter gang",
    "Cloaked hunter",
    "Doctrine fleet with EWAR",
    "Doctrine fleet",
    "Nano roam",
    "Industry or PvE",
];

/// One assessment line. Share links number them (`code`): never renumber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    StructuresOnly,
    NoShips,
    OneShip,
    Small(u32),
    Medium(u32),
    LargeWithLogi(u32),
    Large(u32),
    Fleet(u32),
    LogiHeavy(u32),
    LogiHolds(u32),
    LogiLight(u32),
    TackleAndBubble,
}

impl Line {
    /// Its number in a share link, and the number it says.
    pub fn code(self) -> (u8, u32) {
        match self {
            Line::StructuresOnly => (0, 0),
            Line::NoShips => (1, 0),
            Line::OneShip => (2, 0),
            Line::Small(n) => (3, n),
            Line::Medium(n) => (4, n),
            Line::LargeWithLogi(n) => (5, n),
            Line::Large(n) => (6, n),
            Line::Fleet(n) => (7, n),
            Line::LogiHeavy(n) => (8, n),
            Line::LogiHolds(n) => (9, n),
            Line::LogiLight(n) => (10, n),
            Line::TackleAndBubble => (11, 0),
        }
    }

    pub fn text(self) -> String {
        match self {
            Line::StructuresOnly => "No ships, structures only.".into(),
            Line::NoShips => "No ships on scan.".into(),
            Line::OneShip => "One ship. Could be bait.".into(),
            Line::Small(n) => format!("Small group of {n}."),
            Line::Medium(n) => format!("Medium gang of {n}."),
            Line::LargeWithLogi(n) => format!("Large gang of {n} with logistics: they plan to stay."),
            Line::Large(n) => format!("Large gang of {n}."),
            Line::Fleet(n) => format!("Fleet of {n}."),
            Line::LogiHeavy(n) => format!("Logi {n}% of the fleet: heavily supported, hard to break."),
            Line::LogiHolds(n) => format!("Logi {n}% of the fleet: can hold a fight."),
            Line::LogiLight(n) => format!("Logi {n}% of the fleet: light support."),
            Line::TackleAndBubble => "Tackle and a bubble: getting out will be hard.".into(),
        }
    }
}

// ---- sorting -------------------------------------------------------------------------------------

fn role(group: &str) -> Role {
    match group {
        "Covert Ops" | "Force Recon Ship" | "Combat Recon Ship" => Role::Recon,
        "Logistics" | "Logistics Frigate" | "Force Auxiliary" => Role::Logi,
        "Hauler" | "Deep Space Transport" | "Blockade Runner" | "Freighter" | "Jump Freighter"
        | "Capital Industrial Ship" | "Industrial Command Ship" => Role::Hauler,
        "Capsule" | "Shuttle" | "Corvette" | "Mining Barge" | "Exhumer" | "Expedition Frigate"
        | "Expedition Command Ship" | "Prototype Exploration Ship" | "Special Edition Yachts"
        | "Citizen Ships" => Role::Other,
        _ => Role::Combat,
    }
}

const ASTERO: u32 = 33468;
const STRATIOS: u32 = 33470;
const NESTOR: u32 = 33472;

/// Signal groups, most threatening first: (chip, label, level). COMBAT holds every other
/// combat hull (Vigil's addition to Haruspex's groups, owner 2026-12-13).
/// Share links number them by place: add new ones at the end only.
pub const SIGNALS: [(&str, &str, Level); 11] = [
    ("BLOPS", "Black Ops", Level::High),
    ("CAPITAL", "Capital", Level::High),
    ("HIC", "Heavy Interdictor", Level::High),
    ("DICTOR", "Interdictor", Level::High),
    ("T3C", "Strategic Cruiser", Level::Medium),
    ("RECON", "Force Recon", Level::Medium),
    ("COMMAND", "Command Ship", Level::Medium),
    ("COVERT", "Covert Hunter", Level::Medium),
    ("COMBAT", "Combat ships", Level::Medium),
    ("LOGI BS", "Logistics Battleship", Level::Low),
    ("LOGI", "Logistics", Level::Low),
];

fn signal(type_id: u32, group: &str) -> Option<usize> {
    Some(match (type_id, group) {
        (_, "Black Ops") => 0,
        (_, "Carrier" | "Supercarrier" | "Dreadnought" | "Lancer Dreadnought" | "Titan" | "Force Auxiliary" | "Command Carrier") => 1,
        (_, "Heavy Interdiction Cruiser") => 2,
        (_, "Interdictor") => 3,
        (_, "Strategic Cruiser") => 4,
        (_, "Force Recon Ship" | "Combat Recon Ship") => 5,
        (_, "Command Ship") => 6,
        (ASTERO | STRATIOS, _) | (_, "Covert Ops") => 7,
        (NESTOR, _) => 9,
        (_, "Logistics" | "Logistics Frigate") => 10,
        _ if role(group) == Role::Combat => 8,
        _ => return None,
    })
}

#[derive(Default)]
struct Tally {
    roles: HashMap<Role, u32>,
    /// Per signal group: hull name to (type ID, count).
    signals: Vec<HashMap<String, (u32, u32)>>,
    combat_probes: u32,
    core_probes: u32,
    bubble_probes: u32,
    anchored_bubbles: u32,
    tractors: u32,
    cynos: u32,
    drones: u32,
    fighters: u32,
    structures: u32,
    wrecks: u32,
    npcs: u32,
    others: u32,
}

/// Reads a d-scan. `jspace`: the pilot is in a wormhole (no gates, so no gate camps).
pub fn analyse(rows: &[DscanRow], dict: &Dictionary, jspace: bool) -> Report {
    let mut t = Tally { signals: vec![HashMap::new(); SIGNALS.len()], ..Tally::default() };
    for row in rows {
        let known = dict.types.get(&row.type_id);
        if let Some(info) = known.filter(|i| i.vigil_class == "ship") {
            *t.roles.entry(role(&info.group)).or_default() += 1;
            if let Some(i) = signal(row.type_id, &info.group) {
                t.signals[i].entry(info.name.clone()).or_insert((row.type_id, 0)).1 += 1;
            }
            continue;
        }
        t.others += 1;
        // The dictionary's English name when known; else what EVE wrote.
        let name = known.map_or(row.type_name.as_str(), |i| i.name.as_str());
        match known.map(|i| i.vigil_class.as_str()) {
            Some("drone") => t.drones += 1,
            Some("fighter") => t.fighters += 1,
            Some("probe") if name.contains("Combat Scanner Probe") => t.combat_probes += 1,
            Some("probe") if name.contains("Core Scanner Probe") => t.core_probes += 1,
            Some("bubble") if known.is_some_and(|i| i.group == "Interdiction Probe") => t.bubble_probes += 1,
            Some("bubble") => t.anchored_bubbles += 1,
            Some("tractor") => t.tractors += 1,
            Some("structure" | "starbase") => t.structures += 1,
            Some("wreck") => t.wrecks += 1,
            Some("deployable") if name.contains("Cynosural Beacon") => t.cynos += 1,
            Some(_) => {}
            None if dict.npcs.contains(&row.type_id) => t.npcs += 1,
            None if name.contains("Wreck") => t.wrecks += 1,
            None if name.contains("Cynosural Field") => t.cynos += 1,
            None => {}
        }
    }
    report(t, jspace)
}

fn report(t: Tally, jspace: bool) -> Report {
    let n = |r: Role| t.roles.get(&r).copied().unwrap_or(0);
    let ships: u32 = t.roles.values().sum();
    let (combat, recon, logi, hauler) = (n(Role::Combat), n(Role::Recon), n(Role::Logi), n(Role::Hauler));
    let count = |i: usize| t.signals[i].values().map(|(_, c)| c).sum::<u32>();
    let (blops, capital, hic, dictor, t3, frecon, _command, covert) =
        (count(0), count(1), count(2), count(3), count(4), count(5), count(6), count(7));

    let signals = SIGNALS
        .iter()
        .zip(&t.signals)
        .filter(|(_, hulls)| !hulls.is_empty())
        .map(|(&(chip, label, level), hulls)| {
            let mut sorted: Vec<(&String, u32, u32)> = hulls.iter().map(|(h, &(id, c))| (h, id, c)).collect();
            sorted.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(b.0)));
            let hulls = sorted.iter().map(|&(h, _, c)| (h.clone(), c)).collect();
            Signal { chip, label, level, hulls, ids: sorted.iter().map(|x| x.1).collect() }
        })
        .collect();

    let times = |what: &str, k: u32| if k > 1 { format!("{what} ×{k}") } else { what.to_owned() };
    let mut conditions = Vec::new();
    if t.combat_probes > 0 {
        conditions.push(Condition { what: times("Combat Scanner Probe", t.combat_probes), why: "someone may be hunting", level: Level::High, code: 0, count: t.combat_probes });
    }
    if t.bubble_probes > 0 {
        conditions.push(Condition { what: times("Warp Disruption Probe", t.bubble_probes), why: "a bubble is up", level: Level::High, code: 1, count: t.bubble_probes });
    }
    if t.anchored_bubbles > 0 {
        conditions.push(Condition { what: times("Mobile Warp Disruptor", t.anchored_bubbles), why: "an anchored bubble", level: Level::Medium, code: 2, count: t.anchored_bubbles });
    }
    if t.cynos > 0 {
        conditions.push(Condition { what: times("Cynosural field", t.cynos), why: "capitals can jump in", level: Level::High, code: 3, count: t.cynos });
    }
    if t.tractors > 0 {
        let what = times("Mobile Tractor Unit", t.tractors);
        if t.wrecks > 0 {
            conditions.push(Condition { what: format!("{what} + {} wrecks", t.wrecks), why: "a site was just run", level: Level::Low, code: 4, count: t.tractors });
        } else {
            conditions.push(Condition { what, why: "someone is running sites", level: Level::Low, code: 5, count: t.tractors });
        }
    }
    if t.core_probes > 0 {
        conditions.push(Condition { what: times("Core Scanner Probe", t.core_probes), why: "the system is being scanned", level: Level::Low, code: 6, count: t.core_probes });
    }

    // What the group looks like (Haruspex's rules, in its order).
    let hunters = t3 + frecon + covert;
    let fleet = if t.fighters > 0 || capital > 0 {
        Some("Capital escalation")
    } else if blops > 0 {
        Some("Black ops drop")
    } else if dictor + hic >= 1 && combat >= 1 {
        Some(if jspace { "Tackle gang" } else { "Gate camp" })
    } else if hunters >= 2 && ships <= 12 && logi == 0 {
        Some("Wormhole hunter gang")
    } else if ships <= 2 && hunters >= 1 {
        Some("Cloaked hunter")
    } else if logi >= 2 && combat >= 4 {
        Some(if recon >= 1 { "Doctrine fleet with EWAR" } else { "Doctrine fleet" })
    } else if recon >= 1 && combat >= 2 && logi == 0 && ships <= 15 {
        Some("Nano roam")
    } else if hauler >= 1 && dictor + hic + frecon + t3 == 0 {
        Some("Industry or PvE")
    } else {
        None
    };

    // Threat by size (Haruspex's bands), then what raises it.
    let (size, mut threat) = match ships {
        0 if t.structures > 0 => (Line::StructuresOnly, Level::None),
        0 => (Line::NoShips, Level::None),
        1 => (Line::OneShip, Level::Low),
        2..=5 => (Line::Small(ships), Level::Low),
        6..=15 => (Line::Medium(ships), Level::Medium),
        16..=40 if logi >= 3 => (Line::LargeWithLogi(ships), Level::High),
        16..=40 => (Line::Large(ships), Level::Medium),
        _ => (Line::Fleet(ships), Level::High),
    };
    let mut lines = vec![size];
    if logi >= 1 && combat >= 2 {
        let ratio = (logi as f64 / (combat + logi) as f64 * 100.0).round() as u32;
        if ratio >= 30 {
            lines.push(Line::LogiHeavy(ratio));
            threat = threat.max(Level::High);
        } else if ratio >= 20 {
            lines.push(Line::LogiHolds(ratio));
            threat = threat.max(Level::Medium);
        } else if ratio >= 15 {
            lines.push(Line::LogiLight(ratio));
        }
    }
    if matches!(fleet, Some("Capital escalation" | "Black ops drop" | "Gate camp" | "Tackle gang")) {
        threat = threat.max(Level::High);
    } else if fleet.is_some() && ships > 0 {
        threat = threat.max(Level::Low);
    }
    if (hic + dictor > 0 || t.anchored_bubbles > 0) && t.bubble_probes > 0 {
        lines.push(Line::TackleAndBubble);
    }
    if let Some(c) = conditions.iter().map(|c| c.level).max() {
        threat = threat.max(c);
    }

    Report {
        ships,
        others: t.others,
        roles: ROLES.iter().map(|&r| (r, n(r))).collect(),
        signals,
        conditions,
        fleet: fleet.map(str::to_owned),
        lines: lines.iter().map(|l| l.text()).collect(),
        line_codes: lines,
        threat,
        drones: t.drones,
        fighters: t.fighters,
        structures: t.structures,
        wrecks: t.wrecks,
        npcs: t.npcs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        Dictionary::from_json(
            include_str!("../../../data/sde/vigil_dscan_dictionary.json"),
            include_str!("../../../data/sde/vigil_npc_names.json"),
        )
        .unwrap()
    }

    /// A d-scan copy as EVE writes it: type ID, item name, type name, distance. Item names are
    /// invented.
    fn scan(lines: &[(u32, &str, u32)]) -> Vec<DscanRow> {
        let text: String = lines
            .iter()
            .flat_map(|&(id, ty, n)| (0..n).map(move |i| format!("{id}\tTest Item {i}\t{ty}\t{} km\r\n", 1000 + i)))
            .collect();
        match crate::parse(&text) {
            Some(crate::Copy::Dscan { rows }) => rows,
            other => panic!("not a d-scan: {other:?}"),
        }
    }

    fn role_count(r: &Report, role: Role) -> u32 {
        r.roles.iter().find(|(x, _)| *x == role).unwrap().1
    }

    #[test]
    fn gate_camp_in_known_space_tackle_gang_in_a_wormhole() {
        let d = dict();
        let rows = scan(&[(22456, "Sabre", 1), (11995, "Onyx", 1), (17738, "Machariel", 3), (22778, "Warp Disrupt Probe", 1)]);
        let k = analyse(&rows, &d, false);
        assert_eq!((k.ships, k.others), (5, 1));
        assert_eq!(k.fleet.as_deref(), Some("Gate camp"));
        assert_eq!(k.threat, Level::High);
        assert_eq!(k.signals.iter().map(|s| s.chip).collect::<Vec<_>>(), ["HIC", "DICTOR", "COMBAT"]);
        // Combat ships: every combat hull not in another group (the HIC and the dictor are not).
        let combat = k.signals.iter().find(|s| s.chip == "COMBAT").unwrap();
        assert_eq!((combat.label, combat.level), ("Combat ships", Level::Medium));
        assert_eq!(combat.hulls, [("Machariel".to_string(), 3)]);
        assert_eq!(k.conditions[0].what, "Warp Disruption Probe");
        assert!(k.lines.iter().any(|l| l.contains("getting out will be hard")));
        assert_eq!(analyse(&rows, &d, true).fleet.as_deref(), Some("Tackle gang"));
    }

    #[test]
    fn doctrine_fleet_with_logistics_and_ewar() {
        let d = dict();
        // 10 Muninn, 4 Scimitar, 1 Rapier: logi 4 of 14 combat+logi = 29%.
        let rows = scan(&[(12015, "Muninn", 10), (11978, "Scimitar", 4), (11963, "Rapier", 1)]);
        let r = analyse(&rows, &d, true);
        assert_eq!(r.fleet.as_deref(), Some("Doctrine fleet with EWAR"));
        assert_eq!((role_count(&r, Role::Combat), role_count(&r, Role::Logi), role_count(&r, Role::Recon)), (10, 4, 1));
        assert!(r.lines.iter().any(|l| l == "Logi 29% of the fleet: can hold a fight."), "{:?}", r.lines);
        assert_eq!(r.threat, Level::Medium);
        let logi = r.signals.iter().find(|s| s.chip == "LOGI").unwrap();
        assert_eq!(logi.hulls, [("Scimitar".to_string(), 4)]);
        assert_eq!(r.signals.iter().find(|s| s.chip == "COMBAT").unwrap().hulls, [("Muninn".to_string(), 10)]);
        // In order: recon before combat ships before logi.
        assert_eq!(r.signals.iter().map(|s| s.chip).collect::<Vec<_>>(), ["RECON", "COMBAT", "LOGI"]);
        assert_eq!(r.signals.iter().find(|s| s.chip == "RECON").unwrap().label, "Force Recon");
    }

    #[test]
    fn black_ops_and_hunters() {
        let d = dict();
        let r = analyse(&scan(&[(22430, "Sin", 1), (29984, "Tengu", 2)]), &d, true);
        assert_eq!((r.fleet.as_deref(), r.threat), (Some("Black ops drop"), Level::High));
        assert_eq!(r.signals[0].chip, "BLOPS");

        let r = analyse(&scan(&[(29984, "Tengu", 1), (STRATIOS, "Stratios", 1), (11182, "Cheetah", 1)]), &d, true);
        assert_eq!(r.fleet.as_deref(), Some("Wormhole hunter gang"));
        assert_eq!(r.signals.iter().find(|s| s.chip == "COVERT").unwrap().hulls.len(), 2);

        let r = analyse(&scan(&[(STRATIOS, "Stratios", 1)]), &d, true);
        assert_eq!(r.fleet.as_deref(), Some("Cloaked hunter"));
        assert!(r.signals.iter().all(|s| s.chip != "COMBAT"), "a covert hunter is listed once, as COVERT");
        assert_eq!(r.lines[0], "One ship. Could be bait.");
    }

    #[test]
    fn capitals_structures_and_an_empty_scan() {
        let d = dict();
        let r = analyse(&scan(&[(23757, "Archon", 1), (23055, "Templar I", 6)]), &d, false);
        assert_eq!((r.fleet.as_deref(), r.fighters), (Some("Capital escalation"), 6));

        let r = analyse(&scan(&[(35832, "Astrahus", 1), (35825, "Raitaru", 1), (2233, "Customs Office", 4)]), &d, true);
        assert_eq!((r.ships, r.structures, r.threat, r.fleet.as_deref()), (0, 2, Level::None, None));
        assert_eq!(r.lines, ["No ships, structures only."]);

        let r = analyse(&scan(&[(28356, "Cosmic Anomaly", 3)]), &d, true);
        assert_eq!((r.ships, r.others, r.lines[0].as_str()), (0, 3, "No ships on scan."));
    }

    #[test]
    fn field_conditions() {
        let d = dict();
        let r = analyse(
            &scan(&[(30028, "Combat Scanner Probe I", 4), (30013, "Core Scanner Probe I", 2), (33475, "Mobile Tractor Unit", 1), (26468, "Rifter Wreck", 7), (21094, "Cynosural Field I", 1), (22544, "Hulk", 1)]),
            &d,
            false,
        );
        let what: Vec<_> = r.conditions.iter().map(|c| c.what.as_str()).collect();
        assert_eq!(what, ["Combat Scanner Probe ×4", "Cynosural field", "Mobile Tractor Unit + 7 wrecks", "Core Scanner Probe ×2"]);
        assert_eq!((r.wrecks, r.threat), (7, Level::High));
        assert_eq!(role_count(&r, Role::Other), 1, "a Hulk is not a combat ship");
    }
}
