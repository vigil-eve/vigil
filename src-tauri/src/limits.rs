//! The limits Vigil keeps with the services it asks, shared by every part of the app
//! (docs/design/NETWORK.md). `online::Request::send` applies them, so no caller can go around
//! them:
//! - zKillboard: one request at a time, never in parallel. A request starts only when the last
//!   one has ended and at least the gap has passed since it started (each caller says how long;
//!   owner, 2026-12-23: from start to start, so a request costs the gap or the answer time,
//!   whichever is longer). One shared pause after a 429, as long as its Retry-After (60 s when
//!   absent).
//! - ESI: one shared state. ESI counts errors per IP and rate limits per IP (public routes) or per
//!   application and character (signed-in routes). The error limit nearly used up, or a 420,
//!   pauses all of ESI until the error window resets. A 429 pauses its rate-limit group for its
//!   Retry-After (all of ESI when the group is not known). A group with few tokens left is
//!   slowed to the pace its bucket refills at.
//! - R2Z2, zKillboard's live feed (r2z2.zkillboard.com): its own state, apart from the zKillboard
//!   API queue. A 429 stops every R2Z2 request for its Retry-After or a backoff from 10 minutes up
//!   to an hour. Its pacing (one file at a time, the waits at the live edge) is in r2z2.rs.
//!
//! The state is plain data (`Zkill`, `Esi`), tested with given times; the shared instances and
//! the waiting live at the bottom.

use std::collections::HashMap;
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Least time between two zKillboard requests, unless the caller says otherwise.
pub const ZKILL_GAP: i64 = 2000;
/// A 429 without Retry-After pauses this long (s).
const DEFAULT_RETRY: i64 = 60;
/// ESI's error limit: pause when fewer errors than this are left.
const ESI_ERRORS_LEFT: i64 = 20;

/// Retry-After in seconds (the HTTP-date form is read as the default).
fn retry_after(s: Option<&str>) -> i64 {
    s.and_then(|v| v.trim().parse::<i64>().ok()).filter(|&s| s >= 0).unwrap_or(DEFAULT_RETRY)
}

// ---- zKillboard -------------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct Zkill {
    /// A request is on its way.
    busy: bool,
    /// When the last request started (ms).
    last: i64,
    /// Nothing before this time (a 429).
    pause: i64,
}

impl Zkill {
    /// How long (ms) before a request with this gap may start; 0: now. Busy: at least 1.
    pub fn wait(&self, now: i64, gap: i64) -> i64 {
        let w = (self.pause - now).max(self.last + gap - now).max(0);
        if self.busy { w.max(1) } else { w }
    }

    /// Paused by a 429 (not merely spacing out).
    pub fn paused(&self, now: i64) -> bool {
        now < self.pause
    }

    /// Takes the turn if a request with this gap may start now.
    pub fn start(&mut self, now: i64, gap: i64) -> bool {
        let free = self.wait(now, gap) == 0;
        if free {
            self.busy = true;
            self.last = now;
        }
        free
    }

    /// The request ended: `status` 0 when there was no answer.
    pub fn done(&mut self, now: i64, status: u16, retry: Option<&str>) {
        self.busy = false;
        if status == 429 {
            self.pause = self.pause.max(now + retry_after(retry) * 1000);
        }
    }
}

// ---- R2Z2 (zKillboard's live feed) ---------------------------------------------------------------

/// A 429 from R2Z2 with no Retry-After, the first time: later ones double, up to `R2Z2_BLOCK_LAST`.
pub const R2Z2_BLOCK_FIRST: i64 = 10 * 60_000;
pub const R2Z2_BLOCK_LAST: i64 = 60 * 60_000;

/// R2Z2 (r2z2.zkillboard.com) is its own service with its own state: a block there stops every
/// R2Z2 request and never touches the zKillboard API queue above (docs/design/NETWORK.md).
#[derive(Debug, Default)]
pub struct R2z2 {
    /// Nothing before this time (a 429).
    pause: i64,
    /// 429s in a row.
    blocks: u32,
}

