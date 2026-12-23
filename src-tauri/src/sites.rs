//! Site details for the PROBES tab. Two files, both shipped with Vigil and read once at start-up:
//!
//! 1. Rykki's Guide (`data/rykki/rykki_sites.json`): the first source for the wormhole sites it
//!    covers. By Rykki Atruin, modified by Karr, updated by Nolak, maintained by Grubu. Used
//!    under the guide's terms, with attribution.
//! 2. The site guide (`data/sites/eveuni_sites.json`): known space, and the wormhole sites Rykki's
//!    Guide doesn't have. From the EVE University wiki by its contributors, via expo-catalog
//!    (grimmy0), CC BY-SA 4.0 (data/sites/LICENSE-DATA).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effects {
    #[serde(default)]
    pub scram: f64,
    #[serde(default)]
    pub web: f64,
    #[serde(default)]
    pub neut: f64,
    #[serde(default)]
    pub rrep: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    pub qty: u32,
    pub sleeper: String,
    /// "Trigger" and the like.
    pub flag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wave {
    pub wave: String,
    pub note: Option<String>,
    pub effects: Effects,
    pub dps: f64,
    pub alpha: f64,
    pub ehp: f64,
    pub sleepers: Vec<Spawn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct CombatSite {
    pub name: String,
    pub signature_type: String,
    pub wormhole_class: u32,
    pub blue_loot: f64,
    #[serde(default)]
    pub total_ehp: f64,
    #[serde(default)]
    pub peak_dps: f64,
    pub waves: Vec<Wave>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub name: String,
    pub units: f64,
    pub m3: f64,
    pub isk: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct ResourceSite {
    pub name: String,
    pub signature_type: String,
    #[serde(default)]
    pub blue_loot: f64,
    pub defenders: Option<Wave>,
    /// Gas (gas sites) or ore (ore sites).
    #[serde(default, alias = "gas", alias = "ore")]
    pub contents: Vec<Resource>,
    #[serde(default)]
    pub estimated_value: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteMeta {
    format: u32,
    #[serde(default)]
    source_updated_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteFile {
    meta: SiteMeta,
    /// "c1".."c6" → sites.
    combat_sites: HashMap<String, Vec<CombatSite>>,
    #[serde(default)]
    gas_sites: Vec<ResourceSite>,
    #[serde(default)]
    ore_sites: Vec<ResourceSite>,
}

/// One site's card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[allow(clippy::large_enum_variant)]
pub enum Card {
    Combat(CombatSite),
    Gas(ResourceSite),
    Ore(ResourceSite),
    Guide(GuideSite),
}

/// NPCs of one kind in a wave of a site guide site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSpawn {
    /// `None` when the wiki gives no count.
    pub min: Option<u32>,
    pub max: Option<u32>,
    pub ship_class: String,
    pub name: String,
    /// "elite", "commander" or "overseer".
    pub tier: Option<String>,
    #[serde(default)]
    pub ewar: Vec<String>,
    pub trigger: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideWave {
    pub wave: String,
    pub spawns: Vec<GuideSpawn>,
}

/// One site of the site guide (the file's `meta.fields` says what each field is).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSite {
    pub name: String,
    pub group: String,
    /// Scanned down with probes; else an anomaly.
    pub signature: bool,
    pub space: String,
    #[serde(default)]
    pub space_tags: Vec<String>,
    #[serde(default)]
    pub wormhole_only: bool,
    pub faction: Option<String>,
    pub rating: Option<String>,
    pub danger: u8,
    pub danger_label: String,
    pub min_ship: Option<String>,
    pub ship_limit: Option<String>,
    #[serde(default)]
    pub ewar: Vec<String>,
    /// All its NPCs in a few words.
    pub enemies: Option<String>,
    #[serde(default)]
    pub waves: Vec<GuideWave>,
    pub escalation: Option<String>,
    pub loot: Option<String>,
    pub description: Option<String>,
    /// "active", "unverified" or "event".
    pub status: String,
    /// The wiki page it comes from (a few come from elsewhere).
    pub source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuideMeta {
    format: u32,
    #[serde(default)]
    source_commit: String,
    #[serde(default)]
    source_built_at: Option<String>,
}

#[derive(Deserialize)]
struct GuideFile {
    meta: GuideMeta,
    sites: Vec<GuideSite>,
}

/// The site guide, by lowercase name.
pub struct Guide {
    sites: HashMap<String, GuideSite>,
    /// "expo-catalog b7abf601 (2026-11-30)", for Settings › About.
    pub version: String,
}

const GUIDE_FORMAT: u32 = 1;
const WIKI: &str = "https://wiki.eveuniversity.org/";

impl Guide {
    /// Reads the guide; a missing or broken file is an error (the caller carries on without it).
    pub fn load(path: &Path) -> Result<Guide, String> {
        let text = std::fs::read_to_string(path).map_err(|_| format!("{} not found", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{} is not valid: {e}", path.display()))
    }

    pub fn parse(json: &str) -> Result<Guide, String> {
        let f: GuideFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if f.meta.format != GUIDE_FORMAT {
            return Err(format!("format {} (this version reads {GUIDE_FORMAT})", f.meta.format));
        }
        let commit: String = f.meta.source_commit.chars().take(8).collect();
        let built: String = f.meta.source_built_at.unwrap_or_default().chars().take(10).collect();
        Ok(Guide {
            sites: f.sites.into_iter().map(|s| (s.name.trim().to_lowercase(), tidy(s))).collect(),
            version: format!("expo-catalog {commit} ({built})"),
        })
    }

    pub fn site(&self, name: &str) -> Option<&GuideSite> {
        self.sites.get(&name.trim().to_lowercase())
    }

    /// The site's wiki page; `None` when its source is some other page.
    pub fn wiki_page(&self, name: &str) -> Option<&str> {
        let url = self.site(name)?.source.as_str();
        (url.starts_with(WIKI) && !url.contains(|c: char| c.is_whitespace() || c.is_control())).then_some(url)
    }
}

/// Where a data file is: in the repository's `data` folder in a debug build, else in the app's
/// resources (the same path in both: "rykki/rykki_sites.json").
fn data_path(resources: Option<PathBuf>, file: &str) -> PathBuf {
    if cfg!(debug_assertions) {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join("../data").join(file);
    }
    resources.unwrap_or_default().join(file)
}

pub fn guide_path(resources: Option<PathBuf>) -> PathBuf {
    data_path(resources, "sites/eveuni_sites.json")
}

pub fn rykki_path(resources: Option<PathBuf>) -> PathBuf {
    data_path(resources, "rykki/rykki_sites.json")
}

/// Takes out what a card must not show: ISK, "no" as an EWAR, and a wiki template left in a name.
fn tidy(mut s: GuideSite) -> GuideSite {
    let clean = |t: &mut Option<String>| *t = t.take().and_then(|t| without_isk(&t));
    clean(&mut s.description);
    clean(&mut s.loot);
    s.ewar.retain(|e| e != "no");
    for p in s.waves.iter_mut().flat_map(|w| &mut w.spawns) {
        clean(&mut p.note);
        p.ewar.retain(|e| e != "no");
        if let Some(name) = p.name.strip_suffix("{{trigger}}").map(|n| n.trim().to_string()) {
            p.name = name;
            p.trigger.get_or_insert_with(|| "yes".into());
        }
    }
    s
}

/// The text talks about ISK: the word itself, or a payout or bounty with a figure.
fn about_isk(text: &str) -> bool {
    let t = text.to_lowercase();
    let word = t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "isk");
    word || ((t.contains("payout") || t.contains("bount")) && t.contains(|c: char| c.is_ascii_digit()))
}

/// The text without what it says about ISK: brackets first, then whole clauses and sentences.
/// `None` when nothing is left.
fn without_isk(text: &str) -> Option<String> {
    if !about_isk(text) {
        return Some(text.to_string());
    }
    let mut t = text.to_string();
    let mut from = 0;
    while let Some(open) = t[from..].find('(').map(|i| i + from) {
        let Some(close) = t[open..].find(')').map(|i| i + open) else { break };
        if about_isk(&t[open..=close]) {
            let start = t[..open].trim_end().len();
            t.replace_range(start..=close, "");
            from = start;
        } else {
            from = close + 1;
        }
    }
    for separator in [" | ", ". ", "; "] {
        let kept: Vec<&str> = t.split(separator).filter(|part| !about_isk(part) || (separator != "; " && has_inner(part, separator))).collect();
        t = kept.join(separator);
    }
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    Some(if t.ends_with(['.', '!', '?', ')']) { t.to_string() } else { format!("{t}.") })
}

/// The part still splits further, so a smaller piece of it can go instead.
fn has_inner(part: &str, separator: &str) -> bool {
    (separator == " | " && part.contains(". ")) || part.contains("; ")
}

pub struct Sites {
    combat: HashMap<(u32, String), CombatSite>,
    gas: HashMap<String, ResourceSite>,
    ore: HashMap<String, ResourceSite>,
    /// The date of the guide's ISK figures ("2026-12-08").
    prices_as_of: String,
}

const RYKKI_FORMAT: u32 = 1;

impl Sites {
    /// Reads the file; a missing or broken one is an error (the caller carries on without it).
    pub fn load(path: &Path) -> Result<Sites, String> {
        let text = std::fs::read_to_string(path).map_err(|_| format!("{} not found", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{} is not valid: {e}", path.display()))
    }

    pub fn parse(json: &str) -> Result<Sites, String> {
        let f: SiteFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if f.meta.format != RYKKI_FORMAT {
            return Err(format!("format {} (this version reads {RYKKI_FORMAT})", f.meta.format));
        }
        let combat = f
            .combat_sites
            .into_values()
            .flatten()
            .map(|s| ((s.wormhole_class, s.name.to_lowercase()), s))
            .collect();
        let by_name = |v: Vec<ResourceSite>| v.into_iter().map(|s| (s.name.to_lowercase(), s)).collect();
        Ok(Sites { combat, gas: by_name(f.gas_sites), ore: by_name(f.ore_sites), prices_as_of: f.meta.source_updated_at.chars().take(10).collect() })
    }

    /// The card for a site name, in a system of class `class` ("c3"; combat, relic and data
    /// sites differ by class, gas and ore sites do not).
    pub fn card(&self, name: &str, class: Option<&str>) -> Option<Card> {
        let key = name.trim().to_lowercase();
        let n = class.and_then(|c| c.strip_prefix('c')).and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=6).contains(n));
        if let Some(s) = n.and_then(|n| self.combat.get(&(n, key.clone()))) {
            return Some(Card::Combat(s.clone()));
        }
        self.gas.get(&key).map(|s| Card::Gas(s.clone())).or_else(|| self.ore.get(&key).map(|s| Card::Ore(s.clone())))
    }
}

/// Every site name the two guides know, to find them in a Locations copy's labels (clip.rs).
/// Matching is by whole words, in any letter case, with punctuation at the edges of words left out
/// ("Dread Assault: Occupied Industry" matches "dread assault occupied industry").
#[derive(Debug, Default)]
pub struct Names {
    /// The words, joined by one space → the name as the guides write it, and its group.
    by_words: HashMap<String, (String, Option<String>)>,
    most_words: usize,
}

/// Lower case words without the punctuation at their edges ("Reservoir," → "reservoir").
fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

impl Names {
    /// From Rykki's Guide and the site guide; the site guide's spelling and group win.
    pub fn new(rykki: Option<&Sites>, guide: Option<&Guide>) -> Names {
        let mut n = Names::default();
        let mut add = |name: &str, group: Option<&str>| {
            let w = words(name);
            if w.is_empty() {
                return;
            }
            n.most_words = n.most_words.max(w.len());
            n.by_words.insert(w.join(" "), (name.trim().to_owned(), group.map(str::to_owned)));
        };
        if let Some(r) = rykki {
            // Rykki's "combat" sites hold the Sleeper relic and data sites too.
            for s in r.combat.values() {
                let group = match s.signature_type.as_str() {
                    "Relic Signature" => "Relic Site",
                    "Data Signature" => "Data Site",
                    _ => "Combat Site",
                };
                add(&s.name, Some(group));
            }
            for s in r.gas.values() {
                add(&s.name, Some("Gas Site"));
            }
            for s in r.ore.values() {
                add(&s.name, Some("Ore Site"));
            }
        }
        if let Some(g) = guide {
            for s in g.sites.values() {
                add(&s.name, Some(&s.group));
            }
        }
        n
    }

    /// The longest known site name in `text`, as whole words.
    pub fn find(&self, text: &str) -> Option<copies::SiteMatch> {
        let w = words(text);
        let mut best: Option<(usize, &(String, Option<String>))> = None;
        for start in 0..w.len() {
            for len in (1..=self.most_words.min(w.len() - start)).rev() {
                if best.is_some_and(|(n, _)| n >= len) {
                    break;
                }
                if let Some(found) = self.by_words.get(&w[start..start + len].join(" ")) {
                    best = Some((len, found));
                    break;
                }
            }
        }
        best.map(|(words, (name, group))| copies::SiteMatch { name: name.clone(), group: group.clone(), words })
    }
}

/// What the window learns: whether the files could be used, and the cards found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cards {
    /// Rykki's Guide: "ok" or "missing".
    pub file: &'static str,
    /// The site guide: "ok" or "missing".
    pub guide: &'static str,
    /// The date of Rykki's ISK figures.
    pub prices_as_of: Option<String>,
    pub cards: HashMap<String, Card>,
}

/// The cards for `names`. In J-space (`jspace`; not Thera) Rykki's Guide comes first, then the
/// site guide for the sites Rykki doesn't have. Everywhere else: the site guide.
pub fn cards(rykki: Option<&Sites>, guide: Option<&Guide>, names: &[String], jspace: bool, class: Option<&str>) -> Cards {
    let state = |there: bool| if there { "ok" } else { "missing" };
    let card = |n: &str| {
        let first = rykki.filter(|_| jspace).and_then(|r| r.card(n, class));
        first.or_else(|| guide?.site(n).cloned().map(Card::Guide))
    };
    Cards {
        file: state(rykki.is_some()),
        guide: state(guide.is_some()),
        prices_as_of: rykki.map(|r| r.prices_as_of.clone()),
        cards: names.iter().filter_map(|n| Some((n.clone(), card(n)?))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file's format with invented sites and numbers.
    const SAMPLE: &str = r#"{
      "meta": {"format": 1, "sourceUpdatedAt": "2026-01-02T03:04:00Z (test)"},
      "sleepers": {},
      "combatSites": {
        "c3": [{"name": "Test Frontier Site", "signatureType": "Anomaly", "wormholeClass": 3, "blueLoot": 40000000,
                "iskPerEhp": 100, "totalEhp": 400000, "peakDps": 500,
                "waves": [{"wave": "Wave 1", "note": null, "effects": {"scram": 0, "web": 2, "neut": -10, "rrep": 0},
                           "dps": 300, "alpha": 2000, "ehp": 70000,
                           "sleepers": [{"qty": 4, "sleeper": "Test Sleeper", "flag": null},
                                        {"qty": 1, "sleeper": "Test Trigger Sleeper", "flag": "Trigger"}]}]}],
        "c4": [{"name": "Test Frontier Site", "signatureType": "Anomaly", "wormholeClass": 4, "blueLoot": 90000000,
                "iskPerEhp": 100, "totalEhp": 900000, "peakDps": 900, "waves": []}]
      },
      "gasSites": [{"name": "Test Reservoir", "signatureType": "Gas Signature", "blueLoot": 2000000, "iskPerEhp": 1,
                    "defenders": null, "gas": [{"name": "Test Gas", "units": 100, "m3": 100, "iskPerM3": 10, "isk": 1000}],
                    "estimatedValue": 1000}],
      "oreSites": [{"name": "Test Deposit", "signatureType": "Ore Signature", "blueLoot": 0, "iskPerEhp": 0,
                    "defenders": null, "ore": [{"name": "Test Ore", "units": 5, "m3": 80, "iskPerM3": 2, "isk": 160}],
                    "estimatedValue": 160}]
    }"#;

    #[test]
    fn sites_match_by_name_and_class() {
        let s = Sites::parse(SAMPLE).unwrap();
        let Some(Card::Combat(c3)) = s.card("test frontier site", Some("c3")) else { panic!("combat site") };
        assert_eq!((c3.blue_loot, c3.waves[0].sleepers[1].flag.as_deref()), (40_000_000.0, Some("Trigger")));
        let Some(Card::Combat(c4)) = s.card("Test Frontier Site", Some("c4")) else { panic!("by class") };
        assert_eq!(c4.blue_loot, 90_000_000.0);
        assert!(s.card("Test Frontier Site", Some("c13")).is_none(), "no combat data outside C1-C6");
        let Some(Card::Gas(g)) = s.card("Test Reservoir", Some("c5")) else { panic!("gas, any class") };
        assert_eq!(g.contents[0].name, "Test Gas");
        let Some(Card::Ore(o)) = s.card("Test Deposit", None) else { panic!("ore") };
        assert_eq!(o.estimated_value, 160.0);
        assert!(s.card("Not A Site", Some("c3")).is_none());
    }

    /// The window (src/types.ts, SiteCard) reads these names.
    #[test]
    fn cards_reach_the_window_with_the_names_it_reads() {
        let s = Sites::parse(SAMPLE).unwrap();
        let c = serde_json::to_value(s.card("Test Frontier Site", Some("c3"))).unwrap();
        for k in ["kind", "wormhole_class", "waves", "peak_dps", "total_ehp", "blue_loot"] {
            assert!(!c[k].is_null(), "{k} missing: {c}");
        }
        let g = serde_json::to_value(s.card("Test Reservoir", None)).unwrap();
        for k in ["contents", "estimated_value", "blue_loot"] {
            assert!(!g[k].is_null(), "{k} missing: {g}");
        }
    }

    /// The real file, and the figures its README gives.
    #[test]
    fn the_shipped_rykki_data_loads() {
        let path = rykki_path(None);
        let s = Sites::load(&path).unwrap();
        assert_eq!((s.combat.len(), s.gas.len(), s.ore.len()), (48, 9, 12));
        for class in 1..=6 {
            assert_eq!(s.combat.keys().filter(|(c, _)| *c == class).count(), 8, "C{class}");
        }
        let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        // "Prices as of" is the sheet's own date, which moves with each data refresh.
        let updated = raw["meta"]["sourceUpdatedAt"].as_str().unwrap();
        assert_eq!(s.prices_as_of, updated[..10]);
        assert!(s.prices_as_of.len() == 10 && s.prices_as_of.as_bytes()[4] == b'-', "{}", s.prices_as_of);
        assert_eq!((raw["meta"]["format"].as_u64(), raw["sleepers"].as_object().unwrap().len()), (Some(1), 33));
        // The site guide holds none of its sites.
        let guide = shipped();
        for name in s.combat.keys().map(|(_, n)| n).chain(s.gas.keys()).chain(s.ore.keys()) {
            assert!(guide.site(name).is_none(), "{name} is in both files");
        }
        // Both real files together, in J-space and outside it.
        let names = ["Perimeter Hangar", "Superior Blood Raider Covert Research Facility"].map(String::from);
        let c = cards(Some(&s), Some(&guide), &names, true, Some("c2"));
        assert!(matches!((&c.cards[&names[0]], &c.cards[&names[1]]), (Card::Combat(_), Card::Guide(_))));
        let c = cards(Some(&s), Some(&guide), &names, false, None);
        assert!(!c.cards.contains_key(&names[0]) && c.cards.contains_key(&names[1]));
    }

    fn shipped() -> Guide {
        Guide::load(&guide_path(None)).unwrap()
    }

    #[test]
    fn the_shipped_guide_loads() {
        let g = shipped();
        assert_eq!(g.sites.len(), 884);
        assert_eq!(g.version, "expo-catalog b7abf601 (2026-11-30)");
        // By name, any case, spaces around it ignored.
        let s = g.site("  guristas BURROW ").unwrap();
        assert_eq!((s.name.as_str(), s.signature, s.danger_label.as_str()), ("Guristas Burrow", false, "Low"));
        assert!(g.site("Not A Site").is_none());
        // Rykki's own sites are not in it.
        for name in ["Perimeter Hangar", "Core Bastion", "Vital Core Reservoir"] {
            assert!(g.site(name).is_none(), "{name}");
        }
    }

    #[test]
    fn guide_cards_never_mention_isk() {
        for s in shipped().sites.values() {
            let text = serde_json::to_string(s).unwrap();
            assert!(!text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "isk"), "{text}");
            for t in [&s.description, &s.loot].into_iter().flatten() {
                assert!(!about_isk(t), "{t}");
            }
            assert!(!text.contains("{{") && !text.contains("\"no\""), "{text}");
        }
        let t = |s: &str| without_isk(s);
        assert_eq!(t("A test site. It pays an estimated 26 million ISK in bounties.").as_deref(), Some("A test site."));
        assert_eq!(t("Three rooms; two dreadnoughts, ~295M ISK bounties.").as_deref(), Some("Three rooms."));
        assert_eq!(t("Drops vials (1M ISK each), boosters | Bounties: frigates 50k").as_deref(), Some("Drops vials, boosters."));
        assert_eq!(t("Test Drone 12m ISK"), None);
        assert_eq!(t("Risky. Do it (with 2 friends)").as_deref(), Some("Risky. Do it (with 2 friends)"), "left alone");
    }

    #[test]
    fn rykki_first_in_jspace_then_the_guide() {
        let rykki = Sites::parse(SAMPLE).unwrap();
        let site = |name: &str| format!(
            r#"{{"name":"{name}","group":"Combat Site","signature":true,"space":"Low","danger":1,"dangerLabel":"Safe","status":"active","source":"https://wiki.eveuniversity.org/Test"}}"#
        );
        let guide = format!(r#"{{"meta":{{"format":1}},"sites":[{},{}]}}"#, site("Test Frontier Site"), site("Test Guide Site"));
        let guide = Guide::parse(&guide).unwrap();
        let names: Vec<String> = ["Test Frontier Site", "Test Guide Site", "Not A Site"].map(String::from).to_vec();
        let kinds = |c: &Cards| {
            names.iter().map(|n| match c.cards.get(n) { Some(Card::Combat(_)) => "rykki", Some(Card::Guide(_)) => "guide", Some(_) => "other", None => "-" }).collect::<Vec<_>>()
        };
        let c = cards(Some(&rykki), Some(&guide), &names, true, Some("c3"));
        assert_eq!((c.file, c.guide, kinds(&c)), ("ok", "ok", vec!["rykki", "guide", "-"]));
        assert_eq!(c.prices_as_of.as_deref(), Some("2026-01-02"));
        // Known space, Pochven, Thera: the guide only.
        let c = cards(Some(&rykki), Some(&guide), &names, false, None);
        assert_eq!((c.file, kinds(&c)), ("ok", vec!["guide", "guide", "-"]));
        // No Rykki data: guide cards only, in J-space too.
        let c = cards(None, Some(&guide), &names, true, Some("c3"));
        assert_eq!((c.file, c.prices_as_of.clone(), kinds(&c)), ("missing", None, vec!["guide", "guide", "-"]));
        // No guide: Rykki alone.
        let c = cards(Some(&rykki), None, &names, true, Some("c3"));
        assert_eq!((c.guide, kinds(&c)), ("missing", vec!["rykki", "-", "-"]));
        assert_eq!(serde_json::to_value(Card::Guide(guide.site("Test Guide Site").unwrap().clone())).unwrap()["kind"], "guide");
    }

    #[test]
    fn a_missing_or_broken_file_is_an_error_not_a_crash() {
        assert!(Sites::load(Path::new("Z:\\no\\such\\rykki_sites.json")).err().unwrap().contains("not found"));
        assert!(Sites::parse("{ not json").is_err());
        assert!(Sites::parse(r#"{"meta":{"format":2},"combatSites":{}}"#).err().unwrap().contains("format 2"));
        assert!(Guide::load(Path::new("Z:\\no\\such\\eveuni_sites.json")).err().unwrap().contains("not found"));
        assert!(Guide::parse("{ not json").is_err());
        assert!(Guide::parse(r#"{"meta":{"format":2},"sites":[]}"#).err().unwrap().contains("format 2"));
    }

    #[test]
    fn only_wiki_pages_open() {
        let g = shipped();
        assert_eq!(g.wiki_page("Guristas Burrow"), Some("https://wiki.eveuniversity.org/Guristas_Burrow"));
        assert_eq!(g.wiki_page("SARO Lockup"), None, "its source is not the wiki");
        assert_eq!(g.wiki_page("Not A Site"), None);
    }

    #[test]
    fn the_data_files_ship_with_the_app() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let r = &conf["bundle"]["resources"];
        assert_eq!(r["../data/sites/eveuni_sites.json"], "sites/eveuni_sites.json");
        assert_eq!(r["../data/sites/LICENSE-DATA"], "sites/LICENSE-DATA");
        assert_eq!(r["../data/rykki/rykki_sites.json"], "rykki/rykki_sites.json");
    }
}
