//! The threat level of one system (milestone 4 step 1, rule approved by the owner 2026-12-11):
//!
//! - **DANGER**: a counted kill here in the last 30 minutes, or a dangerous pilot in Local (not
//!   blue) whose corporation or alliance made a counted kill here in the last 2 hours.
//! - **ACTIVE**: counted kills in the last 2 hours, or dangerous pilots in Local (not blue).
//! - **QUIET**: zKillboard answered and none of the above.
//! - **UNKNOWN**: no answer from zKillboard (yet).
//!
//! A kill counts when a player was involved on the attacking side (zKillboard's `npc` flag is
//! off) and not every player attacker is on the pilot's side (own characters, blues). Local
//! counts only when its copy is of this system and less than 15 minutes old.
//!
//! Plain logic, no network: the app gathers the inputs.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Milliseconds since 1970.
pub type Ms = i64;

pub const MINUTE: Ms = 60_000;
/// A counted kill this recent: DANGER.
pub const RECENT: Ms = 30 * MINUTE;
/// The window kills are counted in.
pub const WINDOW: Ms = 120 * MINUTE;
/// A Local copy counts this long.
pub const LOCAL_FRESH: Ms = 15 * MINUTE;
/// Corporations listed (most kills here first).
pub const TOP_CORPS: usize = 5;
/// Newest counted kills listed.
pub const LAST_KILLS: usize = 3;

// ---- kills, from zKillboard's list ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Attacker {
    /// None for NPCs.
    pub character: Option<u64>,
    pub corp: Option<u64>,
    pub alliance: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Kill {
    pub id: u64,
    pub time: Ms,
    pub victim_ship: Option<u32>,
    pub attackers: Vec<Attacker>,
    /// zKillboard: only NPCs on the attacking side.
    pub npc: bool,
    /// zKillboard: the nearest celestial (a stargate, station, planet …).
    pub location: Option<u64>,
}

impl Kill {
    fn players(&self) -> impl Iterator<Item = &Attacker> {
        self.attackers.iter().filter(|a| a.character.is_some())
    }
}

/// Reads zKillboard's kill list (`/api/kills/...`). None if it is not one.
pub fn parse_zkill(body: &str) -> Option<Vec<Kill>> {
    #[derive(Deserialize)]
    struct A {
        character_id: Option<u64>,
        corporation_id: Option<u64>,
        alliance_id: Option<u64>,
    }
    #[derive(Deserialize)]
    struct V {
        ship_type_id: Option<u32>,
    }
    #[derive(Deserialize, Default)]
    struct Z {
        #[serde(default)]
        npc: bool,
        #[serde(rename = "locationID")]
        location_id: Option<u64>,
    }
    #[derive(Deserialize)]
    struct K {
        killmail_id: u64,
        killmail_time: Option<String>,
        #[serde(default)]
        attackers: Vec<A>,
        victim: Option<V>,
        #[serde(default)]
        zkb: Z,
    }
    let list: Vec<K> = serde_json::from_str(body).ok()?;
    Some(
        list.into_iter()
            .filter_map(|k| {
                Some(Kill {
                    id: k.killmail_id,
                    time: iso_time(k.killmail_time.as_deref()?)?,
                    victim_ship: k.victim.and_then(|v| v.ship_type_id),
                    attackers: k
                        .attackers
                        .into_iter()
                        .map(|a| Attacker { character: a.character_id, corp: a.corporation_id, alliance: a.alliance_id })
                        .collect(),
                    npc: k.zkb.npc,
                    location: k.zkb.location_id,
                })
            })
            .collect(),
    )
}