impl R2z2 {
    /// How long (ms) before any R2Z2 request may go; 0: now.
    pub fn wait(&self, now: i64) -> i64 {
        (self.pause - now).max(0)
    }

    /// An answer came (`status` 0: none). A 429 (zKillboard: `temporarily_blocked`) stops all of
    /// R2Z2 for its Retry-After or the backoff, whichever is longer: 10 minutes, doubling each
    /// time, up to an hour. Any other answer ends the run of blocks.
    pub fn done(&mut self, now: i64, status: u16, retry: Option<&str>) {
        match status {
            429 => {
                let backoff = (R2Z2_BLOCK_FIRST << self.blocks.min(8)).min(R2Z2_BLOCK_LAST);
                let asked = retry.and_then(|v| v.trim().parse::<i64>().ok()).filter(|&s| s >= 0).map_or(0, |s| s * 1000);
                self.pause = self.pause.max(now + backoff.max(asked));
                self.blocks += 1;
            }
            0 => {}
            _ => self.blocks = 0,
        }
    }
}

// ---- ESI ----------------------------------------------------------------------------------------

/// The headers of an ESI answer the limits read.
#[derive(Debug, Clone, Default)]
pub struct EsiHeaders {
    pub status: u16,
    pub error_limit_remain: Option<String>,
    pub error_limit_reset: Option<String>,
    pub retry_after: Option<String>,
    pub group: Option<String>,
    /// "150/15m": tokens per window.
    pub limit: Option<String>,
    pub remaining: Option<String>,
}

#[derive(Debug, Default)]
struct Group {
    pause: i64,
    /// Least time between two requests while its tokens are low (0: none).
    gap: i64,
    last: i64,
}

#[derive(Debug, Default)]
pub struct Esi {
    /// All of ESI waits until this time (error limit, 420, 429 of an unknown group).
    all: i64,
    groups: HashMap<String, Group>,
    /// Which rate-limit group each route is in, as ESI said.
    route_group: HashMap<String, String>,
}

/// A route: the path with its numbers taken out ("/characters/{id}/online/").
pub fn route(url: &str) -> String {
    let path = url.split("://").nth(1).and_then(|r| r.find('/').map(|i| &r[i..])).unwrap_or(url);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    path.split('/').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { "{id}" } else { p }).collect::<Vec<_>>().join("/")
}

