//! LOCAL: who is in a copied Local list. Names are looked up through public ESI (no login)
//! and zKillboard, as the owner approved (2026-12-10):
//! - ESI /universe/ids/ (names to IDs), /characters/affiliation/ (corporation and alliance),
//!   /universe/names/ (their names), /corporations/{id}/ and /alliances/{id}/ (tickers);
//! - zKillboard /api/stats/characterID/{id}/ for the first 100 pilots, one at a time through
//!   Vigil's shared zKillboard queue (limits.rs), 0.5 s apart. While zKillboard has asked Vigil to
//!   wait (429), the pilots stay "Waiting" and the lookup waits with them.
//!
//! Answers are kept in memory only, nothing is written to disk: zKillboard stats for their
//! `max-age` (1 hour when absent, at least 10 minutes), tickers until ESI's `Expires` (asked
//! again with the ETag), names, IDs and affiliations 10 minutes. The pilot's own characters
//! are never looked up on zKillboard. "Dangerous" follows Haruspex (MIT, see
//! THIRD_PARTY_NOTICES.md): danger ratio of at least 50% and at least 10 kills.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::online::{self, Client, NoAnswer, Why};

const ESI: &str = "https://esi.evetech.net";
const ZKILL: &str = "https://zkillboard.com/api/stats/characterID";
/// Names, IDs and affiliations are kept this long.
const KEEP: i64 = 10 * 60 * 1000;
const HOUR: i64 = 60 * 60 * 1000;
/// zKillboard answers: kept for their max-age, at least this long.
const ZKILL_MIN: i64 = 10 * 60 * 1000;
/// zKillboard stats for at most this many pilots of one copy.
pub const STATS_FOR: usize = 100;
/// Least time between two zKillboard requests for a Local copy (owner, 2026-12-20: 0.5 s, down
/// from 1 s; a 100-pilot Local fills in in a little over a minute). The travel window's own
/// requests keep 2 s.
pub const ZKILL_GAP: i64 = 500;

// ---- what the window gets ------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Org {
    pub id: u64,
    pub name: Option<String>,
    pub ticker: Option<String>,
    /// An NPC corporation (starter and faction corps).
    pub npc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stats {
    pub kills: u32,
    pub losses: u32,
    /// zKillboard's danger ratio, 0-100.
    pub danger: u32,
    /// Danger ratio of at least 50% and at least 10 kills (Haruspex's rule).
    pub dangerous: bool,
}