/// "2026-12-10T17:51:06Z" → ms since 1970.
pub fn iso_time(s: &str) -> Option<Ms> {
    let s = s.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let d: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i64> = time.split(':').map(|x| x.split('.').next()?.parse().ok()).collect::<Option<_>>()?;
    if d.len() != 3 || t.len() != 3 {
        return None;
    }
    let (y, m) = if d[1] <= 2 { (d[0] - 1, d[1]) } else { (d[0], d[1]) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d[2] - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(((days * 24 + t[0]) * 60 + t[1]) * 60_000 + t[2] * 1000)
}

// ---- the pilot's side, and Local ----------------------------------------------------------------

/// Who is on the pilot's side: their own characters and blues.
#[derive(Debug, Clone, Default)]
pub struct Side {
    pub own: HashSet<u64>,
    pub pilots: HashSet<u64>,
    pub corps: HashSet<u64>,
    pub alliances: HashSet<u64>,
}

impl Side {
    pub fn has(&self, character: Option<u64>, corp: Option<u64>, alliance: Option<u64>) -> bool {
        character.is_some_and(|c| self.own.contains(&c) || self.pilots.contains(&c))
            || corp.is_some_and(|c| self.corps.contains(&c))
            || alliance.is_some_and(|a| self.alliances.contains(&a))
    }
}

#[derive(Debug, Clone)]
pub struct LocalPilot {
    pub id: Option<u64>,
    pub corp: Option<u64>,
    pub alliance: Option<u64>,
    /// zKillboard danger rule (Haruspex): danger ratio 50%+ and 10+ kills.
    pub dangerous: bool,
}

/// The latest Local copy of this system, with when it was copied.
#[derive(Debug, Clone)]
pub struct Local {
    pub at: Ms,
    pub pilots: Vec<LocalPilot>,
}

// ---- the answer ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Unknown,
    Quiet,
    Active,
    Danger,
}

/// Why the level is what it is (the window words them).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reason {
    /// The newest counted kill.
    LastKill { ago: Ms, victim_ship: Option<u32>, pilots: usize, corp: Option<u64> },
    /// Counted kills in the last 2 hours.
    Kills { n: usize },
    /// Dangerous pilots in Local (not blue); how many are from corporations or alliances that
    /// killed here.
    DangerousInLocal { n: usize, from_killers: usize },
    /// No Local copy of this system in the last 15 minutes.
    NoRecentLocal,
    /// zKillboard has not answered (yet) or could not be reached.
    NoKillData { failed: bool },
}

/// A corporation behind counted kills here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CorpSeen {
    pub corp: u64,
    pub alliance: Option<u64>,
    /// Counted kills here (last 2 hours) it took part in.
    pub kills: usize,
    /// Pilots of it (or its alliance) in the counted Local copy.
    pub in_local: usize,
}

/// One of the newest counted kills.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecentKill {
    /// The killmail ID (zKillboard link).
    pub id: u64,
    pub ago: Ms,
    pub victim_ship: Option<u32>,
    /// Player attackers not on the pilot's side.
    pub pilots: usize,
    /// Their most common corporation.
    pub corp: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Assessment {
    pub level: Level,
    pub reasons: Vec<Reason>,
    pub corps: Vec<CorpSeen>,
    /// The newest counted kills, newest first.
    pub recent: Vec<RecentKill>,
}

/// Kill data for a system: none yet, failed, or the list.
pub enum Kills<'a> {
    Waiting,
    Failed,
    List(&'a [Kill]),
}

/// Counted kills: a player on the attacking side, and not all players on the pilot's side.
fn counted<'a>(kills: &'a [Kill], side: &Side, now: Ms) -> Vec<&'a Kill> {
    let mut out: Vec<&Kill> = kills
        .iter()
        .filter(|k| now - k.time < WINDOW && k.time <= now + MINUTE)
        .filter(|k| !k.npc && k.players().next().is_some())
        .filter(|k| !k.players().all(|a| side.has(a.character, a.corp, a.alliance)))
        .collect();
    out.sort_by_key(|k| std::cmp::Reverse((k.time, k.id)));
    out
}

// ---- gate camps (route safety) ------------------------------------------------------------------

/// Counted kills at one stargate within this time make a possible gate camp.
pub const CAMP_WINDOW: Ms = 30 * MINUTE;
pub const CAMP_KILLS: usize = 2;