/// "150/15m" → (150 tokens, window in ms).
fn bucket(limit: &str) -> Option<(i64, i64)> {
    let (n, w) = limit.trim().split_once('/')?;
    let n: i64 = n.trim().parse().ok().filter(|&n| n > 0)?;
    let w = w.trim();
    let (num, unit) = w.split_at(w.find(|c: char| !c.is_ascii_digit()).unwrap_or(w.len()));
    let num: i64 = if num.is_empty() { 1 } else { num.parse().ok()? };
    let unit = match unit {
        "s" | "" => 1000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    Some((n, num * unit))
}

impl Esi {
    /// How long (ms) before a request to `url` may go; 0: now.
    pub fn wait(&self, url: &str, now: i64) -> i64 {
        let mut until = self.all;
        if let Some(g) = self.route_group.get(&route(url)).and_then(|g| self.groups.get(g)) {
            until = until.max(g.pause).max(g.last + g.gap);
        }
        (until - now).max(0)
    }

    /// Takes in what ESI said about the request to `url`.
    pub fn note(&mut self, url: &str, now: i64, h: &EsiHeaders) {
        let num = |s: &Option<String>| s.as_deref().and_then(|v| v.trim().parse::<i64>().ok());
        let reset = num(&h.error_limit_reset).unwrap_or(DEFAULT_RETRY).max(1);
        if num(&h.error_limit_remain).is_some_and(|left| left < ESI_ERRORS_LEFT) || h.status == 420 {
            self.all = self.all.max(now + reset * 1000);
        }
        let group = h.group.as_deref().map(str::trim).filter(|g| !g.is_empty());
        if let Some(name) = group {
            self.route_group.insert(route(url), name.to_owned());
            let g = self.groups.entry(name.to_owned()).or_default();
            g.last = now;
            // Few tokens left: go at the pace the bucket refills.
            g.gap = match (h.limit.as_deref().and_then(bucket), num(&h.remaining)) {
                (Some((tokens, window)), Some(left)) if left <= (tokens / 10).max(2) => window / tokens,
                _ => 0,
            };
        }
        if h.status == 429 {
            let until = now + retry_after(h.retry_after.as_deref()) * 1000;
            match group {
                Some(name) => {
                    let g = self.groups.entry(name.to_owned()).or_default();
                    g.pause = g.pause.max(until);
                }
                None => self.all = self.all.max(until),
            }
        }
    }
}

// ---- the shared instances ----------------------------------------------------------------------

static ZKILL: LazyLock<(Mutex<Zkill>, Condvar)> = LazyLock::new(|| (Mutex::new(Zkill::default()), Condvar::new()));
static ESI: LazyLock<Mutex<Esi>> = LazyLock::new(|| Mutex::new(Esi::default()));
static R2Z2: LazyLock<Mutex<R2z2>> = LazyLock::new(|| Mutex::new(R2z2::default()));

/// How long (ms) before an R2Z2 request may go; 0: now.
pub fn r2z2_wait() -> i64 {
    R2Z2.lock().map_or(0, |r| r.wait(now_ms()))
}

pub fn r2z2_note(status: u16, retry: Option<&str>) {
    if let Ok(mut r) = R2Z2.lock() {
        r.done(now_ms(), status, retry);
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// How long (ms) before a zKillboard request with this gap may start; 0: now.
pub fn zkill_wait(gap: i64) -> i64 {
    ZKILL.0.lock().map_or(0, |z| z.wait(now_ms(), gap))
}


/// The turn to send one zKillboard request; ended (and the next one let go) when dropped.
pub struct ZkillTurn {
    status: u16,
    retry: Option<String>,
}

impl ZkillTurn {
    pub fn answered(&mut self, status: u16, retry: Option<String>) {
        self.status = status;
        self.retry = retry;
    }
}

impl Drop for ZkillTurn {
    fn drop(&mut self) {
        let (lock, free) = &*ZKILL;
        if let Ok(mut z) = lock.lock() {
            z.done(now_ms(), self.status, self.retry.as_deref());
        }
        free.notify_all();
    }
}

/// Waits for the turn (another request on its way, or the gap), or `None` at once while
/// zKillboard has paused Vigil: the caller asks again later.
pub fn zkill_turn(gap: i64) -> Option<ZkillTurn> {
    let (lock, free) = &*ZKILL;
    let mut z = lock.lock().ok()?;
    loop {
        let now = now_ms();
        if z.paused(now) {
            return None;
        }
        if z.start(now, gap) {
            return Some(ZkillTurn { status: 0, retry: None });
        }
        let wait = z.wait(now, gap).clamp(1, 200) as u64;
        z = free.wait_timeout(z, Duration::from_millis(wait)).ok()?.0;
    }
}

/// How long (ms) before a request to this ESI address may go; 0: now.
pub fn esi_wait(url: &str) -> i64 {
    ESI.lock().map_or(0, |e| e.wait(url, now_ms()))
}

pub fn esi_note(url: &str, h: &EsiHeaders) {
    if let Ok(mut e) = ESI.lock() {
        e.note(url, now_ms(), h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const T0: i64 = 1_796_151_600_000;

    #[test]
    fn zkillboard_one_at_a_time_and_spaced_from_start_to_start() {
        let mut z = Zkill::default();
        assert!(z.start(T0, 500));
        assert!(!z.start(T0 + 5000, 0), "one request at a time, whatever the gap");
        z.done(T0 + 300, 200, None);
        assert_eq!(z.wait(T0 + 300, 500), 200, "the gap counts from the start of the last one");
        assert!(!z.start(T0 + 499, 500));
        assert!(z.start(T0 + 500, 500), "Local's 0.5 s, start to start");
        z.done(T0 + 700, 200, None);
        assert_eq!(z.wait(T0 + 1500, ZKILL_GAP), 1000, "the travel window's 2 s, from that start");
        assert!(z.start(T0 + 2500, ZKILL_GAP));
    }

    #[test]
    fn a_slow_answer_delays_the_next_start() {
        let mut z = Zkill::default();
        assert!(z.start(T0, 500));
        assert_eq!(z.wait(T0 + 900, 500), 1, "the gap has passed, but the answer has not come");
        assert!(!z.start(T0 + 900, 500));
        z.done(T0 + 1200, 200, None);
        assert_eq!(z.wait(T0 + 1200, 500), 0, "free as soon as it ends: no gap added after a slow answer");
        assert!(z.start(T0 + 1200, 500));
    }

    #[test]
    fn a_429_pauses_every_caller_for_its_retry_after() {
        let mut z = Zkill::default();
        assert!(z.start(T0, 0));
        z.done(T0, 429, Some("120"));
        assert!(z.paused(T0 + 119_999) && !z.start(T0 + 119_999, 0));
        assert!(z.start(T0 + 120_000, 1000), "then free again, gap already passed");
        z.done(T0 + 120_000, 429, None);
        assert_eq!(z.wait(T0 + 120_000, 0), 60_000, "60 s when Retry-After is absent");
        z.done(T0 + 120_000, 429, Some("600"));
        assert_eq!(z.wait(T0 + 120_000, 0), 600_000, "no 30 s cap");
        z.done(T0 + 130_000, 200, None);
        assert!(z.paused(T0 + 130_000), "a later answer does not shorten the pause");
    }

    /// Many threads asking at once through the shared queue: never two requests together.
    #[test]
    fn no_parallel_zkillboard_requests() {
        let inside = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..6)
            .map(|_| {
                let (inside, most) = (inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..3 {
                        let mut turn = zkill_turn(1).expect("not paused");
                        let n = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(n, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(3));
                        inside.fetch_sub(1, Ordering::SeqCst);
                        turn.answered(200, None);
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_r2z2_block_stops_r2z2_only_and_backs_off() {
        let mut r = R2z2::default();
        let mut z = Zkill::default();
        r.done(T0, 429, None);
        assert_eq!(r.wait(T0), R2Z2_BLOCK_FIRST, "10 minutes without Retry-After");
        assert_eq!(z.wait(T0, 0), 0, "the zKillboard API queue is not touched");
        assert!(z.start(T0, 0));
        r.done(T0 + R2Z2_BLOCK_FIRST, 429, None);
        assert_eq!(r.wait(T0 + R2Z2_BLOCK_FIRST), 2 * R2Z2_BLOCK_FIRST, "then longer");
        r.done(T0, 429, Some("7200"));
        assert_eq!(r.wait(T0), 7_200_000, "a longer Retry-After is honoured");
        let mut r = R2z2::default();
        for _ in 0..10 {
            r.done(T0, 429, Some("5"));
        }
        assert_eq!(r.wait(T0), R2Z2_BLOCK_LAST, "at most an hour of backoff, never a 5 s retry loop");
        let mut r = R2z2::default();
        r.done(T0, 429, None);
        r.done(T0 + R2Z2_BLOCK_FIRST, 200, None);
        r.done(T0 + R2Z2_BLOCK_FIRST, 429, None);
        assert_eq!(r.wait(T0 + R2Z2_BLOCK_FIRST), R2Z2_BLOCK_FIRST, "a good answer ends the run of blocks");
        r.done(T0 + R2Z2_BLOCK_FIRST, 404, None);
        assert_eq!(r.wait(T0 + R2Z2_BLOCK_FIRST), R2Z2_BLOCK_FIRST, "a later 404 does not shorten the pause");
    }

    #[test]
    fn routes_and_buckets() {
        assert_eq!(route("https://esi.evetech.net/characters/90000001/online/"), "/characters/{id}/online/");
        assert_eq!(route("https://esi.evetech.net/characters/90000001/contacts/?page=2"), "/characters/{id}/contacts/");
        assert_eq!(route("https://esi.evetech.net/universe/system_kills"), "/universe/system_kills");
        assert_eq!(bucket("150/15m"), Some((150, 900_000)));
        assert_eq!(bucket("20/1s"), Some((20, 1000)));
        assert_eq!(bucket("nonsense"), None);
    }

    #[test]
    fn esi_error_limit_and_420_pause_all_of_esi() {
        let mut e = Esi::default();
        let url = "https://esi.evetech.net/universe/system_kills";
        e.note(url, T0, &EsiHeaders { status: 200, error_limit_remain: Some("50".into()), error_limit_reset: Some("30".into()), ..Default::default() });
        assert_eq!(e.wait(url, T0), 0);
        e.note(url, T0, &EsiHeaders { status: 502, error_limit_remain: Some("19".into()), error_limit_reset: Some("30".into()), ..Default::default() });
        assert_eq!(e.wait("https://esi.evetech.net/characters/1/online/", T0), 30_000, "every route waits");
        let mut e = Esi::default();
        e.note(url, T0, &EsiHeaders { status: 420, error_limit_reset: Some("45".into()), ..Default::default() });
        assert_eq!(e.wait(url, T0 + 5000), 40_000, "420: until the error window resets");
    }

    #[test]
    fn esi_429_pauses_its_group_or_everything() {
        let mut e = Esi::default();
        let online = "https://esi.evetech.net/characters/90000001/online/";
        let other = "https://esi.evetech.net/characters/90000002/online/";
        let names = "https://esi.evetech.net/corporations/98000001/";
        let tagged = |status, retry: Option<&str>| EsiHeaders {
            status,
            retry_after: retry.map(str::to_owned),
            group: Some("char-location".into()),
            limit: Some("1200/15m".into()),
            remaining: Some("1000".into()),
            ..Default::default()
        };
        e.note(online, T0, &tagged(200, None));
        e.note(online, T0, &tagged(429, Some("90")));
        assert_eq!(e.wait(other, T0), 90_000, "the same route, any character: its group waits");
        assert_eq!(e.wait(names, T0), 0, "other groups go on");
        e.note(names, T0, &EsiHeaders { status: 429, ..Default::default() });
        assert_eq!(e.wait(names, T0), 60_000, "group not known: all of ESI, 60 s by default");
        assert_eq!(e.wait(online, T0), 90_000);
    }

    #[test]
    fn esi_slows_a_group_with_few_tokens_left() {
        let mut e = Esi::default();
        let url = "https://esi.evetech.net/characters/90000001/contacts/";
        let h = |left: &str| EsiHeaders {
            status: 200,
            group: Some("char-social".into()),
            limit: Some("150/15m".into()),
            remaining: Some(left.into()),
            ..Default::default()
        };
        e.note(url, T0, &h("100"));
        assert_eq!(e.wait(url, T0), 0);
        e.note(url, T0, &h("15"));
        assert_eq!(e.wait(url, T0), 6000, "15 of 150 left: one every 900 s / 150");
        assert_eq!(e.wait(url, T0 + 6000), 0);
        e.note(url, T0 + 6000, &h("60"));
        assert_eq!(e.wait(url, T0 + 6000), 0, "back to normal once tokens come back");
    }
}
