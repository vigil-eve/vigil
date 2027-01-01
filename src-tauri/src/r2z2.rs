//! zKillboard's live feed, R2Z2 (docs/design/NETWORK.md, "R2Z2"): every kill in New Eden, a few
//! seconds after zKillboard receives it, so a kill where a character is shows in the threat level
//! without waiting for zKillboard's hourly system query (live.rs).
//!
//! zKillboard's rules (https://zkillboard.com/api/api.json, https://zkillboard.com/llms.txt):
//! - the pointer (`sequence.json`) only to start, or to find the feed again after losing it, at
//!   most once every 5 minutes; never polled;
//! - the numbered files in order, one at a time; at the end (a 404) wait at least 6 s and ask for
//!   the same number again, waiting longer each time (up to 30 s);
//! - keep the position ("persist your sequence"): Vigil saves it in `r2z2.json`, next to the
//!   settings, and goes on from it if it is under 10 minutes old;
//! - a 429 (`temporarily_blocked`) stops every R2Z2 request (limits.rs, apart from the zKillboard
//!   API queue).
//!
//! It runs only while an EVE client runs, a character's system is known, Online features is on,
//! and the overlay has not stepped aside for 5 minutes. Only kills in a system a character is in
//! are kept (live.rs, in memory, for the threat level's 2 hours); every other kill is dropped at
//! once, not stored and not logged.
//!
//! `Feed` is the schedule, plain data tested with given times; `run` is the thread.

use crate::live::Live;
use crate::online::{self, Client, NoAnswer, Why};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const POINTER: &str = "https://r2z2.zkillboard.com/ephemeral/sequence.json";

pub fn file_url(sequence: u64) -> String {
    format!("https://r2z2.zkillboard.com/ephemeral/{sequence}.json")
}

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// Between two files while catching up: 5 a second, well under R2Z2's 15.
pub const PACE: i64 = 200;
/// At the live edge (404): the first wait, growing ×1.5 to the last.
pub const EDGE_FIRST: i64 = 6 * SECOND;
pub const EDGE_LAST: i64 = 30 * SECOND;
/// After a failure (no answer, or an answer other than 200 or 404): doubling up to the last.
pub const FAIL_FIRST: i64 = 10 * SECOND;
pub const FAIL_LAST: i64 = 10 * MINUTE;
/// A saved position this recent is gone on from; older, the pointer is read.
pub const RESUME: i64 = 10 * MINUTE;
/// This long with no new file: the position is lost, and the pointer is read again.
pub const LOST: i64 = 10 * MINUTE;
/// The pointer is read at most this often.
pub const POINTER_GAP: i64 = 5 * MINUTE;
/// Files uploaded more than `RESUME` ago read in a row: too far behind, start again from the
/// pointer instead of catching up.
pub const BACKLOG: u32 = 300;
/// The overlay stepped aside this long: the feed stops.
pub const ASIDE_LONG: i64 = 5 * MINUTE;
/// The position is saved this often while reading.
const SAVE_EVERY: i64 = MINUTE;

/// The last file read, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub sequence: u64,
    /// ms since 1970.
    pub time: i64,
}

/// The next request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Pointer,
    File(u64),
}

/// What came back for a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Got {
    /// The file (or one that could not be read: skipped, so it never stops the ones after it),
    /// with zKillboard's upload time (ms).
    File { uploaded: i64 },
    /// 404: not there yet (the live edge).
    Missing,
    /// No answer, or any other status.
    Failed,
}

#[derive(Debug, Default)]
pub struct Feed {
    /// The file to read next; None: read the pointer.
    next: Option<u64>,
    /// Nothing before this time.
    at: i64,
    /// 404s and failures in a row.
    misses: u32,
    failures: u32,
    /// When a file last came (or reading started).
    moved: i64,
    pointer_at: Option<i64>,
    /// Old files read in a row (`BACKLOG`).
    old: u32,
    pub position: Option<Position>,
}

impl Feed {
    pub fn new(saved: Option<Position>) -> Feed {
        Feed { position: saved, ..Feed::default() }
    }

    /// Reading (re)starts: from the saved position if it is under 10 minutes old, else from the
    /// pointer.
    pub fn start(&mut self, now: i64) {
        self.next = self.position.filter(|p| now - p.time < RESUME).map(|p| p.sequence + 1);
        (self.at, self.moved, self.misses, self.failures, self.old) = (now, now, 0, 0, 0);
    }

