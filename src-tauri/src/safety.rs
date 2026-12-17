//! Route safety (milestone 4 step 5): possible gate camps on the route and big fights near
//! it. Camps: 2+ counted player kills at one stargate in the last 30 minutes (zKillboard,
//! asked only for route systems where ESI counts a ship kill in the last hour, 10 at most).
//! Fights: 10+ ship and pod kills in ESI's last hour within 5 jumps of the route.

use crate::live::Live;
use crate::map::{Map, Route, Space};
use serde::Serialize;
use std::collections::HashSet;

/// A big fight: this many ship and pod kills in ESI's last hour …
pub const FIGHT_KILLS: u32 = 10;
/// … within this many jumps of the route.
pub const FIGHT_JUMPS: u32 = 5;
/// Route systems asked about on zKillboard at most.
pub const ASK_MAX: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Camp,
    Fight,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warning {
    pub kind: Kind,
    pub system: String,
    pub kills: u32,
    /// A camp: minutes since its newest kill.
    pub ago_min: Option<i64>,
    /// A fight: jumps from the route (0 = on it).
    pub away: u32,
}

/// The known-space systems of a route, in order (the start included).
fn ids(map: &Map, route: &Route) -> Vec<u32> {
    route.systems.iter().filter(|s| !s.j).filter_map(|s| map.system(&s.name)).map(|s| s.id).collect()
}

/// The route systems to ask zKillboard about: ESI counts a ship kill there in the last hour;
/// the nearest first, 10 at most.
pub fn to_ask(map: &Map, route: &Route, live: &Live) -> Vec<u32> {
    ids(map, route).into_iter().filter(|&id| live.ship_kills(id) > 0).take(ASK_MAX).collect()
}

/// The warnings for a route, camps first (in route order), then fights (nearest first).
pub fn warnings(map: &Map, route: &Route, live: &Live, side: &threat::Side, now: i64) -> Vec<Warning> {
    let on: Vec<u32> = ids(map, route);
    let name = |id: u32| map.by_id(id).map(|s| s.name.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for &id in &on {
        let Some(kills) = live.route_kills(id) else { continue };
        if let Some(c) = threat::gate_camps(kills, side, now).first() {
            out.push(Warning {
                kind: Kind::Camp,
                system: name(id),
                kills: c.kills as u32,
                ago_min: Some(((now - c.last) / 60_000).max(0)),
                away: 0,
            });
        }
    }
    let mut fights: Vec<(u32, u32, u32)> = map
        .within(&on, FIGHT_JUMPS)
        .into_iter()
        .filter(|&(id, _)| map.by_id(id).is_some_and(|s| s.space == Space::K))
        .map(|(id, d)| (d, id, live.ship_kills(id)))
        .filter(|&(_, _, k)| k >= FIGHT_KILLS)
        .collect();
    fights.sort_by_key(|&(d, id, k)| (d, std::cmp::Reverse(k), id));
    out.extend(fights.into_iter().map(|(d, id, k)| Warning { kind: Kind::Fight, system: name(id), kills: k, ago_min: None, away: d }));
    out
}

/// The camp systems to route around (never the start or the destination).
pub fn camp_ids(map: &Map, warnings: &[Warning], from: &str, to: &str) -> HashSet<u32> {
    warnings
        .iter()
        .filter(|w| w.kind == Kind::Camp && !w.system.eq_ignore_ascii_case(from) && !w.system.eq_ignore_ascii_case(to))
        .filter_map(|w| map.system(&w.system).map(|s| s.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Answer, Job};
    use crate::map::Prefer;

    fn ok(body: String) -> Answer {
        Answer { status: 200, body, ..Default::default() }
    }

    #[test]
    fn camps_on_the_route_and_fights_near_it() {
        let map = Map::get();
        let route = map.route("Jita", &[], "Amarr", Prefer::Shortest).unwrap();
        let on: HashSet<&str> = route.systems.iter().map(|s| s.name.as_str()).collect();
        let camp = map.system(&route.systems[3].name).unwrap().id;
        // A system one jump off the route, for the fight.
        let off = map
            .within(&[camp], 1)
            .into_iter()
            .find(|&(id, d)| d == 1 && !on.contains(map.by_id(id).unwrap().name.as_str()))
            .map(|(id, _)| id)
            .unwrap();
        let now = threat::iso_time("2030-01-01T12:00:00Z").unwrap();
        let mut live = Live::default();
        live.apply(
            Job::EsiKills,
            now,
            &ok(format!(
                r#"[{{"system_id":{camp},"ship_kills":2,"pod_kills":0,"npc_kills":0}},{{"system_id":{off},"ship_kills":9,"pod_kills":3,"npc_kills":0}}]"#
            )),
        );
        // zKillboard is asked about the route system with kills only.
        assert_eq!(to_ask(map, &route, &live), [camp]);
        assert!(warnings(map, &route, &live, &threat::Side::default(), now).iter().all(|w| w.kind == Kind::Fight), "no camp before zKillboard answers");

        live.want_route([camp]);
        let kill = |id: u32, time: &str| {
            format!(r#"{{"killmail_id":{id},"killmail_time":"{time}","attackers":[{{"character_id":91000001,"corporation_id":98000001}}],"zkb":{{"locationID":50001234}}}}"#)
        };
        live.apply(Job::ZkillRoute(camp), now, &ok(format!("[{},{}]", kill(1, "2030-01-01T11:50:00Z"), kill(2, "2030-01-01T11:40:00Z"))));
        let w = warnings(map, &route, &live, &threat::Side::default(), now);
        let name = |id: u32| map.by_id(id).unwrap().name.clone();
        assert_eq!(w[0], Warning { kind: Kind::Camp, system: name(camp), kills: 2, ago_min: Some(10), away: 0 });
        assert_eq!(w[1], Warning { kind: Kind::Fight, system: name(off), kills: 12, ago_min: None, away: 1 });
        assert_eq!(w.len(), 2);

        // Avoiding it: never the start or the destination.
        assert_eq!(camp_ids(map, &w, "Jita", "Amarr"), HashSet::from([camp]));
        assert!(camp_ids(map, &w, &name(camp), "Amarr").is_empty());
    }
}
