//! SHARE and COPY SUMMARY in the context window (docs/design/SHARE.md). Vigil only builds the
//! link and puts it on the clipboard: no network call.
//!
//! A link must never show the pilot's own characters or who is blue. Own characters are taken
//! out here; blues are not marked anywhere: DANGER comes from the kill stats alone and WH from
//! the group list alone, never from the marks the window shows.

use std::collections::HashSet;

use serde::Deserialize;
use share::local::{OrgIn, PilotIn};
use share::{Head, Local};

use crate::clip::Copied;
use crate::local::{LocalView, Org};
use crate::settings::Settings;
use crate::wh_groups::WhGroups;

#[derive(Deserialize)]
struct Config {
    viewer: String,
}

/// The viewer page. Debug builds use a local one (npm run share).
fn viewer() -> String {
    if cfg!(debug_assertions) {
        return "http://localhost:1430/share/".into();
    }
    let c: Config = serde_json::from_str(include_str!("../../config/share.json")).expect("config/share.json");
    c.viewer
}

/// Every character Vigil knows to be the pilot's own.
pub struct Own {
    pub names: HashSet<String>,
    pub ids: HashSet<u64>,
}

impl Own {
    /// `logs`: the characters the logs know; `ids`: tiles' and signed-in characters' IDs.
    pub fn new(s: &Settings, logs: HashSet<String>, ids: impl IntoIterator<Item = u64>) -> Own {
        let mut names = logs;
        names.extend(s.main.clone());
        names.extend(s.signed_in.values().cloned());
        names.extend(s.hidden_tiles.iter().cloned());
        names.extend(s.tile_scale.keys().cloned());
        names.extend(s.free_positions.keys().cloned());
        let mut ids: HashSet<u64> = ids.into_iter().collect();
        ids.extend(s.signed_in.keys().filter_map(|id| id.parse::<u64>().ok()));
        Own { names, ids }
    }

    fn has(&self, name: &str, id: Option<u64>) -> bool {
        self.names.contains(name) || id.is_some_and(|id| self.ids.contains(&id))
    }
}

/// The Local analysis to share. Only these three go in: nothing here knows who is blue.
fn local(view: &LocalView, own: &Own, groups: Option<&WhGroups>) -> Local {
    let id = |id: u64| u32::try_from(id).ok();
    let org = |o: &Org| Some(OrgIn { id: id(o.id)?, name: o.name.clone(), ticker: o.ticker.clone(), npc: o.npc });
    let pilots: Vec<PilotIn> = view
        .pilots
        .iter()
        .filter(|p| !p.own && !own.has(&p.name, p.id))
        .map(|p| PilotIn {
            name: p.name.clone(),
            id: p.id.and_then(id),
            corp: p.corp.as_ref().and_then(org),
            alliance: p.alliance.as_ref().and_then(org),
            stats: p.stats.map(|s| (s.kills, s.danger, s.dangerous)),
            wh: groups.is_some_and(|g| g.listed(p.corp.as_ref().map(|c| c.id), p.alliance.as_ref().map(|a| a.id))),
        })
        .collect();
    // Not looked up (Online features off) is marked like "not reachable": never read as "no danger".
    Local::new(&pilots, view.esi_failed || view.offline, view.zkill_failed || view.offline)
}