    fn pointer_allowed(&self, now: i64) -> bool {
        self.pointer_at.is_none_or(|t| now - t >= POINTER_GAP)
    }

    /// The request to make now, if any.
    pub fn ask(&self, now: i64) -> Option<Ask> {
        if now < self.at {
            return None;
        }
        match self.next {
            None => self.pointer_allowed(now).then_some(Ask::Pointer),
            Some(_) if now - self.moved > LOST && self.pointer_allowed(now) => Some(Ask::Pointer),
            Some(n) => Some(Ask::File(n)),
        }
    }

    /// How long (ms) until something may be asked (at most a second, for the thread's sleep).
    pub fn wait(&self, now: i64) -> i64 {
        let pointer = match (self.next, self.pointer_at) {
            (None, Some(t)) => t + POINTER_GAP,
            _ => 0,
        };
        (self.at.max(pointer) - now).clamp(0, SECOND)
    }

    /// The pointer's answer (None: no usable answer). Going on from the newest of the pointer and
    /// where the feed is: never back.
    pub fn pointer(&mut self, now: i64, sequence: Option<u64>) {
        match sequence {
            Some(s) => {
                self.pointer_at = Some(now);
                self.next = Some(self.next.map_or(s, |n| n.max(s)));
                (self.moved, self.failures, self.misses, self.old, self.at) = (now, 0, 0, 0, now + PACE);
            }
            None => self.failed(now),
        }
    }

    /// The answer for file `n`.
    pub fn file(&mut self, now: i64, n: u64, got: Got) {
        if self.next != Some(n) {
            return;
        }
        match got {
            Got::File { uploaded } => {
                self.position = Some(Position { sequence: n, time: now });
                self.next = Some(n + 1);
                (self.moved, self.misses, self.failures, self.at) = (now, 0, 0, now + PACE);
                self.old = if now - uploaded > RESUME { self.old + 1 } else { 0 };
                if self.old >= BACKLOG {
                    // Too far behind: the newest kills matter, not the backlog.
                    (self.next, self.old) = (None, 0);
                }
            }
            Got::Missing => {
                let wait = (EDGE_FIRST as f64 * 1.5f64.powi(self.misses.min(10) as i32)) as i64;
                self.at = now + wait.min(EDGE_LAST);
                self.misses += 1;
            }
            Got::Failed => self.failed(now),
        }
    }

    fn failed(&mut self, now: i64) {
        self.at = now + (FAIL_FIRST << self.failures.min(10)).min(FAIL_LAST);
        self.failures += 1;
    }
}

/// Reads only while every condition holds.
pub fn wanted(online: bool, clients: bool, systems: bool, aside_for: Option<i64>) -> bool {
    online && clients && systems && aside_for.is_none_or(|t| t < ASIDE_LONG)
}

/// One file of the feed: the upload time (s), and the system and kill in the form the threat
/// level reads (zKillboard's kill list: the ESI killmail with zKillboard's `zkb` beside it).
#[derive(Debug)]
pub struct FeedFile {
    pub uploaded: i64,
    pub system: Option<u32>,
    body: serde_json::Value,
}

pub fn read_file(body: &str) -> Option<FeedFile> {
    let body: serde_json::Value = serde_json::from_str(body).ok()?;
    let uploaded = body.get("uploaded_at")?.as_i64()?;
    let system = body.pointer("/esi/solar_system_id").and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok());
    Some(FeedFile { uploaded, system, body })
}

impl FeedFile {
    /// The kill, read by the same code as zKillboard's lists (threat::parse_zkill).
    pub fn kill(&self) -> Option<threat::Kill> {
        let mut kill = self.body.get("esi")?.clone();
        if let Some(zkb) = self.body.get("zkb") {
            kill.as_object_mut()?.insert("zkb".into(), zkb.clone());
        }
        threat::parse_zkill(&serde_json::Value::Array(vec![kill]).to_string())?.pop()
    }
}

/// The pointer's `{"sequence": N}`.
pub fn read_pointer(body: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(body).ok()?.get("sequence")?.as_u64()
}

// ---- the position on disk ------------------------------------------------------------------------

pub fn load(path: &Path) -> Option<Position> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn save(path: &Path, position: Option<Position>) {
    if let Some(p) = position {
        let _ = std::fs::write(path, serde_json::to_string(&p).unwrap_or_default());
    }
}

/// The position and its file, for the save when Vigil quits.
static LAST: Mutex<Option<(PathBuf, Position)>> = Mutex::new(None);

