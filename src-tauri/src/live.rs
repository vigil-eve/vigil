//! Live numbers for the travel window, from public sources (no sign-in):
//! - ESI: ship, pod and NPC kills and jumps in the last hour, for every system (one request
//!   each, asked again only after the `Expires` time ESI gives, with its ETag).
//! - zKillboard: kills in the last 6 hours for each J-space system on a path (one request per
//!   system, kept for the `max-age` zKillboard gives, one request at a time and spaced out).
//!
//! - Threat level (milestone 4 step 1): for each system where one of the pilot's characters
//!   is, zKillboard's kills of the last 2 hours (full killmails), every 5 minutes; for the
//!   top attacking corporations, zKillboard corporation stats and ESI names and tickers,
//!   kept 1 hour. All zKillboard requests share one queue, one at a time, spaced out.
//!
//! `Live` holds the counts and the schedule and is plain data (tested without a network);
//! `run` is the thread that asks and sends the counts to the travel window.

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
    pub retry_after: Option<String>,
    pub error_limit_remain: Option<String>,
    pub error_limit_reset: Option<String>,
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
    /// ESI's error limit is nearly used up: ask nothing until then.
    esi_pause: i64,
    /// Kill times (ms) per J-space system, from zKillboard's last answer.
    zkill: HashMap<u32, Vec<i64>>,
    /// When each J-space system may be asked again.
    zkill_next: HashMap<u32, i64>,
    zkill_pause: i64,
    zkill_last: i64,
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
    /// Something new arrived since the last view.
    pub changed: bool,
}

/// Least time between two zKillboard requests.
const ZKILL_GAP: i64 = 2000;
/// Shortest wait before asking again, whatever the answer says.
const ESI_MIN: i64 = MINUTE;
const ZKILL_MIN: i64 = 10 * MINUTE;
/// After a failure.
const RETRY: i64 = 5 * MINUTE;
/// How often a system the pilot is in is asked again.
const HERE_EVERY: i64 = 5 * MINUTE;

