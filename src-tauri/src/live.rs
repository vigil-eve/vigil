//! Live numbers for the travel window, from public sources (no sign-in):
//! - ESI: ship, pod and NPC kills and jumps in the last hour, for every system (one request
//!   each, asked again only after the `Expires` time ESI gives, with its ETag).
//! - zKillboard: kills in the last 6 hours for each J-space system on a path (one request per
//!   system, kept for the `max-age` zKillboard gives, one request at a time and spaced out).
//!
//! - Threat level (milestone 4 step 1): for each system where one of the pilot's characters
//!   is, zKillboard's kills of the last 2 hours (full killmails); for the top attacking
//!   corporations, zKillboard corporation stats and ESI names and tickers.
//!   Kills from zKillboard's live feed (r2z2.rs) in those systems join the list, one entry per
//!   killmail ID, so a new kill shows within seconds of reaching zKillboard.
//!
//! Every zKillboard answer is kept for its `Cache-Control: max-age` (1 hour when absent, never
//! less than 10 minutes): zKillboard's CDN gives the same answer until then. ESI names follow
//! `Expires` and send the ETag back. A failure is asked again after 5 minutes. zKillboard and
//! ESI's waits are shared with the rest of Vigil (limits.rs): `next_job` only picks a request
//! the limits let go now.
//!
//! `Live` holds the counts and the schedule and is plain data (tested without a network);
//! `run` is the thread that asks and sends the counts to the travel window.

use crate::limits;
use crate::map::{Map, Space};
use crate::online::{self, Client, NoAnswer, Why};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const ESI_KILLS: &str = "https://esi.evetech.net/universe/system_kills";
const ESI_JUMPS: &str = "https://esi.evetech.net/universe/system_jumps";
const SIX_HOURS: i64 = 6 * 3600 * 1000;
const HOUR: i64 = 3600 * 1000;
const MINUTE: i64 = 60 * 1000;

const ZKILL_STATS: &str = "https://zkillboard.com/api/stats/corporationID";
const ESI: &str = "https://esi.evetech.net";

fn zkill_url(system_id: u32) -> String {
    format!("https://zkillboard.com/api/kills/solarSystemID/{system_id}/pastSeconds/21600/")
}

/// A system's numbers for the last hour (ESI).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct KStats {
    /// Ships and pods destroyed.
    pub deaths: u32,
    pub jumps: u32,
    pub npc: u32,
}

/// A J-space system's kills (zKillboard).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct JKills {
    pub h6: u32,
    pub h1: u32,
}

/// What the travel window receives ("vigil-live"), by the system names the logs use.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LiveView {
    /// Known-space systems with any number above zero.
    pub k: BTreeMap<String, KStats>,
    /// J-space systems on a path, once zKillboard has answered for them.
    pub j: BTreeMap<String, JKills>,
}

/// One request to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    EsiKills,
    EsiJumps,
    Zkill(u32),
    /// A system one of the pilot's characters is in: kills of the last 2 hours.
    ZkillHere(u32),
    /// A system on the travel route with kills in ESI's last hour: kills of the last hour.
    ZkillRoute(u32),
    /// A corporation's zKillboard stats.
    ZkillCorp(u64),
    /// A corporation's or alliance's name and ticker (ESI).
    EsiCorp(u64),
    EsiAlliance(u64),
}

impl Job {
    pub fn url(self) -> String {
        match self {
            Job::EsiKills => ESI_KILLS.into(),
            Job::EsiJumps => ESI_JUMPS.into(),
            Job::Zkill(id) => zkill_url(id),
            Job::ZkillHere(id) => format!("https://zkillboard.com/api/kills/solarSystemID/{id}/pastSeconds/7200/"),
            Job::ZkillRoute(id) => format!("https://zkillboard.com/api/kills/solarSystemID/{id}/pastSeconds/3600/"),
            Job::ZkillCorp(id) => format!("{ZKILL_STATS}/{id}/"),
            Job::EsiCorp(id) => format!("{ESI}/corporations/{id}/"),
            Job::EsiAlliance(id) => format!("{ESI}/alliances/{id}/"),
        }
    }

    pub fn zkill(self) -> bool {
        matches!(self, Job::Zkill(_) | Job::ZkillHere(_) | Job::ZkillRoute(_) | Job::ZkillCorp(_))
    }
}

/// A corporation or alliance, as the threat level shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Group {
    pub name: Option<String>,
    pub ticker: Option<String>,
    /// zKillboard: kills, and danger ratio (0-100); corporations only.
    pub kills: Option<u32>,
    pub danger: Option<u32>,
}

/// The kills of the last 2 hours in a system the pilot is in.
#[derive(Debug, Default)]
struct Here {
    kills: Option<Vec<threat::Kill>>,
    failed: bool,
    next: i64,
    /// Kills from zKillboard's live feed (r2z2.rs), by killmail ID: a kill sent again under a new
    /// sequence number counts once. Only for systems the pilot is in; forgotten on leaving.
    live: BTreeMap<u64, threat::Kill>,
    /// zKillboard's list plus the live kills not in it (empty while there are no live kills).
    merged: Vec<threat::Kill>,
}

