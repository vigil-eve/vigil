//! Known wormhole groups (docs/design/WH_GROUPS.md): which Local pilots get the WH mark.
//!
//! The built-in list is `data/wormholes/wh_groups.json`, shipped with Vigil. It holds IDs only
//! (CLAUDE.md rule 5: the names stay outside the repository; tools/build_wh_groups.py makes it).
//! A pilot is marked if their alliance or their corporation is listed with
//! `use_in_vigil: true` (so every corporation of a listed alliance matches). Friendly tags,
//! blue pilots (contacts, own corporation or alliance) and the pilot's own characters are
//! never marked. The list comes with Vigil's updates; there are no user entries.

use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::local::{LocalView, Pilot};

#[derive(Debug, Default)]
pub struct WhGroups {
    alliances: HashSet<u64>,
    corps: HashSet<u64>,
}

#[derive(Deserialize)]
struct File {
    alliances: Vec<Entry>,
    corporations: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    alliance_id: Option<u64>,
    corporation_id: Option<u64>,
    #[serde(default)]
    use_in_vigil: bool,
}

impl WhGroups {
    /// Reads the list; a missing or broken file is an error (the caller carries on without it).
    pub fn load(path: &Path) -> Result<WhGroups, String> {
        let text = std::fs::read_to_string(path).map_err(|_| format!("{} not found", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{} is not valid: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<WhGroups, String> {
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(WhGroups {
            alliances: file.alliances.iter().filter(|e| e.use_in_vigil).filter_map(|e| e.alliance_id).collect(),
            corps: file.corporations.iter().filter(|e| e.use_in_vigil).filter_map(|e| e.corporation_id).collect(),
        })
    }

    /// The corporation, or the alliance it is in, is on the list.
    pub fn listed(&self, corp: Option<u64>, alliance: Option<u64>) -> bool {
        corp.is_some_and(|c| self.corps.contains(&c)) || alliance.is_some_and(|a| self.alliances.contains(&a))
    }

    /// How many groups are in use (alliances and corporations).
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.alliances.len() + self.corps.len()
    }
}

/// Where the list is: next to the installed app, else (debug build) in the repository.
pub fn path(resources: Option<PathBuf>) -> PathBuf {
    let bundled = resources.map(|r| r.join("wormholes").join("wh_groups.json"));
    match bundled.filter(|p| p.is_file()) {
        Some(p) => p,
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/wormholes/wh_groups.json"),
    }
}

/// What marking looks at: the list (if it could be read), friendly tags (names or tickers)
/// and who is on the pilot's side.
pub struct Marking<'a> {
    pub list: Option<&'a WhGroups>,
    pub friendly_tags: &'a [String],
    pub side: &'a threat::Side,
}

fn named(p: &Pilot, words: &HashSet<String>) -> bool {
    [&p.corp, &p.alliance].into_iter().flatten().flat_map(|o| [&o.name, &o.ticker]).flatten().any(|n| words.contains(&n.to_lowercase()))
}

fn words(list: &[String]) -> HashSet<String> {
    list.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect()
}

/// Sets each pilot's `wh` mark.
pub fn mark(view: &mut LocalView, m: &Marking) {
    let friendly = words(m.friendly_tags);
    for p in &mut view.pilots {
        let corp = p.corp.as_ref().map(|o| o.id);
        let alliance = p.alliance.as_ref().map(|o| o.id);
        let ours = p.own || named(p, &friendly) || m.side.has(p.id, corp, alliance);
        p.wh = !ours && m.list.is_some_and(|g| g.listed(corp, alliance));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{Org, StatsState};

    /// Invented IDs: alliance 9001 in use, alliance 9002 k-space based (not in use), and
    /// corporation 7001 (no alliance) in use.
    const FILE: &str = r#"{
        "meta": { "schema_version": 1 },
        "alliances": [
            { "alliance_id": 9001, "kspace_based": false, "use_in_vigil": true },
            { "alliance_id": 9002, "kspace_based": true, "use_in_vigil": false }
        ],
        "corporations": [
            { "corporation_id": 7001, "alliance_id": null, "use_in_vigil": true },
            { "corporation_id": 7002, "alliance_id": 9002, "kspace_based": true, "use_in_vigil": false }
        ]
    }"#;

    fn org(id: u64, name: &str, ticker: &str) -> Option<Org> {
        Some(Org { id, name: Some(name.into()), ticker: Some(ticker.into()), npc: false })
    }

    fn pilot(id: u64, corp: Option<Org>, alliance: Option<Org>) -> Pilot {
        Pilot { name: format!("Test Pilot {id}"), id: Some(id), own: false, corp, alliance, stats: None, state: StatsState::Done, skip: None, wh: false }
    }

    fn view(pilots: Vec<Pilot>) -> LocalView {
        LocalView { character: "Test Pilot Alpha".into(), at: 0, pilots, busy: false, esi_failed: false, zkill_failed: false, offline: false, stats_for: 0 }
    }

    fn marks(v: &LocalView) -> Vec<bool> {
        v.pilots.iter().map(|p| p.wh).collect()
    }

    #[test]
    fn a_corporation_matches_through_its_alliance_only() {
        let groups = WhGroups::parse(FILE).unwrap();
        // Corporation 5555 is not listed; its alliance 9001 is.
        let mut v = view(vec![
            pilot(1, org(5555, "Test Corp Unlisted", "TCU"), org(9001, "Test Alliance Hole", "TAH")),
            pilot(2, org(7001, "Test Corp Listed", "TCL"), None),
            pilot(3, org(5556, "Test Corp Plain", "TCP"), None),
        ]);
        mark(&mut v, &Marking { list: Some(&groups), friendly_tags: &[], side: &threat::Side::default() });
        assert_eq!(marks(&v), [true, true, false]);
    }

    #[test]
    fn a_kspace_group_not_used_in_vigil_is_not_marked() {
        let groups = WhGroups::parse(FILE).unwrap();
        assert_eq!(groups.len(), 2, "only the entries with use_in_vigil");
        let mut v = view(vec![
            pilot(1, org(7002, "Test Corp Roamers", "TCR"), org(9002, "Test Alliance Kspace", "TAK")),
            pilot(2, org(5557, "Test Corp Other", "TCO"), org(9002, "Test Alliance Kspace", "TAK")),
        ]);
        mark(&mut v, &Marking { list: Some(&groups), friendly_tags: &[], side: &threat::Side::default() });
        assert_eq!(marks(&v), [false, false]);
    }

    #[test]
    fn friendly_blue_and_own_pilots_are_never_marked() {
        let groups = WhGroups::parse(FILE).unwrap();
        let hole = || org(9001, "Test Alliance Hole", "TAH");
        let mut v = view(vec![
            pilot(1, org(5555, "Test Corp Friends", "TCF"), hole()),
            pilot(2, org(5558, "Test Corp Contacts", "TCC"), hole()),
            Pilot { own: true, ..pilot(3, org(5559, "Test Corp Mine", "TCM"), hole()) },
            pilot(4, org(5560, "Test Corp Strangers", "TCS"), hole()),
        ]);
        let side = threat::Side { corps: [5558].into(), ..Default::default() };
        // A friendly tag by ticker, any case.
        let tags = ["tcf".to_string()];
        mark(&mut v, &Marking { list: Some(&groups), friendly_tags: &tags, side: &side });
        assert_eq!(marks(&v), [false, false, false, true]);
    }

    #[test]
    fn a_missing_or_broken_file_is_an_error_not_a_crash() {
        let missing = WhGroups::load(Path::new("Z:\\no\\such\\wh_groups.json"));
        assert!(missing.unwrap_err().contains("not found"));
        assert!(WhGroups::parse("{ not json").is_err());
        assert!(WhGroups::parse(r#"{"alliances": []}"#).is_err(), "corporations missing");
        // Without the list nobody is marked.
        let mut v = view(vec![pilot(1, org(7001, "Test Corp Listed", "TCL"), org(9001, "Test Alliance Hole", "TAH"))]);
        mark(&mut v, &Marking { list: None, friendly_tags: &[], side: &threat::Side::default() });
        assert_eq!(marks(&v), [false]);
    }

    #[test]
    fn the_shipped_list_loads_and_holds_no_names() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/wormholes/wh_groups.json");
        let groups = WhGroups::load(&path).unwrap();
        assert!(groups.len() > 0);
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains("\"name\"") && !text.contains("\"alliance_name\""), "CLAUDE.md rule 5: IDs only");
    }
}