impl Stats {
    fn new(kills: u32, losses: u32, danger: u32) -> Stats {
        Stats { kills, losses, danger, dangerous: danger >= 50 && kills >= 10 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StatsState {
    /// Still to ask.
    Waiting,
    Done,
    /// Not asked: one of the pilot's own characters, or past the first 100, or no ID.
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pilot {
    pub name: String,
    pub id: Option<u64>,
    pub own: bool,
    pub corp: Option<Org>,
    pub alliance: Option<Org>,
    pub stats: Option<Stats>,
    pub state: StatsState,
    /// A known wormhole group (wh_groups.rs): set when the view is sent to the window.
    pub wh: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LocalView {
    /// The copy it is for: who copied, and when (ms).
    pub character: String,
    pub at: i64,
    pub pilots: Vec<Pilot>,
    /// Still asking.
    pub busy: bool,
    pub esi_failed: bool,
    pub zkill_failed: bool,
    /// Online features are off: nothing was looked up.
    pub offline: bool,
    /// How many pilots get zKillboard stats (at most STATS_FOR, own characters left out).
    pub stats_for: usize,
}

// ---- requests ------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Req {
    pub url: String,
    /// JSON body: a POST; none: a GET.
    pub body: Option<String>,
    /// The ETag to send back (If-None-Match).
    pub etag: Option<String>,
}

impl Req {
    fn get(url: String) -> Req {
        Req { url, body: None, etag: None }
    }

    fn post(url: String, body: Option<String>) -> Req {
        Req { url, body, etag: None }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Resp {
    /// 0 when there was no answer.
    pub status: u16,
    pub body: String,
    /// Not sent: the service asked Vigil to wait (limits.rs).
    pub busy: bool,
    pub expires: Option<String>,
    pub etag: Option<String>,
    pub cache_control: Option<String>,
}

pub trait Http: Sync {
    fn send(&self, req: &Req) -> Resp;
    /// Waits a little while zKillboard has asked Vigil to wait.
    fn pause(&self) {}
}

struct Web(Client);

impl Http for Web {
    fn send(&self, req: &Req) -> Resp {
        let mut r = match &req.body {
            Some(body) => self.0.post(&req.url).header("Content-Type", "application/json").body(body.clone()),
            None => self.0.get(&req.url),
        };
        if let Some(tag) = &req.etag {
            r = r.header("If-None-Match", tag);
        }
        match r.spaced(ZKILL_GAP).send(Why::Background) {
            Ok(r) => Resp {
                status: r.status,
                busy: false,
                expires: r.header("expires"),
                etag: r.header("etag"),
                cache_control: r.header("cache-control"),
                body: r.body,
            },
            Err(NoAnswer::Busy) => Resp { busy: true, ..Resp::default() },
            Err(_) => Resp::default(),
        }
    }

    fn pause(&self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---- what is known, each with the time it goes stale (ms) ----------------------------------------

#[derive(Default)]
pub struct Book {
    ids: HashMap<String, (Option<u64>, i64)>,
    affiliation: HashMap<u64, ((u64, Option<u64>), i64)>,
    orgs: HashMap<u64, (Org, i64)>,
    /// ESI's ETag for each ticker answer.
    org_etags: HashMap<u64, String>,
    stats: HashMap<u64, (Stats, i64)>,
}

fn fresh<T>(entry: Option<&(T, i64)>, now: i64) -> Option<&T> {
    entry.filter(|(_, until)| now < *until).map(|(v, _)| v)
}

/// `max-age=3600` in a Cache-Control header, in ms.
fn max_age(cache_control: Option<&str>) -> Option<i64> {
    cache_control?.split(',').find_map(|p| p.trim().strip_prefix("max-age=")?.trim().parse::<i64>().ok()).map(|s| s * 1000)
}

/// zKillboard: kept for its max-age, 1 hour when absent, at least 10 minutes.
fn zkill_until(r: &Resp, now: i64) -> i64 {
    now + max_age(r.cache_control.as_deref()).unwrap_or(HOUR).max(ZKILL_MIN)
}

/// ESI: kept until Expires, 1 hour when absent, at least a minute.
fn esi_until(r: &Resp, now: i64) -> i64 {
    r.expires.as_deref().and_then(crate::live::http_date).unwrap_or(now + HOUR).max(now + 60_000)
}

fn npc_corp(id: u64) -> bool {
    (1_000_000..2_000_000).contains(&id)
}

impl Book {
    fn org(&self, id: u64, now: i64) -> Org {
        fresh(self.orgs.get(&id), now).cloned().unwrap_or(Org { id, name: None, ticker: None, npc: npc_corp(id) })
    }

    /// What is known of an organisation, stale or not (to be filled in again).
    fn known(&self, id: u64) -> Org {
        self.orgs.get(&id).map(|(o, _)| o.clone()).unwrap_or(Org { id, name: None, ticker: None, npc: npc_corp(id) })
    }
}

/// One Local copy to look up.
#[derive(Debug, Clone)]
pub struct Job {
    pub character: String,
    pub at: i64,
    pub pilots: Vec<String>,
    /// The pilot's own characters (never looked up on zKillboard).
    pub own: HashSet<String>,
}

fn view(job: &Job, book: &Book, state: &HashMap<u64, StatsState>, now: i64) -> LocalView {
    let mut stats_for = 0;
    let pilots = job
        .pilots
        .iter()
        .map(|name| {
            let id = fresh(book.ids.get(name), now).copied().flatten();
            let aff = id.and_then(|id| fresh(book.affiliation.get(&id), now).copied());
            let stats = id.and_then(|id| fresh(book.stats.get(&id), now).copied());
            let state = match (id, stats) {
                (_, Some(_)) => StatsState::Done,
                (Some(id), None) => state.get(&id).copied().unwrap_or(StatsState::Skipped),
                (None, None) => StatsState::Skipped,
            };
            if state != StatsState::Skipped {
                stats_for += 1;
            }
            Pilot {
                name: name.clone(),
                id,
                own: job.own.contains(name),
                corp: aff.map(|(c, _)| book.org(c, now)),
                alliance: aff.and_then(|(_, a)| a).map(|a| book.org(a, now)),
                stats,
                state,
                wh: false,
            }
        })
        .collect();
    LocalView { character: job.character.clone(), at: job.at, pilots, busy: true, esi_failed: false, zkill_failed: false, offline: false, stats_for }
}

/// Online features off: the names of the copy and which are the pilot's own, nothing more.
fn offline_view(job: &Job) -> LocalView {
    LocalView { busy: false, offline: true, ..view(job, &Book::default(), &HashMap::new(), 0) }
}

#[derive(Deserialize)]
struct Ids {
    #[serde(default)]
    characters: Vec<Named>,
}

#[derive(Deserialize)]
struct Named {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct Affiliation {
    character_id: u64,
    corporation_id: u64,
    alliance_id: Option<u64>,
}

#[derive(Deserialize)]
struct OrgInfo {
    name: String,
    ticker: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ZStats {
    #[serde(default)]
    ships_destroyed: u32,
    #[serde(default)]
    ships_lost: u32,
    #[serde(default)]
    danger_ratio: u32,
}

/// Reads zKillboard's answer; characters with no history come back without numbers.
fn zstats(body: &str) -> Option<Stats> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if !v.is_object() {
        return Some(Stats::new(0, 0, 0));
    }
    let z: ZStats = serde_json::from_value(v).ok()?;
    Some(Stats::new(z.ships_destroyed, z.ships_lost, z.danger_ratio))
}

/// zKillboard can answer 200 with `{"error": ...}`.
fn zkill_error(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| v.get("error").is_some())
}

fn json<T: Serialize>(v: &T) -> Option<String> {
    serde_json::to_string(v).ok()
}

/// Looks up one Local copy, sending the view each time it fills in more. `stop` is asked
/// between steps: a newer copy makes this one not worth finishing.
pub fn lookup(
    job: &Job,
    book: &Mutex<Book>,
    http: &dyn Http,
    now: &(dyn Fn() -> i64 + Sync),
    stop: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(&LocalView),
) -> LocalView {
    let lock = || book.lock().unwrap_or_else(|e| e.into_inner());
    let mut esi_failed = false;
    let mut zkill_failed = false;
    let mut state: HashMap<u64, StatsState> = HashMap::new();
    let mut send = |state: &HashMap<u64, StatsState>, busy: bool, esi_failed: bool, zkill_failed: bool| {
        let mut v = view(job, &lock(), state, now());
        v.busy = busy;
        v.esi_failed = esi_failed;
        v.zkill_failed = zkill_failed;
        emit(&v);
        v
    };
    send(&state, true, false, false);

    // 1. Names to IDs, 500 a request.
    let t = now();
    let unknown: Vec<String> = {
        let b = lock();
        let mut seen = HashSet::new();
        job.pilots.iter().filter(|n| fresh(b.ids.get(*n), t).is_none() && n.len() <= 100 && seen.insert(*n)).cloned().collect()
    };
    for chunk in unknown.chunks(500) {
        let r = http.send(&Req::post(format!("{ESI}/universe/ids/"), json(&chunk)));
        let mut b = lock();
        let found: HashMap<String, u64> = match (r.status == 200, serde_json::from_str::<Ids>(&r.body)) {
            (true, Ok(ids)) => ids.characters.into_iter().map(|c| (c.name, c.id)).collect(),
            // ESI answers 400 or 404 when none of the names is a character.
            _ if matches!(r.status, 400 | 404) => HashMap::new(),
            // Failed, or held back by ESI's limits.
            _ => {
                esi_failed = true;
                continue;
            }
        };
        for name in chunk {
            b.ids.insert(name.clone(), (found.get(name).copied(), now() + KEEP));
        }
    }
    send(&state, true, esi_failed, false);
    if stop() {
        return send(&state, false, esi_failed, false);
    }

    // 2. Corporation and alliance, 1000 a request.
    let t = now();
    let ids: Vec<u64> = {
        let b = lock();
        job.pilots.iter().filter_map(|n| fresh(b.ids.get(n), t).copied().flatten()).collect()
    };
    let need: Vec<u64> = {
        let b = lock();
        let mut seen = HashSet::new();
        ids.iter().copied().filter(|id| fresh(b.affiliation.get(id), t).is_none() && seen.insert(*id)).collect()
    };
    for chunk in need.chunks(1000) {
        let r = http.send(&Req::post(format!("{ESI}/characters/affiliation/"), json(&chunk)));
        let mut b = lock();
        match (r.status == 200, serde_json::from_str::<Vec<Affiliation>>(&r.body)) {
            (true, Ok(list)) => {
                for a in list {
                    b.affiliation.insert(a.character_id, ((a.corporation_id, a.alliance_id), now() + KEEP));
                }
            }
            _ => esi_failed = true,
        }
    }

    // 3. Their names, 1000 a request.
    let t = now();
    let shown: Vec<(u64, Option<u64>)> = {
        let b = lock();
        ids.iter().filter_map(|id| fresh(b.affiliation.get(id), t).copied()).collect()
    };
    let unnamed: Vec<u64> = {
        let b = lock();
        let mut seen = HashSet::new();
        shown
            .iter()
            .flat_map(|&(c, a)| std::iter::once(c).chain(a))
            .filter(|id| fresh(b.orgs.get(id), t).is_none() && seen.insert(*id))
            .collect()
    };
    for chunk in unnamed.chunks(1000) {
        let r = http.send(&Req::post(format!("{ESI}/universe/names/"), json(&chunk)));
        let mut b = lock();
        match (r.status == 200, serde_json::from_str::<Vec<Named>>(&r.body)) {
            (true, Ok(list)) => {
                for n in list {
                    let mut org = b.known(n.id);
                    org.name = Some(n.name);
                    // A ticker keeps ESI's Expires: it is asked again (with its ETag) below.
                    let until = if org.ticker.is_some() { b.orgs.get(&n.id).map_or(0, |(_, u)| *u) } else { now() + KEEP };
                    b.orgs.insert(n.id, (org, until));
                }
            }
            _ => esi_failed = true,
        }
    }
    send(&state, true, esi_failed, false);
    if stop() {
        return send(&state, false, esi_failed, false);
    }

    // The pilots who get zKillboard stats: the first 100 that are not the pilot's own.
    let t = now();
    let chosen: Vec<u64> = {
        let b = lock();
        let mut seen = HashSet::new();
        job.pilots
            .iter()
            .filter(|n| !job.own.contains(*n))
            .filter_map(|n| fresh(b.ids.get(n), t).copied().flatten())
            .filter(|id| seen.insert(*id))
            .take(STATS_FOR)
            .collect()
    };

    // 4. Tickers, for the corporations and alliances of those pilots (NPC corps left out).
    let orgs: Vec<(u64, bool)> = {
        let b = lock();
        let mut seen = HashSet::new();
        chosen
            .iter()
            .filter_map(|id| fresh(b.affiliation.get(id), t).copied())
            .flat_map(|(c, a)| std::iter::once((c, false)).chain(a.map(|a| (a, true))))
            .filter(|(id, _)| !npc_corp(*id) && fresh(b.orgs.get(id), t).and_then(|o| o.ticker.as_ref()).is_none() && seen.insert(*id))
            .collect()
    };
    for (id, alliance) in orgs {
        let kind = if alliance { "alliances" } else { "corporations" };
        // Known before (stale now): ESI answers 304 if it is unchanged.
        let etag = {
            let b = lock();
            b.orgs.get(&id).filter(|(o, _)| o.ticker.is_some()).and_then(|_| b.org_etags.get(&id).cloned())
        };
        let r = http.send(&Req { etag: etag.clone(), ..Req::get(format!("{ESI}/{kind}/{id}/")) });
        let mut b = lock();
        let until = esi_until(&r, now());
        match (r.status, serde_json::from_str::<OrgInfo>(&r.body)) {
            (200, Ok(info)) => {
                let mut org = b.known(id);
                org.name = Some(info.name);
                org.ticker = Some(info.ticker);
                b.orgs.insert(id, (org, until));
                if let Some(tag) = r.etag {
                    b.org_etags.insert(id, tag);
                }
            }
            (304, _) if etag.is_some() => {
                if let Some(entry) = b.orgs.get_mut(&id) {
                    entry.1 = until;
                }
            }
            _ => esi_failed = true,
        }
    }
    let mut last = now();
    send(&state, true, esi_failed, false);
    if stop() {
        return send(&state, false, esi_failed, false);
    }

    // 5. zKillboard stats, one at a time through the shared queue (limits.rs).
    let ask: Vec<u64> = {
        let b = lock();
        chosen.iter().copied().filter(|id| fresh(b.stats.get(id), t).is_none()).collect()
    };
    for id in &ask {
        state.insert(*id, StatsState::Waiting);
    }
    for id in &chosen {
        state.entry(*id).or_insert(StatsState::Done);
    }
    let mut stopped = false;
    for &id in &ask {
        let r = loop {
            if stop() {
                stopped = true;
                break None;
            }
            let r = http.send(&Req::get(format!("{ZKILL}/{id}/")));
            // zKillboard asked Vigil to wait (429): the pilot stays "Waiting" until it is over.
            if r.busy || r.status == 429 {
                if now() - last >= 700 {
                    last = now();
                    send(&state, true, esi_failed, zkill_failed);
                }
                http.pause();
                continue;
            }
            break Some(r);
        };
        let Some(r) = r else { break };
        // zKillboard can answer 200 with an error: a failure for this pilot.
        match (r.status == 200 && !zkill_error(&r.body)).then(|| zstats(&r.body)).flatten() {
            Some(s) => {
                lock().stats.insert(id, (s, zkill_until(&r, now())));
                state.insert(id, StatsState::Done);
            }
            None => {
                zkill_failed = true;
                state.insert(id, StatsState::Failed);
            }
        }
        if now() - last >= 700 {
            last = now();
            send(&state, true, esi_failed, zkill_failed);
        }
    }
    // Stopped for a newer copy: the rest were not asked.
    if stopped {
        for s in state.values_mut().filter(|s| **s == StatsState::Waiting) {
            *s = StatsState::Skipped;
        }
    }
    send(&state, false, esi_failed, zkill_failed)
}

// ---- the thread ------------------------------------------------------------------------------------

/// The latest view per character, for a window that opens later.
#[derive(Default)]
pub struct Views(pub HashMap<String, LocalView>);

/// What the lookup thread is told.
pub enum Ask {
    /// A Local copy to look up.
    Copy(Job),
    /// The Online features switch changed: the latest copies again.
    Switched,
}

/// The copies to look up, and the latest of each character.
#[derive(Default)]
struct Queue {
    pending: Vec<Job>,
    last: HashMap<String, Job>,
}

impl Queue {
    /// Only the newest copy of each character is worth looking up.
    fn add(&mut self, ask: Ask) {
        match ask {
            Ask::Copy(job) => {
                self.pending.retain(|j| j.character != job.character);
                self.last.insert(job.character.clone(), job.clone());
                self.pending.push(job);
            }
            Ask::Switched => self.pending = self.last.values().cloned().collect(),
        }
    }

    fn next(&mut self) -> Option<Job> {
        (!self.pending.is_empty()).then(|| self.pending.remove(0))
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Starts the lookup thread; Local copies are sent to it on the returned channel.
pub fn run(views: Arc<Mutex<Views>>, app: AppHandle) -> Sender<Ask> {
    let (tx, rx): (Sender<Ask>, Receiver<Ask>) = mpsc::channel();
    std::thread::Builder::new()
        .name("vigil-local".into())
        .spawn(move || {
            let Some(client) = Client::new() else { return };
            let http = Web(client);
            let book = Mutex::new(Book::default());
            let queue = RefCell::new(Queue::default());
            while let Ok(first) = rx.recv() {
                queue.borrow_mut().add(first);
                loop {
                    let Some(job) = ({
                        let mut q = queue.borrow_mut();
                        rx.try_iter().for_each(|a| q.add(a));
                        q.next()
                    }) else {
                        break;
                    };
                    // Switched off, or a newer copy: this one is not worth finishing.
                    let stop = || {
                        let mut q = queue.borrow_mut();
                        rx.try_iter().for_each(|a| q.add(a));
                        !online::on() || q.pending.iter().any(|j| j.character == job.character)
                    };
                    let mut emit = |v: &LocalView| {
                        let off = (!online::on()).then(|| offline_view(&job));
                        let v = off.as_ref().unwrap_or(v);
                        if let Ok(mut views) = views.lock() {
                            views.0.insert(v.character.clone(), v.clone());
                        }
                        let mut shown = v.clone();
                        crate::mark_wh(&app, &mut shown);
                        let _ = app.emit_to("context", "vigil-local", &shown);
                    };
                    if !online::on() {
                        emit(&offline_view(&job));
                        continue;
                    }
                    let _done = lookup(&job, &book, &http, &now_ms, &stop, &mut emit);
                    #[cfg(debug_assertions)]
                    eprintln!(
                        "local: {} pilots, {} with stats, esi failed {}, zkill failed {}",
                        _done.pilots.len(),
                        _done.pilots.iter().filter(|p| p.stats.is_some()).count(),
                        _done.esi_failed,
                        _done.zkill_failed
                    );
                }
            }
        })
        .expect("start the Local lookup thread");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Canned answers; invented names and IDs. Counts how many requests run at once.
    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<Req>>,
        now: AtomicUsize,
        most: AtomicUsize,
        zkill_status: u16,
        /// zKillboard answers "wait" (busy) this many times first.
        zkill_busy: AtomicUsize,
        /// zKillboard's body for every pilot, instead of the canned ones.
        zkill_body: Option<&'static str>,
    }

    impl Http for Fake {
        fn send(&self, req: &Req) -> Resp {
            let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(n, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            self.log.lock().unwrap().push(req.clone());
            let url = req.url.as_str();
            if url.contains("zkillboard") && self.zkill_busy.load(Ordering::SeqCst) > 0 {
                self.zkill_busy.fetch_sub(1, Ordering::SeqCst);
                self.now.fetch_sub(1, Ordering::SeqCst);
                return Resp { busy: true, ..Resp::default() };
            }
            let (status, body) = if url.ends_with("/universe/ids/") {
                (200, r#"{"characters":[{"id":90000001,"name":"Test Pilot Alpha"},{"id":90000002,"name":"Test Pilot Bravo"},{"id":90000003,"name":"Test Pilot Charlie"},{"id":90000004,"name":"Test Pilot Delta"}]}"#.to_string())
            } else if url.ends_with("/characters/affiliation/") {
                (200, r#"[{"character_id":90000001,"corporation_id":98000001,"alliance_id":99000001},{"character_id":90000002,"corporation_id":98000001,"alliance_id":99000001},{"character_id":90000003,"corporation_id":1000167},{"character_id":90000004,"corporation_id":98000002}]"#.to_string())
            } else if url.ends_with("/universe/names/") {
                (200, r#"[{"category":"corporation","id":98000001,"name":"Test Corp One"},{"category":"alliance","id":99000001,"name":"Test Alliance"},{"category":"corporation","id":1000167,"name":"Test Starter Corp"},{"category":"corporation","id":98000002,"name":"Test Corp Two"}]"#.to_string())
            } else if url.contains("/corporations/") || url.contains("/alliances/") {
                let id = url.trim_end_matches('/').rsplit('/').next().unwrap();
                if req.etag.as_deref() == Some("\"same\"") {
                    self.now.fetch_sub(1, Ordering::SeqCst);
                    return Resp { status: 304, expires: Some("Tue, 01 Dec 2026 21:00:00 GMT".into()), ..Resp::default() };
                }
                let r = Resp {
                    status: 200,
                    body: format!(r#"{{"name":"Org {id}","ticker":"T{}"}}"#, &id[id.len() - 2..]),
                    expires: Some("Tue, 01 Dec 2026 19:30:00 GMT".into()),
                    etag: Some("\"same\"".into()),
                    ..Resp::default()
                };
                self.now.fetch_sub(1, Ordering::SeqCst);
                return r;
            } else if url.contains("zkillboard") {
                let id: u64 = url.trim_end_matches('/').rsplit('/').next().unwrap().parse().unwrap();
                let body = self.zkill_body.unwrap_or(match id {
                    90000001 => r#"{"shipsDestroyed":412,"shipsLost":30,"dangerRatio":88}"#,
                    90000002 => r#"{"shipsDestroyed":8,"shipsLost":2,"dangerRatio":90}"#,
                    _ => "[]",
                });
                (self.zkill_status.max(200), body.to_string())
            } else {
                (404, String::new())
            };
            self.now.fetch_sub(1, Ordering::SeqCst);
            Resp { status, body, ..Resp::default() }
        }
    }

    fn job(pilots: &[&str], own: &[&str]) -> Job {
        Job {
            character: "Test Pilot Echo".into(),
            at: 1,
            pilots: pilots.iter().map(|s| s.to_string()).collect(),
            own: own.iter().map(|s| s.to_string()).collect(),
        }
    }

    const T0: i64 = 1_796_151_600_000;

    #[test]
    fn names_corps_tickers_and_danger() {
        let http = Fake::default();
        let book = Mutex::new(Book::default());
        let mut views = Vec::new();
        let j = job(&["Test Pilot Alpha", "Test Pilot Bravo", "Test Pilot Charlie", "Test Pilot Delta", "Not A Pilot"], &["Test Pilot Delta"]);
        let v = lookup(&j, &book, &http, &|| T0, &|| false, &mut |v| views.push(v.clone()));
        assert!(!v.busy && !v.esi_failed && !v.zkill_failed);
        assert!(views.len() >= 4 && views[0].busy, "sent as it fills in");

        let p = |name: &str| v.pilots.iter().find(|p| p.name == name).unwrap();
        let alpha = p("Test Pilot Alpha");
        assert_eq!(alpha.id, Some(90000001));
        assert_eq!(alpha.corp.as_ref().unwrap().ticker.as_deref(), Some("T01"));
        assert_eq!(alpha.alliance.as_ref().unwrap().name.as_deref(), Some("Org 99000001"), "ticker request gives the name too");
        assert_eq!(alpha.stats, Some(Stats { kills: 412, losses: 30, danger: 88, dangerous: true }));
        assert!(!p("Test Pilot Bravo").stats.unwrap().dangerous, "90% but under 10 kills");
        let charlie = p("Test Pilot Charlie");
        assert!(charlie.corp.as_ref().unwrap().npc && charlie.corp.as_ref().unwrap().ticker.is_none(), "NPC corp: no ticker asked");
        assert_eq!(charlie.stats, Some(Stats { kills: 0, losses: 0, danger: 0, dangerous: false }), "no history");
        let delta = p("Test Pilot Delta");
        assert!(delta.own && delta.stats.is_none() && delta.state == StatsState::Skipped, "own characters are not looked up");
        assert_eq!(p("Not A Pilot").id, None);
        assert_eq!(v.stats_for, 3);

        let log = http.log.lock().unwrap();
        assert!(!log.iter().any(|r| r.url.ends_with("/90000004/")), "own character never sent to zKillboard");
        assert!(!log.iter().any(|r| r.url.contains("/corporations/1000167/")));
        assert_eq!(http.most.load(Ordering::SeqCst), 1, "one request at a time");
    }

    #[test]
    fn online_features_off_gives_the_names_only() {
        let v = offline_view(&job(&["Test Pilot Alpha", "Test Pilot Delta"], &["Test Pilot Delta"]));
        assert!(v.offline && !v.busy && !v.esi_failed && !v.zkill_failed && v.stats_for == 0);
        assert_eq!(v.pilots.iter().map(|p| (p.name.as_str(), p.own)).collect::<Vec<_>>(), [("Test Pilot Alpha", false), ("Test Pilot Delta", true)]);
        assert!(v.pilots.iter().all(|p| p.id.is_none() && p.corp.is_none() && p.stats.is_none() && p.state == StatsState::Skipped));
    }

    #[test]
    fn the_switch_asks_for_the_latest_copies_again() {
        let copy = |character: &str, at: i64| Job { character: character.into(), at, ..job(&["Test Pilot Alpha"], &[]) };
        let mut q = Queue::default();
        q.add(Ask::Switched);
        assert!(q.next().is_none(), "nothing copied yet");
        q.add(Ask::Copy(copy("Test Pilot Echo", 1)));
        q.add(Ask::Copy(copy("Test Pilot Echo", 2)));
        assert_eq!(q.next().map(|j| j.at), Some(2), "only the newest copy");
        assert!(q.next().is_none());
        q.add(Ask::Switched);
        assert_eq!(q.next().map(|j| j.at), Some(2), "again after the switch");
        assert!(q.next().is_none());
    }

    #[test]
    fn names_are_kept_ten_minutes_stats_an_hour_tickers_until_expires() {
        let http = Fake::default();
        let book = Mutex::new(Book::default());
        let j = job(&["Test Pilot Alpha", "Test Pilot Bravo"], &[]);
        let count = |part: &str| http.log.lock().unwrap().iter().filter(|r| r.url.contains(part)).count();
        lookup(&j, &book, &http, &|| T0, &|| false, &mut |_| {});
        let first = http.log.lock().unwrap().len();
        let v = lookup(&j, &book, &http, &|| T0 + 9 * 60_000, &|| false, &mut |_| {});
        assert_eq!(http.log.lock().unwrap().len(), first, "nothing asked again within 10 minutes");
        assert_eq!(v.pilots[0].stats.unwrap().kills, 412);
        // 11 minutes: names, IDs and affiliations again; stats kept the hour; tickers until
        // ESI's Expires (19:30).
        let v = lookup(&j, &book, &http, &|| T0 + 11 * 60_000, &|| false, &mut |_| {});
        assert_eq!((count("/universe/ids/"), count("/characters/affiliation/"), count("/universe/names/")), (2, 2, 1), "names with a ticker follow Expires");
        assert_eq!(count("zkillboard"), 2, "stats not asked again");
        assert_eq!(count("/corporations/"), 1);
        assert_eq!(v.pilots[0].stats.unwrap().kills, 412);
        // 31 minutes: the ticker is asked again with its ETag; 304 keeps it.
        let v = lookup(&j, &book, &http, &|| T0 + 31 * 60_000, &|| false, &mut |_| {});
        let asked: Vec<Req> = http.log.lock().unwrap().iter().filter(|r| r.url.contains("/corporations/")).cloned().collect();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[1].etag.as_deref(), Some("\"same\""));
        assert_eq!(v.pilots[0].corp.as_ref().unwrap().ticker.as_deref(), Some("T01"), "304: kept");
        assert!(!v.esi_failed);
        // An hour: stats again.
        lookup(&j, &book, &http, &|| T0 + 61 * 60_000, &|| false, &mut |_| {});
        assert_eq!(count("zkillboard"), 4);
    }

    #[test]
    fn a_zkillboard_pause_keeps_pilots_waiting_then_goes_on() {
        let http = Fake { zkill_busy: AtomicUsize::new(3), ..Fake::default() };
        let book = Mutex::new(Book::default());
        let mut views = Vec::new();
        let v = lookup(&job(&["Test Pilot Alpha"], &[]), &book, &http, &|| T0, &|| false, &mut |v| views.push(v.clone()));
        assert!(views.iter().all(|v| v.pilots[0].state != StatsState::Failed), "never failed while waiting");
        assert_eq!(v.pilots[0].state, StatsState::Done);
        assert!(!v.zkill_failed);
    }

    #[test]
    fn a_zkillboard_error_on_200_is_a_failure_for_that_pilot() {
        let http = Fake { zkill_body: Some(r#"{"error": "Invalid request"}"#), ..Fake::default() };
        let book = Mutex::new(Book::default());
        let v = lookup(&job(&["Test Pilot Alpha"], &[]), &book, &http, &|| T0, &|| false, &mut |_| {});
        assert!(v.zkill_failed && v.pilots[0].stats.is_none());
        assert_eq!(v.pilots[0].state, StatsState::Failed);
    }

    #[test]
    fn a_newer_copy_stops_the_rest() {
        let http = Fake::default();
        let book = Mutex::new(Book::default());
        let stop = || http.log.lock().unwrap().iter().any(|r| r.url.contains("zkillboard"));
        let v = lookup(&job(&["Test Pilot Alpha", "Test Pilot Bravo", "Test Pilot Charlie"], &[]), &book, &http, &|| T0, &stop, &mut |_| {});
        assert!(v.pilots.iter().all(|p| p.state != StatsState::Waiting), "nothing left waiting");
        assert_eq!(http.log.lock().unwrap().iter().filter(|r| r.url.contains("zkillboard")).count(), 1, "the rest not asked");
    }

    #[test]
    fn only_the_first_hundred_get_stats() {
        let book = Mutex::new(Book::default());
        let t = T0;
        let names: Vec<String> = (0..150).map(|i| format!("Test Pilot {i:03}")).collect();
        {
            let mut b = book.lock().unwrap();
            for (i, n) in names.iter().enumerate() {
                b.ids.insert(n.clone(), (Some(91000000 + i as u64), t + KEEP));
                b.affiliation.insert(91000000 + i as u64, ((1000167, None), t + KEEP));
            }
            b.orgs.insert(1000167, (Org { id: 1000167, name: Some("Test Starter Corp".into()), ticker: None, npc: true }, t + KEEP));
        }
        let http = Fake::default();
        let j = Job { character: "Test Pilot Echo".into(), at: 1, pilots: names, own: HashSet::new() };
        let v = lookup(&j, &book, &http, &|| t, &|| false, &mut |_| {});
        assert_eq!(v.stats_for, STATS_FOR);
        assert_eq!(v.pilots.iter().filter(|p| p.stats.is_some()).count(), STATS_FOR);
        assert_eq!(http.log.lock().unwrap().len(), STATS_FOR, "only zKillboard asked, once per pilot");
    }

    #[test]
    fn failures_are_reported_not_fatal() {
        let http = Fake { zkill_status: 500, ..Fake::default() };
        let book = Mutex::new(Book::default());
        let v = lookup(&job(&["Test Pilot Alpha"], &[]), &book, &http, &|| T0, &|| false, &mut |_| {});
        assert!(v.zkill_failed && !v.esi_failed);
        assert_eq!(v.pilots[0].state, StatsState::Failed);
        assert_eq!(v.pilots[0].corp.as_ref().unwrap().ticker.as_deref(), Some("T01"), "corporations still shown");
    }

    #[test]
    fn esi_held_back_is_reported_not_fatal() {
        struct Busy;
        impl Http for Busy {
            fn send(&self, _: &Req) -> Resp {
                Resp { busy: true, ..Resp::default() }
            }
        }
        let book = Mutex::new(Book::default());
        let v = lookup(&job(&["Test Pilot Alpha"], &[]), &book, &Busy, &|| T0, &|| false, &mut |_| {});
        assert!(v.esi_failed && !v.busy);
        assert_eq!(v.pilots[0].id, None);
    }
}