/// A possible gate camp: counted kills at one stargate in the last 30 minutes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Camp {
    /// The stargate's item ID.
    pub gate: u64,
    pub kills: usize,
    /// The newest of them.
    pub last: Ms,
}

/// Stargates have item IDs 50,000,000 to 59,999,999.
fn is_stargate(id: u64) -> bool {
    (50_000_000..60_000_000).contains(&id)
}

/// The possible gate camps in a system's kill list, most kills first.
pub fn gate_camps(kills: &[Kill], side: &Side, now: Ms) -> Vec<Camp> {
    let mut by_gate: BTreeMap<u64, Camp> = BTreeMap::new();
    for k in counted(kills, side, now).into_iter().filter(|k| now - k.time < CAMP_WINDOW) {
        let Some(gate) = k.location.filter(|&l| is_stargate(l)) else { continue };
        let c = by_gate.entry(gate).or_insert(Camp { gate, kills: 0, last: k.time });
        c.kills += 1;
        c.last = c.last.max(k.time);
    }
    let mut camps: Vec<Camp> = by_gate.into_values().filter(|c| c.kills >= CAMP_KILLS).collect();
    camps.sort_by_key(|c| (std::cmp::Reverse(c.kills), std::cmp::Reverse(c.last)));
    camps
}

pub fn assess(kills: Kills, local: Option<&Local>, side: &Side, now: Ms) -> Assessment {
    let mut reasons = Vec::new();
    let local = local.filter(|l| now - l.at < LOCAL_FRESH);

    let list = match kills {
        Kills::List(list) => Some(counted(list, side, now)),
        Kills::Waiting => {
            reasons.push(Reason::NoKillData { failed: false });
            None
        }
        Kills::Failed => {
            reasons.push(Reason::NoKillData { failed: true });
            None
        }
    };

    // The corporations behind counted kills (not the pilot's side), most kills first.
    let mut corps: BTreeMap<u64, CorpSeen> = BTreeMap::new();
    for k in list.iter().flatten() {
        let mut seen = HashSet::new();
        for a in k.players().filter(|a| !side.has(a.character, a.corp, a.alliance)) {
            let Some(corp) = a.corp else { continue };
            if seen.insert(corp) {
                let c = corps.entry(corp).or_insert(CorpSeen { corp, alliance: a.alliance, kills: 0, in_local: 0 });
                c.kills += 1;
            }
        }
    }
    let killer_alliances: HashSet<u64> = corps.values().filter_map(|c| c.alliance).collect();

    // Local: dangerous pilots not on the pilot's side; those from the killers' groups.
    let mut dangerous = 0;
    let mut from_killers = 0;
    if let Some(l) = local {
        for p in l.pilots.iter().filter(|p| !side.has(p.id, p.corp, p.alliance)) {
            let killer = p.corp.is_some_and(|c| corps.contains_key(&c)) || p.alliance.is_some_and(|a| killer_alliances.contains(&a));
            if killer {
                if let Some(c) = p.corp.and_then(|c| corps.get_mut(&c)) {
                    c.in_local += 1;
                } else if let Some(c) = corps.values_mut().find(|c| c.alliance.is_some() && c.alliance == p.alliance) {
                    c.in_local += 1;
                }
            }
            if p.dangerous {
                dangerous += 1;
                if killer {
                    from_killers += 1;
                }
            }
        }
    }

    let recent: Vec<RecentKill> = list
        .iter()
        .flatten()
        .take(LAST_KILLS)
        .map(|k| {
            let theirs = || k.players().filter(|a| !side.has(a.character, a.corp, a.alliance));
            RecentKill {
                id: k.id,
                ago: (now - k.time).max(0),
                victim_ship: k.victim_ship,
                pilots: theirs().count(),
                corp: most_common(theirs().filter_map(|a| a.corp)),
            }
        })
        .collect();

    let mut level = Level::Unknown;
    if let Some(list) = &list {
        level = Level::Quiet;
        if let (Some(newest), Some(r)) = (list.first(), recent.first()) {
            reasons.push(Reason::LastKill { ago: r.ago, victim_ship: r.victim_ship, pilots: r.pilots, corp: r.corp });
            reasons.push(Reason::Kills { n: list.len() });
            level = if now - newest.time < RECENT { Level::Danger } else { Level::Active };
        }
    }
    if local.is_some() {
        if dangerous > 0 {
            reasons.push(Reason::DangerousInLocal { n: dangerous, from_killers });
            let by_local = if from_killers > 0 { Level::Danger } else { Level::Active };
            // Local counts even while the kill list is not in.
            level = level.max(by_local);
        }
    } else {
        reasons.push(Reason::NoRecentLocal);
    }

    let mut corps: Vec<CorpSeen> = corps.into_values().collect();
    corps.sort_by(|a, b| b.kills.cmp(&a.kills).then(b.in_local.cmp(&a.in_local)).then(a.corp.cmp(&b.corp)));
    corps.truncate(TOP_CORPS);
    Assessment { level, reasons, corps, recent }
}