/// What goes on the clipboard: the link, or the summary line.
pub fn text(copied: &Copied, view: Option<&LocalView>, own: &Own, groups: Option<&WhGroups>, hide_system: bool, summary: bool) -> Result<String, String> {
    let system = copied.system.as_deref().filter(|_| !hide_system).and_then(|s| crate::map::Map::get().system(s)).map(|s| s.id);
    let head = Head::new(copied.at, system);
    if let Some(report) = &copied.dscan {
        return Ok(if summary { share::dscan_summary(report) } else { share::dscan_link(&viewer(), &head, report) });
    }
    let view = view.filter(|v| v.at == copied.at && !v.busy).ok_or("still looking up names")?;
    let l = local(view, own, groups);
    Ok(if summary { l.summary() } else { l.link(&viewer(), &head) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{Pilot, Skip, Stats, StatsState};
    use crate::wh_groups::{mark, Marking};
    use share::Body;

    /// Invented: alliance 99000001 is a known wormhole group.
    const GROUPS: &str = r#"{ "alliances": [{ "alliance_id": 99000001, "use_in_vigil": true }], "corporations": [] }"#;

    fn org(id: u64, name: &str, ticker: &str) -> Option<Org> {
        Some(Org { id, name: Some(name.into()), ticker: Some(ticker.into()), npc: false })
    }

    fn pilot(id: u64, name: &str, own: bool, corp: u64, alliance: Option<u64>, danger: u32) -> Pilot {
        Pilot {
            name: name.into(),
            id: Some(id),
            own,
            corp: org(corp, &format!("Test Corp {corp}"), &format!("C{}", corp % 100)),
            alliance: alliance.and_then(|a| org(a, "Test Alliance", "TSTA")),
            stats: (!own).then_some(Stats { kills: 40, losses: 3, danger, dangerous: danger >= 50 }),
            state: StatsState::Done,
            skip: None,
            wh: false,
        }
    }

    /// Two own characters (one only known by its sign-in), a friend in a wormhole group, others.
    fn view() -> LocalView {
        LocalView {
            character: "Test Pilot Alpha".into(),
            at: 1_797_450_120_000,
            pilots: vec![
                pilot(2112000001, "Test Pilot Alpha", true, 98000001, None, 0),
                pilot(2112000002, "Test Pilot Bravo", false, 98000001, None, 90),
                pilot(2112000003, "Test Friend", false, 98000002, Some(99000001), 95),
                pilot(2112000004, "Test Neutral", false, 98000003, None, 70),
                pilot(2112000005, "Test Quiet", false, 98000002, Some(99000001), 5),
            ],
            busy: false,
            esi_failed: false,
            zkill_failed: false,
            offline: false,
            stats_for: 4,
        }
    }

    fn copied() -> Copied {
        Copied {
            character: "Test Pilot Alpha".into(),
            system: Some("J100001".into()),
            at: view().at,
            copy: copies::Copy::Local { pilots: view().pilots.into_iter().map(|p| p.name).collect() },
            dscan: None,
            new_ids: None,
            fit: None,
        }
    }

    fn own() -> Own {
        let mut s = Settings::default();
        s.signed_in.insert("2112000002".into(), "Test Pilot Bravo".into());
        Own::new(&s, HashSet::from(["Test Pilot Alpha".to_string()]), [])
    }

    #[test]
    fn own_characters_are_in_neither_the_link_nor_the_counts() {
        let groups = WhGroups::parse(GROUPS).unwrap();
        let link = text(&copied(), Some(&view()), &own(), Some(&groups), false, false).unwrap();
        let Some((_, Body::Local(l))) = share::decode(&link) else { panic!("{link}") };
        assert_eq!((l.total, l.dangerous, l.wh), (3, 2, 2));
        let names: Vec<_> = l.pilots.iter().map(|p| p.name.as_deref().unwrap()).collect();
        assert_eq!(names, ["Test Friend", "Test Neutral", "Test Quiet"]);
        assert!(l.corps.iter().all(|c| c.id != 98000001), "nor their corporation, when nobody else is in it");
        assert!(text(&copied(), Some(&view()), &own(), Some(&groups), false, true).unwrap().starts_with("Vigil Local: 3 · 2 dangerous · 2 in WH groups"));
    }

    /// The window marks blues (no WH, no DANGER); the link is the same, byte for byte.
    #[test]
    fn blue_status_never_changes_a_link() {
        let groups = WhGroups::parse(GROUPS).unwrap();
        let share_of = |v: &LocalView| [false, true].map(|summary| text(&copied(), Some(v), &own(), Some(&groups), false, summary).unwrap());
        let mut plain = view();
        mark(&mut plain, &Marking { list: Some(&groups), friendly_tags: &[], side: &threat::Side::default() });
        let mut by_tag = view();
        mark(&mut by_tag, &Marking { list: Some(&groups), friendly_tags: &["TSTA".into()], side: &threat::Side::default() });
        let mut by_contact = view();
        let side = threat::Side { pilots: [2112000003].into_iter().collect(), ..Default::default() };
        mark(&mut by_contact, &Marking { list: Some(&groups), friendly_tags: &[], side: &side });
        assert!(plain != by_tag && plain != by_contact, "the window does show them differently");
        assert_eq!(share_of(&plain), share_of(&by_tag));
        assert_eq!(share_of(&plain), share_of(&by_contact));
    }

    /// Pilots in the sharer's corporation or alliance get no zKillboard stats (local.rs). In a
    /// link they are "not checked", exactly like pilots past the first 50: the link is the same,
    /// byte for byte, whichever reason the window had (CLAUDE.md rule 12).
    #[test]
    fn a_corp_or_alliance_mate_is_shared_like_a_pilot_past_fifty() {
        let groups = WhGroups::parse(GROUPS).unwrap();
        let share_of = |v: &LocalView| [false, true].map(|summary| text(&copied(), Some(v), &own(), Some(&groups), false, summary).unwrap());
        let unchecked = |skip: Skip| {
            let mut v = view();
            for p in v.pilots.iter_mut().filter(|p| p.name == "Test Quiet") {
                (p.stats, p.state, p.skip) = (None, StatsState::Skipped, Some(skip));
            }
            v
        };
        let past_fifty = share_of(&unchecked(Skip::Limit));
        assert_eq!(share_of(&unchecked(Skip::Corp)), past_fifty);
        assert_eq!(share_of(&unchecked(Skip::Alliance)), past_fifty);
        let Some((_, Body::Local(l))) = share::decode(&past_fifty[0]) else { panic!() };
        assert_eq!(l.with_stats, 2, "\"Kill stats for 2 of 3\": no reason given");
    }

    #[test]
    fn the_system_can_be_hidden_and_a_lookup_must_be_finished() {
        let mut c = copied();
        c.system = Some("Jita".into());
        let system = |hide| share::decode(&text(&c, Some(&view()), &own(), None, hide, false).unwrap()).unwrap().0.system;
        assert_eq!((system(false), system(true)), (Some(30000142), None));
        let busy = LocalView { busy: true, ..view() };
        assert!(text(&c, Some(&busy), &own(), None, false, false).is_err());
        // Online features off: shared, but marked as not looked up.
        let off = LocalView { offline: true, ..view() };
        let Body::Local(l) = share::decode(&text(&c, Some(&off), &own(), None, false, false).unwrap()).unwrap().1 else { panic!() };
        assert!(l.esi_failed && l.zkill_failed);
        let older = LocalView { at: 5, ..view() };
        assert!(text(&c, Some(&older), &own(), None, false, false).is_err(), "another copy's lookup");
    }

    #[test]
    fn the_viewer_address_is_https_and_ends_where_the_data_starts() {
        let c: Config = serde_json::from_str(include_str!("../../config/share.json")).unwrap();
        assert!(c.viewer.starts_with("https://") && c.viewer.ends_with("/share/"));
    }
}