impl Live {
    /// The Online features switch changed: every number is forgotten, and asked again once it
    /// is on. The waits ESI and zKillboard asked for still hold.
    pub fn forget(&mut self) {
        let empty = |list: &BTreeMap<u32, Here>| list.keys().map(|&id| (id, Here::default())).collect();
        *self = Live {
            esi_pause: self.esi_pause,
            zkill_pause: self.zkill_pause,
            zkill_last: self.zkill_last,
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

    /// A system's kills of the last 2 hours, for the threat level.
    pub fn here_kills(&self, id: u32) -> threat::Kills<'_> {
        match self.here.get(&id) {
            Some(Here { kills: Some(k), .. }) => threat::Kills::List(k),
            Some(Here { failed: true, .. }) => threat::Kills::Failed,
            _ => threat::Kills::Waiting,
        }
    }

    /// The systems the pilot's characters are in.
    pub fn here_ids(&self) -> Vec<u32> {
        self.here.keys().copied().collect()
    }

    pub fn group(&self, id: u64) -> Group {
        self.groups.get(&id).cloned().unwrap_or_default()
    }

    /// The next request to make at `now`, if any is due.
    pub fn next_job(&self, now: i64) -> Option<Job> {
        if now >= self.esi_pause {
            if now >= self.esi_kills.next {
                return Some(Job::EsiKills);
            }
            if now >= self.esi_jumps.next {
                return Some(Job::EsiJumps);
            }
            let due = |id: &u64| self.names_next.get(id).is_none_or(|&t| now >= t);
            if let Some(&id) = self.corps.iter().find(|id| due(id)) {
                return Some(Job::EsiCorp(id));
            }
            if let Some(&id) = self.alliances.iter().find(|id| due(id)) {
                return Some(Job::EsiAlliance(id));
            }
        }
        if now < self.zkill_pause || now - self.zkill_last < ZKILL_GAP {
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
                if let (Some(remain), Some(reset)) = (num(&a.error_limit_remain), num(&a.error_limit_reset)) {
                    if remain < 20 {
                        self.esi_pause = now + reset * 1000;
                    }
                }
                let ok = a.status == 200 && self.esi_body(job, &a.body);
                let feed = if job == Job::EsiKills { &mut self.esi_kills } else { &mut self.esi_jumps };
                if ok || a.status == 304 {
                    let expires = a.expires.as_deref().and_then(http_date).unwrap_or(now + HOUR);
                    feed.next = expires.max(now + ESI_MIN);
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
            Job::ZkillHere(_) | Job::ZkillRoute(_) | Job::ZkillCorp(_) if a.status == 429 => {
                self.zkill_last = now;
                self.zkill_pause = now + num(&a.retry_after).unwrap_or(60) * 1000;
            }
            Job::ZkillHere(id) | Job::ZkillRoute(id) => {
                self.zkill_last = now;
                let list = if matches!(job, Job::ZkillHere(_)) { &mut self.here } else { &mut self.route };
                let Some(h) = list.get_mut(&id) else { return };
                match (a.status, threat::parse_zkill(&a.body)) {
                    (200, Some(kills)) => {
                        h.kills = Some(kills);
                        h.failed = false;
                        h.next = now + HERE_EVERY;
                    }
                    _ => {
                        h.failed = h.kills.is_none();
                        h.next = now + RETRY;
                    }
                }
                self.changed = true;
            }
            Job::ZkillCorp(id) => {
                self.zkill_last = now;
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Z {
                    #[serde(default)]
                    ships_destroyed: u32,
                    #[serde(default)]
                    danger_ratio: u32,
                }
                let ok = (a.status == 200).then(|| serde_json::from_str::<Z>(&a.body).ok()).flatten();
                if let Some(z) = &ok {
                    let g = self.groups.entry(id).or_default();
                    g.kills = Some(z.ships_destroyed);
                    g.danger = Some(z.danger_ratio);
                    self.changed = true;
                }
                self.stats_next.insert(id, now + if ok.is_some() { HOUR } else { RETRY });
            }
            Job::EsiCorp(id) | Job::EsiAlliance(id) => {
                if let (Some(remain), Some(reset)) = (num(&a.error_limit_remain), num(&a.error_limit_reset)) {
                    if remain < 20 {
                        self.esi_pause = now + reset * 1000;
                    }
                }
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
                self.names_next.insert(id, now + if ok.is_some() { HOUR } else { RETRY });
            }
            Job::Zkill(id) => {
                self.zkill_last = now;
                if a.status == 429 {
                    self.zkill_pause = now + num(&a.retry_after).unwrap_or(60) * 1000;
                    return;
                }
                match (a.status, zkill_times(&a.body)) {
                    (200, Some(times)) => {
                        let keep = a.cache_control.as_deref().and_then(max_age).map_or(HOUR, |s| s * 1000);
                        self.zkill_next.insert(id, now + keep.max(ZKILL_MIN));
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

fn num(s: &Option<String>) -> Option<i64> {
    s.as_deref()?.trim().parse().ok()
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
fn http_date(s: &str) -> Option<i64> {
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
        Err(NoAnswer::Off) => return None,
        Err(NoAnswer::Failed) => return Some(Answer::default()),
    };
    Some(Answer {
        status: r.status,
        expires: r.header("expires"),
        cache_control: r.header("cache-control"),
        etag: r.header("etag"),
        retry_after: r.header("retry-after"),
        error_limit_remain: r.header("x-esi-error-limit-remain"),
        error_limit_reset: r.header("x-esi-error-limit-reset"),
        body: r.body,
    })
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
                let job = live.lock().ok().filter(|_| online::on()).and_then(|l| l.next_job(now).map(|j| (j, l.etag(j).map(str::to_owned))));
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

    #[test]
    fn threat_jobs_here_first_then_corporations_then_paths() {
        let mut l = Live::default();
        // ESI's numbers out of the way.
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        l.want([31000005]);
        l.want_here([30000142]);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
        assert_eq!(l.next_job(T0), Some(Job::ZkillHere(30000142)), "where the pilot is, before paths");
        let body = r#"[{"killmail_id": 5, "killmail_time": "2026-12-01T18:50:00Z",
            "attackers": [{"character_id": 90000001, "corporation_id": 98000001}], "victim": {"ship_type_id": 670}, "zkb": {"npc": false}}]"#;
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, body));
        assert!(matches!(l.here_kills(30000142), threat::Kills::List(k) if k.len() == 1));
        assert_eq!(l.next_job(T0 + 1000), None, "2 s between zKillboard requests");

        l.want_groups([98000001], [99000001]);
        assert_eq!(l.next_job(T0 + 1000), Some(Job::EsiCorp(98000001)), "ESI names do not wait for zKillboard");
        l.apply(Job::EsiCorp(98000001), T0 + 1000, &answer(200, r#"{"name": "Test Corp One", "ticker": "TC1", "member_count": 5}"#));
        assert_eq!(l.next_job(T0 + 1000), Some(Job::EsiAlliance(99000001)));
        l.apply(Job::EsiAlliance(99000001), T0 + 1000, &answer(404, ""));
        assert_eq!(l.next_job(T0 + 2000), Some(Job::ZkillCorp(98000001)));
        l.apply(Job::ZkillCorp(98000001), T0 + 2000, &answer(200, r#"{"shipsDestroyed": 120, "dangerRatio": 80}"#));
        let g = l.group(98000001);
        assert_eq!((g.ticker.as_deref(), g.kills, g.danger), (Some("TC1"), Some(120), Some(80)));
        assert_eq!(l.next_job(T0 + 4000), Some(Job::Zkill(31000005)), "then the J-space paths");

        // Asked again after 5 minutes; a failure keeps the last list.
        assert_eq!(l.next_job(T0 + 5 * MINUTE), Some(Job::ZkillHere(30000142)));
        l.apply(Job::ZkillHere(30000142), T0 + 5 * MINUTE, &answer(0, ""));
        assert!(matches!(l.here_kills(30000142), threat::Kills::List(_)));
        // Leaving the system forgets it.
        l.want_here([]);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
    }

    #[test]
    fn switching_off_forgets_the_numbers_but_not_the_waits() {
        let mut l = Live::default();
        l.want([31000005]);
        l.want_here([30000142]);
        l.apply(Job::EsiKills, T0, &answer(200, r#"[{"system_id":30000142,"ship_kills":3,"pod_kills":1,"npc_kills":40}]"#));
        l.apply(Job::EsiJumps, T0, &answer(200, r#"[{"system_id":30000142,"ship_jumps":9}]"#));
        l.apply(Job::ZkillHere(30000142), T0, &answer(200, "[]"));
        l.apply(Job::Zkill(31000005), T0 + 3000, &Answer { retry_after: Some("60".into()), ..answer(429, "") });
        assert!(!l.view(Map::get(), T0).k.is_empty());

        l.changed = false;
        l.forget();
        assert_eq!(l.view(Map::get(), T0), LiveView::default());
        assert!(l.changed && l.ship_kills(30000142) == 0);
        assert!(matches!(l.here_kills(30000142), threat::Kills::Waiting));
        // On again: all of it is asked again, zKillboard only after the wait it asked for.
        assert_eq!(l.next_job(T0 + 4000), Some(Job::EsiKills));
        l.esi_kills.next = i64::MAX;
        l.esi_jumps.next = i64::MAX;
        assert_eq!(l.next_job(T0 + 6000), None);
        assert_eq!(l.next_job(T0 + 64_000), Some(Job::ZkillHere(30000142)));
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
        assert_eq!(l.next_job(T0), Some(Job::EsiKills));
        let mut a = answer(200, r#"[{"system_id":30000142,"ship_kills":3,"pod_kills":1,"npc_kills":40},{"system_id":30000144,"npc_kills":2,"ship_kills":0,"pod_kills":0}]"#);
        a.expires = Some("Tue, 01 Dec 2026 19:40:00 GMT".into());
        a.etag = Some("\"abc\"".into());
        l.apply(Job::EsiKills, T0, &a);
        assert_eq!(l.next_job(T0), Some(Job::EsiJumps));
        l.apply(Job::EsiJumps, T0, &answer(200, r#"[{"system_id":30000142,"ship_jumps":250}]"#));
        assert_eq!(l.next_job(T0 + 1000), None, "nothing due, no J-space systems wanted");
        assert_eq!(l.next_job(T0 + 40 * MINUTE), Some(Job::EsiKills), "at Expires");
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
    fn failures_wait_and_the_error_limit_pauses_esi() {
        let mut l = Live::default();
        l.apply(Job::EsiKills, T0, &answer(0, ""));
        assert_eq!(l.esi_kills.next, T0 + RETRY);
        l.apply(Job::EsiKills, T0, &answer(200, "<html>not json</html>"));
        assert_eq!(l.esi_kills.next, T0 + RETRY, "a bad body counts as a failure");
        let mut low = answer(502, "");
        low.error_limit_remain = Some("5".into());
        low.error_limit_reset = Some("30".into());
        l.apply(Job::EsiJumps, T0, &low);
        assert_eq!(l.esi_pause, T0 + 30_000);
        assert_eq!(l.next_job(T0 + 10_000), None, "paused by the error limit");
        assert_eq!(l.next_job(T0 + RETRY), Some(Job::EsiKills), "then retried");
    }

    #[test]
    fn zkillboard_one_system_at_a_time_kept_for_max_age() {
        let mut l = Live::default();
        let done = Answer { status: 304, expires: Some("Wed, 02 Dec 2026 19:00:00 GMT".into()), ..Answer::default() };
        l.apply(Job::EsiKills, T0, &done);
        l.apply(Job::EsiJumps, T0, &done);
        let (a, b) = (31000012, 31000005); // J134914 and another wormhole system
        l.want([a, b]);
        assert_eq!(l.next_job(T0), Some(Job::Zkill(b)), "lowest ID first when none asked yet");
        let mut kills = answer(
            200,
            r#"[{"killmail_id":1,"killmail_time":"2026-12-01T18:30:00Z"},{"killmail_id":2,"killmail_time":"2026-12-01T15:00:00Z"},{"killmail_id":3,"killmail_time":"2026-12-01T12:00:00Z"}]"#,
        );
        kills.cache_control = Some("public, max-age=3600".into());
        l.apply(Job::Zkill(b), T0, &kills);
        assert_eq!(l.next_job(T0 + 500), None, "spaced out");
        assert_eq!(l.next_job(T0 + ZKILL_GAP), Some(Job::Zkill(a)));
        l.apply(Job::Zkill(a), T0 + ZKILL_GAP, &answer(200, "[]"));
        assert_eq!(l.next_job(T0 + 10 * MINUTE), None, "both kept");
        assert_eq!(l.next_job(T0 + HOUR), Some(Job::Zkill(b)), "after max-age");

        let name_b = Map::get().by_id(b).unwrap().name.clone();
        let v = l.view(Map::get(), T0);
        assert_eq!(v.j[&name_b], JKills { h6: 2, h1: 1 }, "the 12:00 kill is older than 6 h");
        assert_eq!(v.j["J134914"], JKills { h6: 0, h1: 0 });
        assert_eq!(l.view(Map::get(), T0 + 2 * HOUR).j[&name_b], JKills { h6: 1, h1: 0 }, "kills age out");

        // A system no longer on a path is not shown or asked for.
        l.want([a]);
        assert!(!l.view(Map::get(), T0).j.contains_key(&name_b));

        // 429: wait as told.
        let mut slow = answer(429, "");
        slow.retry_after = Some("120".into());
        l.apply(Job::Zkill(a), T0 + 2 * HOUR, &slow);
        assert_eq!(l.next_job(T0 + 2 * HOUR + 60_000), None);
        assert_eq!(l.next_job(T0 + 2 * HOUR + 120_000), Some(Job::Zkill(a)));
    }

    #[test]
    fn user_agent_names_the_app_and_a_contact() {
        assert!(online::USER_AGENT.starts_with(&format!("Vigil/{} ", env!("CARGO_PKG_VERSION"))));
        assert!(online::USER_AGENT.contains("https://github.com/vigil-eve"));
        assert_eq!(zkill_url(31000012), "https://zkillboard.com/api/kills/solarSystemID/31000012/pastSeconds/21600/");
    }
}