/// Saves the position when Vigil quits.
pub fn save_on_quit() {
    if let Some((path, p)) = LAST.lock().ok().and_then(|l| l.clone()) {
        save(&path, Some(p));
    }
}

// ---- the thread ----------------------------------------------------------------------------------

fn now_ms() -> i64 {
    crate::limits::now_ms()
}

/// One request: `Ok(status, body)`, or `Err` when nothing was sent or taken in (Online features
/// off, or R2Z2 paused after a 429: asked again later).
fn get(client: &Client, url: &str) -> Result<(u16, String), ()> {
    match client.get(url).send(Why::Background) {
        Ok(r) => Ok((r.status, r.body)),
        Err(NoAnswer::Failed) => Ok((0, String::new())),
        Err(NoAnswer::Off | NoAnswer::Busy) => Err(()),
    }
}

/// Reads the feed for the life of the app. `aside`: the overlay steps aside now.
pub fn run(live: Arc<Mutex<Live>>, path: PathBuf, aside: impl Fn() -> bool + Send + 'static) {
    std::thread::Builder::new()
        .name("vigil-r2z2".into())
        .spawn(move || {
            let Some(client) = Client::new() else { return };
            let mut feed = Feed::new(load(&path));
            // 0: checked and saved at once (times are ms since 1970, so `now - 0` cannot overflow).
            let (mut reading, mut clients, mut checked, mut saved) = (false, false, 0, 0);
            let mut aside_since: Option<i64> = None;
            loop {
                let now = now_ms();
                if now - checked >= 5 * SECOND {
                    clients = !crate::clients::snapshot().list.is_empty();
                    checked = now;
                }
                aside_since = if aside() { Some(aside_since.unwrap_or(now)) } else { None };
                let systems = live.lock().map(|l| !l.here_ids().is_empty()).unwrap_or(false);
                let want = wanted(online::on(), clients, systems, aside_since.map(|t| now - t));
                if want != reading {
                    if want {
                        feed.start(now);
                    } else {
                        save(&path, feed.position);
                    }
                    reading = want;
                }
                if !reading {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
                if now - saved >= SAVE_EVERY {
                    save(&path, feed.position);
                    saved = now;
                    // Dev builds only: where the feed is, nothing about any kill.
                    #[cfg(debug_assertions)]
                    eprintln!("r2z2: at {:?}", feed.position.map(|p| p.sequence));
                }
                let Some(ask) = feed.ask(now) else {
                    std::thread::sleep(Duration::from_millis(feed.wait(now).max(50) as u64));
                    continue;
                };
                let url = match ask {
                    Ask::Pointer => POINTER.to_owned(),
                    Ask::File(n) => file_url(n),
                };
                let Ok((status, body)) = get(&client, &url) else {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                };
                let now = now_ms();
                match ask {
                    Ask::Pointer => feed.pointer(now, (status == 200).then(|| read_pointer(&body)).flatten()),
                    Ask::File(n) => {
                        let got = match status {
                            200 => {
                                let file = read_file(&body);
                                if let Some(f) = &file {
                                    take(&live, f, now, online::on());
                                }
                                Got::File { uploaded: file.map_or(now, |f| f.uploaded * 1000) }
                            }
                            404 => Got::Missing,
                            _ => Got::Failed,
                        };
                        feed.file(now, n, got);
                    }
                }
                if let (Some(p), Ok(mut last)) = (feed.position, LAST.lock()) {
                    *last = Some((path.clone(), p));
                }
            }
        })
        .expect("start the R2Z2 thread");
}

/// Keeps the file's kill if a character is in its system (and Online features is still on);
/// anything else is dropped here.
fn take(live: &Mutex<Live>, file: &FeedFile, now: i64, online: bool) {
    let Ok(mut l) = live.lock() else { return };
    let Some(system) = file.system.filter(|s| online && l.here_ids().contains(s)) else { return };
    if let Some(kill) = file.kill() {
        l.add_live_kill(system, kill, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_798_830_000_000; // 2027-01-01 19:00:00 UTC

    fn reading(saved: Option<Position>) -> Feed {
        let mut f = Feed::new(saved);
        f.start(T0);
        f
    }

    #[test]
    fn reads_files_in_order_from_the_pointer() {
        let mut f = reading(None);
        assert_eq!(f.ask(T0), Some(Ask::Pointer), "no saved position: the pointer");
        f.pointer(T0, Some(5000));
        assert_eq!(f.ask(T0), None, "paced");
        assert_eq!(f.ask(T0 + PACE), Some(Ask::File(5000)));
        f.file(T0 + PACE, 5000, Got::File { uploaded: T0 });
        assert_eq!(f.ask(T0 + 2 * PACE), Some(Ask::File(5001)), "then the next number");
        f.file(T0 + 2 * PACE, 4000, Got::File { uploaded: T0 });
        assert_eq!(f.ask(T0 + 3 * PACE), Some(Ask::File(5001)), "an answer for another number changes nothing");
        assert_eq!(f.position, Some(Position { sequence: 5000, time: T0 + PACE }));
    }

    #[test]
    fn a_404_waits_at_least_6_s_and_asks_for_the_same_number_longer_each_time() {
        let mut f = reading(Some(Position { sequence: 99, time: T0 - MINUTE }));
        assert_eq!(f.ask(T0), Some(Ask::File(100)), "a recent position: gone on from, no pointer");
        let mut t = T0;
        let mut waits = vec![];
        for _ in 0..8 {
            f.file(t, 100, Got::Missing);
            let next = (t..).step_by(100).find(|&x| f.ask(x).is_some()).unwrap();
            waits.push(next - t);
            assert_eq!(f.ask(next), Some(Ask::File(100)), "the same number, never skipped");
            t = next;
        }
        assert_eq!(waits[0], EDGE_FIRST);
        assert!(waits.windows(2).all(|w| w[1] >= w[0]), "longer each time: {waits:?}");
        assert_eq!(*waits.last().unwrap(), EDGE_LAST, "up to 30 s");
        f.file(t, 100, Got::File { uploaded: t });
        f.file(t + PACE, 101, Got::Missing);
        assert_eq!(f.ask(t + PACE + EDGE_FIRST), Some(Ask::File(101)), "a file resets the wait");
    }

    #[test]
    fn the_pointer_is_read_only_to_start_or_when_lost() {
        let mut f = reading(None);
        f.pointer(T0, Some(10));
        let mut t = T0;
        let mut pointers = 0;
        // 30 minutes at the live edge with no file at all.
        while t < T0 + 30 * MINUTE {
            match f.ask(t) {
                Some(Ask::Pointer) => {
                    pointers += 1;
                    f.pointer(t, Some(10));
                }
                Some(Ask::File(n)) => f.file(t, n, Got::Missing),
                None => {}
            }
            t += 100;
        }
        assert!((2..=4).contains(&pointers), "lost after 10 minutes, then at most every 5: {pointers}");
        // Files coming: never the pointer.
        let mut f = reading(None);
        f.pointer(T0, Some(10));
        let mut t = T0;
        let mut n = 10;
        while t < T0 + HOUR {
            match f.ask(t) {
                Some(Ask::Pointer) => panic!("pointer read while files come"),
                Some(Ask::File(m)) => {
                    // A new file every 3 s.
                    let there = 10 + ((t - T0) / (3 * SECOND)) as u64;
                    f.file(t, m, if m <= there { Got::File { uploaded: t } } else { Got::Missing });
                    n = m;
                }
                None => {}
            }
            t += 100;
        }
        assert!(n > 1000, "kept up: {n}");
        // A failed pointer is asked again after the failure wait, not in a loop.
        let mut f = reading(None);
        f.pointer(T0, None);
        assert_eq!(f.ask(T0 + FAIL_FIRST - 1), None);
        assert_eq!(f.ask(T0 + FAIL_FIRST), Some(Ask::Pointer));
    }

    const HOUR: i64 = 60 * MINUTE;

    #[test]
    fn an_old_position_or_a_long_backlog_starts_again_from_the_pointer() {
        let f = reading(Some(Position { sequence: 99, time: T0 - RESUME }));
        assert_eq!(f.ask(T0), Some(Ask::Pointer), "10 minutes old: the pointer");
        let mut f = reading(Some(Position { sequence: 99, time: T0 - MINUTE }));
        let mut t = T0 + 6 * MINUTE; // pointer allowed again
        f.pointer_at = Some(T0 - 6 * MINUTE);
        for i in 0..BACKLOG as u64 {
            assert_eq!(f.ask(t), Some(Ask::File(100 + i)));
            f.file(t, 100 + i, Got::File { uploaded: t - 20 * MINUTE });
            t += PACE;
        }
        assert_eq!(f.ask(t), Some(Ask::Pointer), "300 old files in a row: back to the pointer");
        f.pointer(t, Some(90_000));
        assert_eq!(f.ask(t + PACE), Some(Ask::File(90_000)));
        // Recent files in between reset the count.
        let mut f = reading(Some(Position { sequence: 0, time: T0 }));
        for i in 1..=(2 * BACKLOG as u64) {
            let old = if i % 100 == 0 { 0 } else { 20 * MINUTE };
            f.file(T0, i, Got::File { uploaded: T0 - old });
        }
        assert_eq!(f.next, Some(2 * BACKLOG as u64 + 1));
    }

    #[test]
    fn failures_back_off() {
        let mut f = reading(Some(Position { sequence: 1, time: T0 }));
        let mut t = T0;
        let mut last = 0;
        for _ in 0..12 {
            f.file(t, 2, Got::Failed);
            let wait = f.at - t;
            assert!(wait >= last && (FAIL_FIRST..=FAIL_LAST).contains(&wait));
            last = wait;
            t = f.at;
        }
        assert_eq!(last, FAIL_LAST);
    }

    #[test]
    fn runs_only_while_online_with_a_client_and_a_known_system() {
        assert!(wanted(true, true, true, None));
        assert!(!wanted(false, true, true, None), "Online features off");
        assert!(!wanted(true, false, true, None), "no EVE client");
        assert!(!wanted(true, true, false, None), "no known system");
        assert!(wanted(true, true, true, Some(ASIDE_LONG - 1)));
        assert!(!wanted(true, true, true, Some(ASIDE_LONG)), "stepped aside for 5 minutes");
    }

    /// An invented file in R2Z2's format (invented IDs).
    fn file_json(seq: u64, killmail: u64, system: u32, minute: u32, npc: bool) -> String {
        format!(
            r#"{{"killmail_id":{killmail},"hash":"x","esi":{{"killmail_id":{killmail},"killmail_time":"2027-01-01T18:{minute:02}:00Z","solar_system_id":{system},
            "attackers":[{{"character_id":90000101,"corporation_id":98000101,"alliance_id":99000101,"final_blow":true}}],
            "victim":{{"character_id":90000201,"corporation_id":98000201,"ship_type_id":587}}}},
            "zkb":{{"locationID":40000001,"npc":{npc},"solo":true}},"uploaded_at":1798830000,"sequence_id":{seq}}}"#
        )
    }

    #[test]
    fn a_feed_file_reads_like_a_zkillboard_kill() {
        let f = read_file(&file_json(7, 555, 31000005, 50, false)).unwrap();
        assert_eq!((f.uploaded, f.system), (1_798_830_000, Some(31000005)));
        let k = f.kill().unwrap();
        assert_eq!((k.id, k.time, k.victim_ship, k.npc, k.location), (555, T0 - 10 * MINUTE, Some(587), false, Some(40000001)));
        assert_eq!(k.attackers[0].corp, Some(98000101));
        assert!(read_file("<html>").is_none());
        assert_eq!(read_pointer(r#"{"sequence":101260825}"#), Some(101260825));
    }

    #[test]
    fn only_kills_where_a_character_is_are_kept_once_and_make_danger() {
        let live = Mutex::new(Live::default());
        live.lock().unwrap().want_here([31000005]);
        let now = T0;
        take(&live, &read_file(&file_json(1, 900, 30000142, 55, false)).unwrap(), now, true);
        assert!(matches!(live.lock().unwrap().here_kills(30000142), threat::Kills::Waiting), "elsewhere: dropped");
        assert!(matches!(live.lock().unwrap().here_kills(31000005), threat::Kills::Waiting));
        take(&live, &read_file(&file_json(2, 902, 31000005, 56, false)).unwrap(), now, false);
        assert!(matches!(live.lock().unwrap().here_kills(31000005), threat::Kills::Waiting), "Online features off: dropped");
        take(&live, &read_file(&file_json(3, 901, 31000005, 55, false)).unwrap(), now, true);
        take(&live, &read_file(&file_json(4, 901, 31000005, 55, false)).unwrap(), now, true);
        let l = live.lock().unwrap();
        let threat::Kills::List(kills) = l.here_kills(31000005) else { panic!("kept") };
        assert_eq!(kills.len(), 1, "the same killmail under two sequence numbers counts once");
        let a = threat::assess(l.here_kills(31000005), None, &threat::Side::default(), now);
        assert_eq!(a.level, threat::Level::Danger, "a kill 5 minutes ago, through the same rule");
    }
}