fn most_common(ids: impl Iterator<Item = u64>) -> Option<u64> {
    let mut n: BTreeMap<u64, usize> = BTreeMap::new();
    for id in ids {
        *n.entry(id).or_default() += 1;
    }
    n.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Ms = 1_800_000_000_000;

    fn pilot(c: u64, corp: u64, alliance: Option<u64>) -> Attacker {
        Attacker { character: Some(c), corp: Some(corp), alliance }
    }
    fn npc() -> Attacker {
        Attacker { character: None, corp: Some(1000125), alliance: None }
    }
    fn kill(id: u64, minutes_ago: i64, attackers: Vec<Attacker>) -> Kill {
        Kill { id, time: NOW - minutes_ago * MINUTE, victim_ship: Some(29990), attackers, npc: false, location: None }
    }
    fn at(mut k: Kill, location: u64) -> Kill {
        k.location = Some(location);
        k
    }
    fn local(minutes_ago: i64, pilots: Vec<LocalPilot>) -> Local {
        Local { at: NOW - minutes_ago * MINUTE, pilots }
    }
    fn lp(id: u64, corp: u64, alliance: Option<u64>, dangerous: bool) -> LocalPilot {
        LocalPilot { id: Some(id), corp: Some(corp), alliance, dangerous }
    }

    #[test]
    fn reads_zkillboards_list() {
        let body = r#"[{"killmail_id": 5, "killmail_time": "2026-12-11T22:15:59Z", "solar_system_id": 30000142,
            "attackers": [{"character_id": 90000001, "corporation_id": 98000001, "alliance_id": 99000001, "final_blow": true},
                          {"corporation_id": 1000125, "ship_type_id": 1}],
            "victim": {"character_id": 90000002, "corporation_id": 98000002, "ship_type_id": 670},
            "zkb": {"locationID": 60003760, "npc": false, "solo": false}}]"#;
        let k = &parse_zkill(body).unwrap()[0];
        assert_eq!((k.id, k.victim_ship, k.npc, k.attackers.len()), (5, Some(670), false, 2));
        assert_eq!(k.time, iso_time("2026-12-11T22:15:59Z").unwrap());
        assert_eq!(k.attackers[1].character, None, "an NPC");
        assert_eq!(parse_zkill("[]").unwrap(), []);
        assert!(parse_zkill(r#"{"error": "x"}"#).is_none());
        assert_eq!(iso_time("1970-01-02T00:00:01Z"), Some(86_401_000));
    }

    #[test]
    fn quiet_active_danger_by_kill_age() {
        let side = Side::default();
        let none: [Kill; 0] = [];
        assert_eq!(assess(Kills::List(&none), None, &side, NOW).level, Level::Quiet);
        let old = [kill(1, 31, vec![pilot(1, 98000001, None)])];
        assert_eq!(assess(Kills::List(&old), None, &side, NOW).level, Level::Active);
        let recent = [kill(1, 29, vec![pilot(1, 98000001, None)])];
        let a = assess(Kills::List(&recent), None, &side, NOW);
        assert_eq!(a.level, Level::Danger);
        assert_eq!(a.reasons[0], Reason::LastKill { ago: 29 * MINUTE, victim_ship: Some(29990), pilots: 1, corp: Some(98000001) });
        assert_eq!(a.reasons[1], Reason::Kills { n: 1 });
        assert_eq!(a.reasons[2], Reason::NoRecentLocal);
        let too_old = [kill(1, 120, vec![pilot(1, 98000001, None)])];
        assert_eq!(assess(Kills::List(&too_old), None, &side, NOW).level, Level::Quiet, "outside 2 h");
    }

    #[test]
    fn npc_only_kills_and_kills_by_our_side_do_not_count() {
        let mut side = Side::default();
        side.own.insert(7);
        side.corps.insert(98000009);
        let mut by_rats = kill(1, 5, vec![npc()]);
        by_rats.npc = true;
        let ours = kill(2, 5, vec![pilot(7, 98000003, None), pilot(8, 98000009, None), npc()]);
        let mixed = kill(3, 50, vec![pilot(7, 98000003, None), pilot(9, 98000004, Some(99000004))]);
        let list = [by_rats, ours, mixed];
        let a = assess(Kills::List(&list), None, &side, NOW);
        assert_eq!(a.level, Level::Active, "only the mixed kill counts, 50 min ago");
        assert_eq!(a.reasons[0], Reason::LastKill { ago: 50 * MINUTE, victim_ship: Some(29990), pilots: 1, corp: Some(98000004) });
        assert_eq!(a.corps, [CorpSeen { corp: 98000004, alliance: Some(99000004), kills: 1, in_local: 0 }], "our side is not listed");
    }

    #[test]
    fn local_raises_the_level_when_fresh() {
        let side = Side { pilots: [50].into(), ..Side::default() };
        let list = [kill(1, 60, vec![pilot(1, 98000001, Some(99000001)), pilot(2, 98000002, None)])];
        // A dangerous pilot of the killers' alliance (another corporation): DANGER.
        let l = local(5, vec![lp(3, 98000005, Some(99000001), true), lp(4, 98000006, None, false)]);
        let a = assess(Kills::List(&list), Some(&l), &side, NOW);
        assert_eq!(a.level, Level::Danger);
        assert!(a.reasons.contains(&Reason::DangerousInLocal { n: 1, from_killers: 1 }));
        assert_eq!(a.corps[0].in_local, 1);
        // Dangerous but not from the killers: ACTIVE (no kills at all: still ACTIVE).
        let l = local(5, vec![lp(4, 98000006, None, true)]);
        assert_eq!(assess(Kills::List(&[]), Some(&l), &side, NOW).level, Level::Active);
        // A blue is never a danger.
        let l = local(5, vec![lp(50, 98000006, None, true)]);
        assert_eq!(assess(Kills::List(&[]), Some(&l), &side, NOW).level, Level::Quiet);
        // A Local copy 15 minutes old no longer counts.
        let l = local(15, vec![lp(4, 98000006, None, true)]);
        let a = assess(Kills::List(&[]), Some(&l), &side, NOW);
        assert_eq!((a.level, a.reasons.as_slice()), (Level::Quiet, [Reason::NoRecentLocal].as_slice()));
    }

    #[test]
    fn unknown_until_zkillboard_answers_but_local_still_counts() {
        let side = Side::default();
        let a = assess(Kills::Waiting, None, &side, NOW);
        assert_eq!((a.level, a.reasons[0].clone()), (Level::Unknown, Reason::NoKillData { failed: false }));
        assert_eq!(assess(Kills::Failed, None, &side, NOW).reasons[0], Reason::NoKillData { failed: true });
        let l = local(1, vec![lp(4, 98000006, None, true)]);
        assert_eq!(assess(Kills::Waiting, Some(&l), &side, NOW).level, Level::Active);
    }

    #[test]
    fn corps_are_the_top_five_by_kills() {
        let side = Side::default();
        let list: Vec<Kill> = (0..7u64)
            .flat_map(|c| (0..=c).map(move |i| kill(c * 10 + i, 40, vec![pilot(c, 98000000 + c, None), pilot(c + 100, 98000000 + c, None)])))
            .collect();
        let a = assess(Kills::List(&list), None, &side, NOW);
        let ids: Vec<(u64, usize)> = a.corps.iter().map(|c| (c.corp, c.kills)).collect();
        assert_eq!(ids, [(98000006, 7), (98000005, 6), (98000004, 5), (98000003, 4), (98000002, 3)], "two pilots of one corp: one kill");
    }

    #[test]
    fn the_newest_three_counted_kills() {
        let side = Side { own: [7].into(), ..Side::default() };
        let mut by_rats = kill(9, 1, vec![npc()]);
        by_rats.npc = true;
        let list = [
            kill(1, 50, vec![pilot(1, 98000001, None)]),
            kill(2, 10, vec![pilot(1, 98000001, None), pilot(2, 98000002, None), pilot(3, 98000002, None), pilot(7, 98000007, None)]),
            by_rats,
            kill(3, 20, vec![pilot(4, 98000004, None)]),
            kill(4, 90, vec![pilot(5, 98000005, None)]),
        ];
        let a = assess(Kills::List(&list), None, &side, NOW);
        let r: Vec<(u64, Ms, usize, Option<u64>)> = a.recent.iter().map(|k| (k.id, k.ago, k.pilots, k.corp)).collect();
        assert_eq!(r, [(2, 10 * MINUTE, 3, Some(98000002)), (3, 20 * MINUTE, 1, Some(98000004)), (1, 50 * MINUTE, 1, Some(98000001))]);
        assert_eq!(assess(Kills::Waiting, None, &side, NOW).recent, []);
    }

    #[test]
    fn two_kills_at_one_stargate_in_half_an_hour_are_a_camp() {
        let side = Side::default();
        let gate = 50_001_234;
        let them = || vec![pilot(91000001, 98000001, None)];
        // Two at the gate within 30 min: a camp.
        let kills = [at(kill(1, 5, them()), gate), at(kill(2, 20, them()), gate)];
        assert_eq!(gate_camps(&kills, &side, NOW), [Camp { gate, kills: 2, last: NOW - 5 * MINUTE }]);
        // One kill; one too old; at a station; on two different gates; NPC only: none.
        assert!(gate_camps(&[at(kill(1, 5, them()), gate)], &side, NOW).is_empty());
        assert!(gate_camps(&[at(kill(1, 5, them()), gate), at(kill(2, 40, them()), gate)], &side, NOW).is_empty());
        assert!(gate_camps(&[at(kill(1, 5, them()), 60_003_760), at(kill(2, 6, them()), 60_003_760)], &side, NOW).is_empty());
        assert!(gate_camps(&[at(kill(1, 5, them()), gate), at(kill(2, 6, them()), gate + 1)], &side, NOW).is_empty());
        assert!(gate_camps(&[at(kill(1, 5, vec![npc()]), gate), at(kill(2, 6, vec![npc()]), gate)], &side, NOW).is_empty());
        // Our own side's kills do not count.
        let mut ours = Side::default();
        ours.corps.insert(98000001);
        assert!(gate_camps(&kills, &ours, NOW).is_empty());
        // zKillboard's locationID is read.
        let body = r#"[{"killmail_id": 5, "killmail_time": "2026-12-11T22:15:59Z", "attackers": [], "zkb": {"locationID": 50001234}}]"#;
        assert_eq!(parse_zkill(body).unwrap()[0].location, Some(50_001_234));
    }
}