impl Here {
    /// Drops live kills older than the threat level's 2 hours and rebuilds the merged list: one
    /// entry per killmail ID.
    fn merge(&mut self, now: i64) {
        self.live.retain(|_, k| k.time > now - threat::WINDOW);
        self.merged.clear();
        if self.live.is_empty() {
            return;
        }
        let mut all = self.kills.clone().unwrap_or_default();
        let known: std::collections::HashSet<u64> = all.iter().map(|k| k.id).collect();
        all.extend(self.live.values().filter(|k| !known.contains(&k.id)).cloned());
        all.sort_by_key(|k| std::cmp::Reverse((k.time, k.id)));
        self.merged = all;
    }
}

/// The parts of an answer that matter.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    /// 0 = no answer at all (network down).
    pub status: u16,
    pub body: String,
    pub expires: Option<String>,
    pub cache_control: Option<String>,
    pub etag: Option<String>,
}

#[derive(Debug, Default)]
struct Feed {
    /// Do not ask before this time (ms since 1970).
    next: i64,
    etag: Option<String>,
}

#[derive(Debug, Default)]
pub struct Live {
    kills: HashMap<u32, (u32, u32)>,
    jumps: HashMap<u32, u32>,
    esi_kills: Feed,
    esi_jumps: Feed,
    /// Kill times (ms) per J-space system, from zKillboard's last answer.
    zkill: HashMap<u32, Vec<i64>>,
    /// When each J-space system may be asked again.
    zkill_next: HashMap<u32, i64>,
    /// J-space systems on a path now (only these are asked for).
    wanted: BTreeSet<u32>,
    /// Systems the pilot's characters are in, and their kills of the last 2 hours.
    here: BTreeMap<u32, Here>,
    /// Systems on the travel route asked for (route safety), and their kills of the last hour.
    route: BTreeMap<u32, Here>,
    /// Corporations and alliances the threat level shows, and what is known of them.
    corps: BTreeSet<u64>,
    alliances: BTreeSet<u64>,
    groups: HashMap<u64, Group>,
    /// When each corporation's stats / each group's name may be asked again.
    stats_next: HashMap<u64, i64>,
    names_next: HashMap<u64, i64>,
    /// ESI's ETag for each name, sent back when it is asked again.
    names_etag: HashMap<u64, String>,
    /// Something new arrived since the last view.
    pub changed: bool,
}

/// Least time between two zKillboard requests.
const ZKILL_GAP: i64 = limits::ZKILL_GAP;
/// Shortest wait before asking again, whatever the answer says.
const ESI_MIN: i64 = MINUTE;
const ZKILL_MIN: i64 = 10 * MINUTE;
/// After a failure.
const RETRY: i64 = 5 * MINUTE;

/// How long to keep a zKillboard answer: its max-age, 1 hour when absent, at least 10 minutes.
fn zkill_keep(a: &Answer) -> i64 {
    a.cache_control.as_deref().and_then(max_age).map_or(HOUR, |s| s * 1000).max(ZKILL_MIN)
}

/// When ESI's answer may be asked again: its Expires, else in an hour; at least a minute.
fn esi_next(a: &Answer, now: i64) -> i64 {
    a.expires.as_deref().and_then(http_date).unwrap_or(now + HOUR).max(now + ESI_MIN)
}

/// zKillboard can answer 200 with `{"error": ...}`: that is a failure.
pub fn zkill_error(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| v.get("error").is_some())
}

impl Live {
    /// The Online features switch changed: every number is forgotten, and asked again once it
    /// is on. The waits ESI and zKillboard asked for still hold (limits.rs).
    pub fn forget(&mut self) {
        let empty = |list: &BTreeMap<u32, Here>| list.keys().map(|&id| (id, Here::default())).collect();
        *self = Live {
            here: empty(&self.here),
            route: empty(&self.route),
            wanted: std::mem::take(&mut self.wanted),
            changed: true,
            ..Live::default()
        };
    }

    /// The J-space systems now on a path (by ID).
    pub fn want(&mut self, ids: impl IntoIterator<Item = u32>) {
        let ids: BTreeSet<u32> = ids.into_iter().collect();
        if ids != self.wanted {
            self.wanted = ids;
            self.changed = true;
        }
    }

    /// The systems the pilot's characters are in (by ID).
    pub fn want_here(&mut self, ids: impl IntoIterator<Item = u32>) {
        let ids: BTreeSet<u32> = ids.into_iter().collect();
        self.here.retain(|id, _| ids.contains(id));
        for id in ids {
            self.here.entry(id).or_default();
        }
    }

    /// The systems on the travel route to ask zKillboard about (route safety).
    pub fn want_route(&mut self, ids: impl IntoIterator<Item = u32>) {
        let ids: BTreeSet<u32> = ids.into_iter().collect();
        self.route.retain(|id, _| ids.contains(id));
        for id in ids {
            self.route.entry(id).or_default();
        }
    }

