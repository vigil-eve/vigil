//! Gathers what the threat level needs (milestone 4 step 1) from the app's state, and runs
//! `threat::assess` for every system a character is in:
//! - kills of the last 2 hours (zKillboard, `live`),
//! - the latest Local copy of that system and its lookup (`clip`, `local`),
//! - the pilot's side: their own characters and every signed-in character's blues (`presence`).
//!
//! The result carries the names it needs (corporation tickers, ship types) so the windows
//! only word it.

use crate::clip::Copies;
use crate::live::{Group, Live};
use crate::local::Views;
use crate::map::Map;
use crate::presence::{self, Presence};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ThreatView {
    /// By system name (as the logs write it).
    pub systems: BTreeMap<String, threat::Assessment>,
    /// Corporations and alliances named in `systems`, by ID.
    pub groups: BTreeMap<u64, Group>,
    /// Ship types named in `systems`, by type ID.
    pub ships: BTreeMap<u32, String>,
}

pub struct Inputs<'a> {
    pub live: &'a Mutex<Live>,
    pub copies: &'a Mutex<Copies>,
    pub local: &'a Mutex<Views>,
    pub presence: &'a Mutex<Presence>,
    /// Signed-in characters: ID → name.
    pub signed_in: BTreeMap<String, String>,
    /// Friendly tags (settings): corporation or alliance names or tickers.
    pub friendly: Vec<String>,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The pilot's side: own characters (tiles and signed-in), all signed-in characters' blues, and
/// the corporations and alliances named in the friendly tags (found through Local lookups,
/// which carry names and tickers).
pub fn side(presence: &Presence, signed_in: &BTreeMap<String, String>, friendly: &[String], views: &Views) -> threat::Side {
    let mut side = threat::Side::default();
    let tags: std::collections::HashSet<String> = friendly.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
    let named = |o: &crate::local::Org| [&o.name, &o.ticker].into_iter().flatten().any(|n| tags.contains(&n.to_lowercase()));
    if !tags.is_empty() {
        for p in views.0.values().flat_map(|v| &v.pilots) {
            if let Some(c) = p.corp.as_ref().filter(|c| named(c)) {
                side.corps.insert(c.id);
            }
            if let Some(a) = p.alliance.as_ref().filter(|a| named(a)) {
                side.alliances.insert(a.id);
            }
        }
    }
    side.own.extend(presence.tile_ids());
    side.own.extend(signed_in.keys().filter_map(|id| id.parse::<u64>().ok()));
    for f in presence.friends().into_values() {
        side.pilots.extend(f.pilots);
        side.corps.extend(f.corps);
        side.alliances.extend(f.alliances);
    }
    side
}

/// The latest Local copy of `system`, with what its lookup found (own characters left out).
fn local_of(system: &str, copies: &Copies, views: &Views) -> Option<threat::Local> {
    let copy = copies
        .all()
        .into_iter()
        .filter(|c| matches!(c.copy, copies::Copy::Local { .. }) && c.system.as_deref() == Some(system))
        .max_by_key(|c| c.at)?;
    let view = views.0.get(&copy.character).filter(|v| v.at == copy.at);
    let pilots = match view {
        Some(v) => v
            .pilots
            .iter()
            .filter(|p| !p.own)
            .map(|p| threat::LocalPilot {
                id: p.id,
                corp: p.corp.as_ref().map(|o| o.id),
                alliance: p.alliance.as_ref().map(|o| o.id),
                dangerous: p.stats.is_some_and(|s| s.dangerous),
            })
            .collect(),
        // Not looked up yet: nobody is known to be dangerous.
        None => Vec::new(),
    };
    Some(threat::Local { at: copy.at, pilots })
}

pub fn build(i: &Inputs) -> ThreatView {
    let now = now_ms();
    let map = Map::get();
    let (Ok(mut live), Ok(copies), Ok(views)) = (i.live.lock(), i.copies.lock(), i.local.lock()) else {
        return ThreatView::default();
    };
    let side = match i.presence.lock() {
        Ok(p) => side(&p, &i.signed_in, &i.friendly, &views),
        Err(_) => return ThreatView::default(),
    };
    let mut view = ThreatView::default();
    for id in live.here_ids() {
        let Some(system) = map.by_id(id).map(|s| s.name.clone()) else { continue };
        let local = local_of(&system, &copies, &views);
        let a = threat::assess(live.here_kills(id), local.as_ref(), &side, now);
        view.systems.insert(system, a);
    }
    // Names and stats for the corporations shown (asked by `live`, kept 1 hour).
    let corps: Vec<u64> = view.systems.values().flat_map(|a| a.corps.iter().map(|c| c.corp)).collect();
    let alliances: Vec<u64> = view.systems.values().flat_map(|a| a.corps.iter().filter_map(|c| c.alliance)).collect();
    let named: Vec<u64> = view.systems.values().flat_map(|a| a.recent.iter().filter_map(|k| k.corp)).collect();
    live.want_groups(corps.iter().chain(&named).copied(), alliances.iter().copied());
    for id in corps.into_iter().chain(named).chain(alliances) {
        view.groups.insert(id, live.group(id));
    }
    for t in view.systems.values().flat_map(|a| a.recent.iter().filter_map(|k| k.victim_ship)) {
        if let Some(name) = presence::ship_name(t) {
            view.ships.insert(t, name);
        }
    }
    view
}