    /// A route system's kills of the last hour; None until known.
    pub fn route_kills(&self, id: u32) -> Option<&[threat::Kill]> {
        fn kills(h: &Here) -> Option<&[threat::Kill]> {
            h.kills.as_deref()
        }
        self.here.get(&id).and_then(kills).or_else(|| self.route.get(&id).and_then(kills))
    }

    /// Ship and pod kills of the last hour (ESI), by system.
    pub fn ship_kills(&self, id: u32) -> u32 {
        self.kills.get(&id).map_or(0, |k| k.0)
    }

    /// The corporations and alliances the threat level shows.
    pub fn want_groups(&mut self, corps: impl IntoIterator<Item = u64>, alliances: impl IntoIterator<Item = u64>) {
        self.corps = corps.into_iter().collect();
        self.alliances = alliances.into_iter().collect();
    }

    /// A system's kills of the last 2 hours, for the threat level: zKillboard's list with the live
    /// feed's kills added. Live kills alone are enough to show (they can only raise the level);
    /// QUIET still needs zKillboard's answer.
    pub fn here_kills(&self, id: u32) -> threat::Kills<'_> {
        match self.here.get(&id) {
            Some(h) if !h.merged.is_empty() => threat::Kills::List(&h.merged),
            Some(Here { kills: Some(k), .. }) => threat::Kills::List(k),
            Some(Here { failed: true, .. }) => threat::Kills::Failed,
            _ => threat::Kills::Waiting,
        }
    }

    /// A kill from zKillboard's live feed (r2z2.rs) in `system`. Kept only while a character is
    /// there; false (dropped) otherwise.
    pub fn add_live_kill(&mut self, system: u32, kill: threat::Kill, now: i64) -> bool {
        let Some(h) = self.here.get_mut(&system) else { return false };
        h.live.insert(kill.id, kill);
        h.merge(now);
        self.changed = true;
        true
    }

    /// The systems the pilot's characters are in.
    pub fn here_ids(&self) -> Vec<u32> {
        self.here.keys().copied().collect()
    }

    pub fn group(&self, id: u64) -> Group {
        self.groups.get(&id).cloned().unwrap_or_default()
    }

    /// The next request to make at `now`, if any is due and `free` (the shared limits) lets it
    /// go now.
    pub fn next_job(&self, now: i64, free: impl Fn(Job) -> bool) -> Option<Job> {
        let esi = [
            (now >= self.esi_kills.next).then_some(Job::EsiKills),
            (now >= self.esi_jumps.next).then_some(Job::EsiJumps),
        ];
        let due = |id: &u64| self.names_next.get(id).is_none_or(|&t| now >= t);
        let names = self.corps.iter().filter(|id| due(id)).map(|&id| Job::EsiCorp(id));
        let names = names.chain(self.alliances.iter().filter(|id| due(id)).map(|&id| Job::EsiAlliance(id)));
        if let Some(job) = esi.into_iter().flatten().chain(names).find(|&j| free(j)) {
            return Some(job);
        }
        if !free(Job::Zkill(0)) {
            return None;
        }
        // Where the pilot is first, then the corporations there, then the J-space paths.
        if let Some((&id, _)) = self.here.iter().filter(|(_, h)| now >= h.next).min_by_key(|(_, h)| h.next) {
            return Some(Job::ZkillHere(id));
        }
        // Then the travel route (systems already asked for as "here" are not asked twice).
        if let Some((&id, _)) =
            self.route.iter().filter(|(id, h)| now >= h.next && !self.here.contains_key(id)).min_by_key(|(_, h)| h.next)
        {
            return Some(Job::ZkillRoute(id));
        }
        if let Some(&id) = self.corps.iter().find(|id| self.stats_next.get(id).is_none_or(|&t| now >= t)) {
            return Some(Job::ZkillCorp(id));
        }
        // Never asked first, then the longest due.
        self.wanted
            .iter()
            .map(|&id| (self.zkill_next.get(&id).copied().unwrap_or(i64::MIN), id))
            .filter(|&(next, _)| next <= now)
            .min()
            .map(|(_, id)| Job::Zkill(id))
    }

    /// Takes in the answer to `job`.
    pub fn apply(&mut self, job: Job, now: i64, a: &Answer) {
        match job {
            Job::EsiKills | Job::EsiJumps => {
                let ok = a.status == 200 && self.esi_body(job, &a.body);
                let feed = if job == Job::EsiKills { &mut self.esi_kills } else { &mut self.esi_jumps };
                if ok || a.status == 304 {
                    feed.next = esi_next(a, now);
                    if a.etag.is_some() {
                        feed.etag = a.etag.clone();
                    }
                } else {
                    feed.next = now + RETRY;
                }
                if ok {
                    self.changed = true;
                }
            }
            // zKillboard asked Vigil to wait (limits.rs holds the pause): asked again after it.
            _ if job.zkill() && a.status == 429 => {}
            Job::ZkillHere(id) | Job::ZkillRoute(id) => {
                let list = if matches!(job, Job::ZkillHere(_)) { &mut self.here } else { &mut self.route };
                let Some(h) = list.get_mut(&id) else { return };
                match (a.status, threat::parse_zkill(&a.body)) {
                    (200, Some(kills)) => {
                        h.kills = Some(kills);
                        h.failed = false;
                        h.next = now + zkill_keep(a);
                        h.merge(now);
                    }
                    _ => {
                        h.failed = h.kills.is_none();
                        h.next = now + RETRY;
                    }
                }
                self.changed = true;
            }
            Job::ZkillCorp(id) => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Z {
                    #[serde(default)]
                    ships_destroyed: u32,
                    #[serde(default)]
                    danger_ratio: u32,
                }
                let ok = (a.status == 200 && !zkill_error(&a.body)).then(|| serde_json::from_str::<Z>(&a.body).ok()).flatten();
                if let Some(z) = &ok {
                    let g = self.groups.entry(id).or_default();
                    g.kills = Some(z.ships_destroyed);
                    g.danger = Some(z.danger_ratio);
                    self.changed = true;
                }
                self.stats_next.insert(id, now + if ok.is_some() { zkill_keep(a) } else { RETRY });
            }
            Job::EsiCorp(id) | Job::EsiAlliance(id) => {
                #[derive(Deserialize)]
                struct N {
                    name: String,
                    ticker: String,
                }
                let ok = (a.status == 200).then(|| serde_json::from_str::<N>(&a.body).ok()).flatten();
                if let Some(n) = &ok {
                    let g = self.groups.entry(id).or_default();
                    g.name = Some(n.name.clone());
                    g.ticker = Some(n.ticker.clone());
                    self.changed = true;
                }
                // 304: the name and ticker are unchanged, kept until the new Expires.
                let same = a.status == 304 && self.groups.get(&id).is_some_and(|g| g.name.is_some());
                if ok.is_some() || same {
                    self.names_next.insert(id, esi_next(a, now));
                    if let Some(tag) = &a.etag {
                        self.names_etag.insert(id, tag.clone());
                    }
                } else {
                    self.names_next.insert(id, now + RETRY);
                }
            }
            Job::Zkill(id) => {
                match (a.status, zkill_times(&a.body)) {
                    (200, Some(times)) => {
                        self.zkill_next.insert(id, now + zkill_keep(a));
                        self.zkill.insert(id, times);
                        self.changed = true;
                    }
                    _ => {
                        self.zkill_next.insert(id, now + RETRY);
                    }
                }
            }
        }
    }

    fn esi_body(&mut self, job: Job, body: &str) -> bool {
        #[derive(Deserialize)]
        struct Kills {
            system_id: u32,
            #[serde(default)]
            ship_kills: u32,
            #[serde(default)]
            pod_kills: u32,
            #[serde(default)]
            npc_kills: u32,
        }
        #[derive(Deserialize)]
        struct Jumps {
            system_id: u32,
            ship_jumps: u32,
        }
        match job {
            Job::EsiKills => match serde_json::from_str::<Vec<Kills>>(body) {
                Ok(list) => {
                    self.kills = list.into_iter().map(|k| (k.system_id, (k.ship_kills + k.pod_kills, k.npc_kills))).collect();
                    true
                }
                Err(_) => false,
            },
            Job::EsiJumps => match serde_json::from_str::<Vec<Jumps>>(body) {
                Ok(list) => {
                    self.jumps = list.into_iter().map(|j| (j.system_id, j.ship_jumps)).collect();
                    true
                }
                Err(_) => false,
            },
            _ => false,
        }
    }

    /// The ETag to send back with `job` (ESI answers 304 when nothing changed).
    pub fn etag(&self, job: Job) -> Option<&str> {
        match job {
            Job::EsiKills => self.esi_kills.etag.as_deref(),
            Job::EsiJumps => self.esi_jumps.etag.as_deref(),
            // Only while the name is known: a 304 must have something to keep.
            Job::EsiCorp(id) | Job::EsiAlliance(id) if self.groups.get(&id).is_some_and(|g| g.name.is_some()) => {
                self.names_etag.get(&id).map(String::as_str)
            }
            _ => None,
        }
    }

    /// The numbers by system name, counted at `now` (kills age out of the last hour and 6 h).
    pub fn view(&self, map: &Map, now: i64) -> LiveView {
        let mut k: BTreeMap<String, KStats> = BTreeMap::new();
        let ids: BTreeSet<u32> = self.kills.keys().chain(self.jumps.keys()).copied().collect();
        for id in ids {
            let (deaths, npc) = self.kills.get(&id).copied().unwrap_or_default();
            let jumps = self.jumps.get(&id).copied().unwrap_or_default();
            if deaths + npc + jumps == 0 {
                continue;
            }
            if let Some(s) = map.by_id(id).filter(|s| s.space == Space::K) {
                k.insert(s.name.clone(), KStats { deaths, jumps, npc });
            }
        }
        let mut j = BTreeMap::new();
        for id in &self.wanted {
            let (Some(times), Some(s)) = (self.zkill.get(id), map.by_id(*id)) else { continue };
            let since = |ms: i64| times.iter().filter(|&&t| t > now - ms && t <= now + MINUTE).count() as u32;
            j.insert(s.name.clone(), JKills { h6: since(SIX_HOURS), h1: since(HOUR) });
        }
        LiveView { k, j }
    }
}

/// Kill times from a zKillboard kills list (None if it is not one).
fn zkill_times(body: &str) -> Option<Vec<i64>> {
    #[derive(Deserialize)]
    struct Kill {
        killmail_time: Option<String>,
    }
    let list: Vec<Kill> = serde_json::from_str(body).ok()?;
    Some(list.iter().filter_map(|k| k.killmail_time.as_deref().and_then(iso_time)).collect())
}

/// `max-age=3600` in a Cache-Control header, in seconds.
fn max_age(cache_control: &str) -> Option<i64> {
    cache_control.split(',').find_map(|p| p.trim().strip_prefix("max-age=")?.trim().parse().ok())
}

/// Days from 1970-01-01 to a date (proleptic Gregorian).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    ((days(y, mo, d) * 24 + h) * 60 + mi) * 60_000 + s * 1000
}

/// "2026-12-10T17:51:06Z" → ms since 1970.
fn iso_time(s: &str) -> Option<i64> {
    let s = s.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let d: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i64> = time.split(':').map(|x| x.split('.').next()?.parse().ok()).collect::<Option<_>>()?;
    (d.len() == 3 && t.len() == 3).then(|| ms(d[0], d[1], d[2], t[0], t[1], t[2]))
}

/// "Thu, 10 Dec 2026 18:56:37 GMT" → ms since 1970.
pub fn http_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let [_, d, mon, y, time, "GMT"] = parts.as_slice() else { return None };
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = MONTHS.iter().position(|x| x == mon)? as i64 + 1;
    let t: Vec<i64> = time.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let (y, d) = (y.parse().ok()?, d.parse().ok()?);
    (t.len() == 3).then(|| ms(y, m, d, t[0], t[1], t[2]))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Asks one request and gathers its answer (status 0 when there is no answer; `None` when
/// Online features are off).
fn fetch(client: &Client, job: Job, etag: Option<&str>) -> Option<Answer> {
    let mut req = client.get(job.url());
    if let Some(tag) = etag {
        req = req.header("If-None-Match", tag);
    }
    let r = match req.send(Why::Background) {
        Ok(r) => r,
        // Off, or a service asked Vigil to wait: nothing to take in, asked again later.
        Err(NoAnswer::Off | NoAnswer::Busy) => return None,
        Err(NoAnswer::Failed) => return Some(Answer::default()),
    };
    Some(Answer { status: r.status, expires: r.header("expires"), cache_control: r.header("cache-control"), etag: r.header("etag"), body: r.body })
}

/// Runs the requests on their own thread for the life of the app, and sends the numbers to
/// the travel window when they change (and each minute, as kills age).
pub fn run(live: Arc<Mutex<Live>>, app: AppHandle) {
    std::thread::Builder::new()
        .name("vigil-live".into())
        .spawn(move || {
            let Some(client) = Client::new() else { return };
            let mut sent = 0;
            loop {
                let now = now_ms();
                let free = |j: Job| if j.zkill() { limits::zkill_wait(ZKILL_GAP) == 0 } else { limits::esi_wait(&j.url()) == 0 };
                let job = live.lock().ok().filter(|_| online::on()).and_then(|l| l.next_job(now, free).map(|j| (j, l.etag(j).map(str::to_owned))));
                if let Some((job, etag)) = job {
                    let answer = fetch(&client, job, etag.as_deref());
                    #[cfg(debug_assertions)]
                    eprintln!("live: {job:?} -> {:?}", answer.as_ref().map(|a| (a.status, a.body.len())));
                    // Checked again with the lock held: nothing comes back after `forget`.
                    if let (Some(answer), Ok(mut l)) = (answer, live.lock()) {
                        if online::on() {
                            l.apply(job, now_ms(), &answer);
                        }
                    }
                }
                let now = now_ms();
                let view = live.lock().ok().and_then(|mut l| {
                    (l.changed || now - sent >= MINUTE).then(|| {
                        l.changed = false;
                        l.view(Map::get(), now)
                    })
                });
                if let Some(view) = view {
                    sent = now;
                    let _ = app.emit_to("travel", "vigil-live", &view);
                    let _ = app.emit_to("context", "vigil-live", &view);
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })
        .expect("start the live thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_796_151_600_000; // 2026-12-01 19:00:00 UTC

    fn answer(status: u16, body: &str) -> Answer {
        Answer { status, body: body.into(), ..Answer::default() }
    }

    fn all(_: Job) -> bool {
        true
    }

    const KILLS_HERE: &str = r#"[{"killmail_id": 5, "killmail_time": "2026-12-01T18:50:00Z",
            "attackers": [{"character_id": 90000001, "corporation_id": 98000001}], "victim": {"ship_type_id": 670}, "zkb": {"npc": false}}]"#;

    #[test]
    fn threat_jobs_here_first_then_corporations_then_paths() {
        let mut l = Live::default();
        // ESI's numbers out of the way.
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        l.want([31000005]);
        l.want_here([30000142]);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
        assert_eq!(l.next_job(T0, all), Some(Job::ZkillHere(30000142)), "where the pilot is, before paths");
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, KILLS_HERE));
        assert!(matches!(l.here_kills(30000142), threat::Kills::List(k) if k.len() == 1));

        l.want_groups([98000001], [99000001]);
        let esi_only = |j: Job| !j.zkill();
        assert_eq!(l.next_job(T0 + 1000, esi_only), Some(Job::EsiCorp(98000001)), "ESI names do not wait for zKillboard");
        l.apply(Job::EsiCorp(98000001), T0 + 1000, &answer(200, r#"{"name": "Test Corp One", "ticker": "TC1", "member_count": 5}"#));
        assert_eq!(l.next_job(T0 + 1000, esi_only), Some(Job::EsiAlliance(99000001)));
        l.apply(Job::EsiAlliance(99000001), T0 + 1000, &answer(404, ""));
        assert_eq!(l.next_job(T0 + 1000, esi_only), None, "zKillboard's turn has not come");
        assert_eq!(l.next_job(T0 + 2000, all), Some(Job::ZkillCorp(98000001)));
        l.apply(Job::ZkillCorp(98000001), T0 + 2000, &answer(200, r#"{"shipsDestroyed": 120, "dangerRatio": 80}"#));
        let g = l.group(98000001);
        assert_eq!((g.ticker.as_deref(), g.kills, g.danger), (Some("TC1"), Some(120), Some(80)));
        assert_eq!(l.next_job(T0 + 4000, all), Some(Job::Zkill(31000005)), "then the J-space paths");
        l.apply(Job::Zkill(31000005), T0 + 4000, &answer(200, "[]"));

        // Kept for zKillboard's hour (its CDN answers the same until then), not asked every 5 min.
        assert_eq!(l.next_job(T0 + 5 * MINUTE, all), None);
        assert_eq!(l.next_job(T0 + HOUR, |j| j.zkill()), Some(Job::ZkillHere(30000142)));
        // A failure keeps the last list and is asked again after 5 minutes.
        l.apply(Job::ZkillHere(30000142), T0 + HOUR, &answer(0, ""));
        assert!(matches!(l.here_kills(30000142), threat::Kills::List(_)));
        assert_eq!(l.here[&30000142].next, T0 + HOUR + RETRY);
        // Leaving the system forgets it.
        l.want_here([]);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
    }

    /// zKillboard's live feed adds to the hourly list: one entry per killmail, old ones dropped.
    #[test]
    fn live_kills_join_zkillboards_list_once() {
        let kill = |id: u64, time: i64| threat::Kill {
            id,
            time,
            victim_ship: Some(670),
            attackers: vec![threat::Attacker { character: Some(90000001), corp: Some(98000001), alliance: None }],
            npc: false,
            location: None,
        };
        let mut l = Live::default();
        l.want_here([30000142]);
        assert!(!l.add_live_kill(30000144, kill(7, T0), T0), "not where a character is: dropped");
        assert!(l.add_live_kill(30000142, kill(6, T0 - 5 * MINUTE), T0));
        let threat::Kills::List(k) = l.here_kills(30000142) else { panic!("a live kill shows before zKillboard answers") };
        assert_eq!(k.len(), 1);
        // zKillboard's hour arrives with the same killmail 5 and another one.
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, KILLS_HERE));
        let threat::Kills::List(k) = l.here_kills(30000142) else { panic!() };
        assert_eq!(k.iter().map(|k| k.id).collect::<Vec<_>>(), [6, 5], "zKillboard's kill 5 plus the live kill 6");
        l.add_live_kill(30000142, kill(5, T0 - 10 * MINUTE), T0);
        let threat::Kills::List(k) = l.here_kills(30000142) else { panic!() };
        assert_eq!(k.len(), 2, "kill 5 from both sources counts once");
        // Two hours on, the live kill has aged out.
        l.add_live_kill(30000142, kill(8, T0 + 2 * HOUR), T0 + 2 * HOUR);
        let threat::Kills::List(k) = l.here_kills(30000142) else { panic!() };
        assert!(!k.iter().any(|k| k.id == 6));
        // Leaving the system forgets them.
        l.want_here([]);
        l.want_here([30000142]);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
    }

    #[test]
    fn zkillboard_answers_are_kept_for_their_max_age() {
        let mut l = Live::default();
        l.want_here([30000142]);
        l.want_route([30000144]);
        let mut a = answer(200, KILLS_HERE);
        a.cache_control = Some("public, max-age=1800".into());
        l.apply(Job::ZkillHere(30000142), T0, &a);
        assert_eq!(l.here[&30000142].next, T0 + 30 * MINUTE, "max-age");
        a.cache_control = Some("public, max-age=60".into());
        l.apply(Job::ZkillRoute(30000144), T0, &a);
        assert_eq!(l.route[&30000144].next, T0 + ZKILL_MIN, "never less than 10 minutes");
        a.cache_control = None;
        l.apply(Job::ZkillHere(30000142), T0, &a);
        assert_eq!(l.here[&30000142].next, T0 + HOUR, "1 hour when absent");
        l.want_groups([98000001], []);
        l.apply(Job::ZkillCorp(98000001), T0, &Answer { cache_control: Some("max-age=3600".into()), ..answer(200, r#"{"shipsDestroyed": 1}"#) });
        assert_eq!(l.stats_next[&98000001], T0 + HOUR);
    }

    #[test]
    fn a_zkillboard_error_or_429_is_not_taken_as_an_answer() {
        let mut l = Live::default();
        l.want_here([30000142]);
        l.want_groups([98000001], []);
        // 200 with an error field: a failure.
        l.apply(Job::ZkillCorp(98000001), T0, &answer(200, r#"{"error": "Invalid request"}"#));
        assert_eq!((l.group(98000001).kills, l.stats_next[&98000001]), (None, T0 + RETRY));
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, r#"{"error": "Invalid request"}"#));
        assert!(matches!(l.here_kills(30000142), threat::Kills::Failed));
        // 429: nothing taken in; asked again once the shared pause (limits.rs) lets it go.
        let mut l = Live::default();
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        l.want_here([30000142]);
        l.apply(Job::ZkillHere(30000142), T0, &answer(429, ""));
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting), "still waiting, not failed");
        assert_eq!(l.next_job(T0, |j| !j.zkill()), None, "paused");
        assert_eq!(l.next_job(T0 + 60_000, all), Some(Job::ZkillHere(30000142)));
    }

    #[test]
    fn switching_off_forgets_the_numbers() {
        let mut l = Live::default();
        l.want([31000005]);
        l.want_here([30000142]);
        l.apply(Job::EsiKills, T0, &answer(200, r#"[{"system_id":30000142,"ship_kills":3,"pod_kills":1,"npc_kills":40}]"#));
        l.apply(Job::EsiJumps, T0, &answer(200, r#"[{"system_id":30000142,"ship_jumps":9}]"#));
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, "[]"));
        assert!(!l.view(Map::get(), T0).k.is_empty());

        l.changed = false;
        l.forget();
        assert_eq!(l.view(Map::get(), T0), LiveView::default());
        assert!(l.changed && l.ship_kills(30000142) == 0);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
        // On again: all of it is asked again.
        assert_eq!(l.next_job(T0 + 4000, all), Some(Job::EsiKills));
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        assert_eq!(l.next_job(T0 + 4000, all), Some(Job::ZkillHere(30000142)));
    }

    #[test]
    fn dates_are_read() {
        assert_eq!(iso_time("2026-12-01T19:00:00Z"), Some(T0));
        assert_eq!(iso_time("2026-12-01T19:00:05.5Z"), Some(T0 + 5000));
        assert_eq!(http_date("Tue, 01 Dec 2026 19:00:00 GMT"), Some(T0));
        assert_eq!(http_date("Sun, 01 Mar 2026 00:00:00 GMT"), Some(ms(2026, 3, 1, 0, 0, 0)));
        assert_eq!(ms(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(ms(2000, 3, 1, 0, 0, 0), 951_868_800_000);
        assert_eq!(http_date("yesterday"), None);
        assert_eq!(max_age("public, max-age=3600"), Some(3600));
        assert_eq!(max_age("public"), None);
    }

    #[test]
    fn esi_is_asked_first_then_only_after_it_expires() {
        let mut l = Live::default();
        assert_eq!(l.next_job(T0, all), Some(Job::EsiKills));
        let mut a = answer(200, r#"[{"system_id":30000142,"ship_kills":3,"pod_kills":1,"npc_kills":40},{"system_id":30000144,"npc_kills":2,"ship_kills":0,"pod_kills":0}]"#);
        a.expires = Some("Tue, 01 Dec 2026 19:40:00 GMT".into());
        a.etag = Some("\"abc\"".into());
        l.apply(Job::EsiKills, T0, &a);
        assert_eq!(l.next_job(T0, all), Some(Job::EsiJumps));
        l.apply(Job::EsiJumps, T0, &answer(200, r#"[{"system_id":30000142,"ship_jumps":250}]"#));
        assert_eq!(l.next_job(T0 + 1000, all), None, "nothing due, no J-space systems wanted");
        assert_eq!(l.next_job(T0 + 40 * MINUTE, all), Some(Job::EsiKills), "at Expires");
        assert_eq!(l.etag(Job::EsiKills), Some("\"abc\""));

        let v = l.view(Map::get(), T0);
        assert_eq!(v.k["Jita"], KStats { deaths: 4, jumps: 250, npc: 40 });
        assert_eq!(v.k["Perimeter"], KStats { deaths: 0, jumps: 0, npc: 2 });
        assert!(l.changed);

        // 304: same numbers, asked again at the new Expires.
        let mut same = answer(304, "");
        same.expires = Some("Tue, 01 Dec 2026 20:40:00 GMT".into());
        l.apply(Job::EsiKills, T0 + 40 * MINUTE, &same);
        assert_eq!(l.esi_kills.next, T0 + 100 * MINUTE);
        assert_eq!(l.view(Map::get(), T0).k["Jita"].deaths, 4);
    }

    #[test]
    fn esi_names_follow_expires_and_send_the_etag_back() {
        let mut l = Live::default();
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        l.want_groups([98000001], []);
        assert_eq!(l.etag(Job::EsiCorp(98000001)), None, "nothing known yet");
        let mut a = answer(200, r#"{"name": "Test Corp One", "ticker": "TC1"}"#);
        a.expires = Some("Tue, 01 Dec 2026 19:20:00 GMT".into());
        a.etag = Some("W/\"n1\"".into());
        l.apply(Job::EsiCorp(98000001), T0, &a);
        assert_eq!(l.next_job(T0 + 19 * MINUTE, |j| !j.zkill()), None);
        assert_eq!(l.next_job(T0 + 20 * MINUTE, |j| !j.zkill()), Some(Job::EsiCorp(98000001)), "at Expires, not a fixed hour");
        assert_eq!(l.etag(Job::EsiCorp(98000001)), Some("W/\"n1\""));
        let mut same = answer(304, "");
        same.expires = Some("Tue, 01 Dec 2026 20:20:00 GMT".into());
        l.apply(Job::EsiCorp(98000001), T0 + 20 * MINUTE, &same);
        assert_eq!(l.group(98000001).ticker.as_deref(), Some("TC1"), "304 keeps it");
        assert_eq!(l.names_next[&98000001], T0 + 80 * MINUTE);
        l.apply(Job::EsiCorp(98000001), T0 + 80 * MINUTE, &answer(0, ""));
        assert_eq!(l.names_next[&98000001], T0 + 80 * MINUTE + RETRY);
    }

    #[test]
    fn a_failure_waits_and_a_paused_service_is_skipped() {
        let mut l = Live::default();
        l.apply(Job::EsiKills, T0, &answer(0, ""));
        assert_eq!(l.esi_kills.next, T0 + RETRY);
        l.apply(Job::EsiKills, T0, &answer(200, "<html>not json</html>"));
        assert_eq!(l.esi_kills.next, T0 + RETRY, "a bad body counts as a failure");
        // ESI paused (limits.rs): zKillboard still goes.
        l.want_here([30000142]);
        assert_eq!(l.next_job(T0, |j| j.zkill()), Some(Job::ZkillHere(30000142)));
        assert_eq!(l.next_job(T0, |_| false), None);
    }

    #[test]
    fn zkillboard_one_system_at_a_time_kept_for_max_age() {
        let mut l = Live::default();
        let done = Answer { status: 304, expires: Some("Wed, 02 Dec 2026 19:00:00 GMT".into()), ..Answer::default() };
        l.apply(Job::EsiKills, T0, &done);
        l.apply(Job::EsiJumps, T0, &done);
        let (a, b) = (31000012, 31000005); // J134914 and another wormhole system
        l.want([a, b]);
        assert_eq!(l.next_job(T0, all), Some(Job::Zkill(b)), "lowest ID first when none asked yet");
        let mut kills = answer(
            200,
            r#"[{"killmail_id":1,"killmail_time":"2026-12-01T18:30:00Z"},{"killmail_id":2,"killmail_time":"2026-12-01T15:00:00Z"},{"killmail_id":3,"killmail_time":"2026-12-01T12:00:00Z"}]"#,
        );
        kills.cache_control = Some("public, max-age=3600".into());
        l.apply(Job::Zkill(b), T0, &kills);
        assert_eq!(l.next_job(T0 + 500, |j| !j.zkill()), None, "spaced out by the shared queue");
        assert_eq!(l.next_job(T0 + ZKILL_GAP, all), Some(Job::Zkill(a)));
        l.apply(Job::Zkill(a), T0 + ZKILL_GAP, &answer(200, "[]"));
        assert_eq!(l.next_job(T0 + 10 * MINUTE, all), None, "both kept");
        assert_eq!(l.next_job(T0 + HOUR, all), Some(Job::Zkill(b)), "after max-age");

        let name_b = Map::get().by_id(b).unwrap().name.clone();
        let v = l.view(Map::get(), T0);
        assert_eq!(v.j[&name_b], JKills { h6: 2, h1: 1 }, "the 12:00 kill is older than 6 h");
        assert_eq!(v.j["J134914"], JKills { h6: 0, h1: 0 });
        assert_eq!(l.view(Map::get(), T0 + 2 * HOUR).j[&name_b], JKills { h6: 1, h1: 0 }, "kills age out");

        // A system no longer on a path is not shown or asked for.
        l.want([a]);
        assert!(!l.view(Map::get(), T0).j.contains_key(&name_b));
    }

    #[test]
    fn user_agent_names_the_app_and_a_contact() {
        assert!(online::USER_AGENT.starts_with(&format!("Vigil/{} ", env!("CARGO_PKG_VERSION"))));
        assert!(online::USER_AGENT.contains("https://github.com/vigil-eve"));
        assert_eq!(zkill_url(31000012), "https://zkillboard.com/api/kills/solarSystemID/31000012/pastSeconds/21600/");
    }
}
