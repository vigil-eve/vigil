//! The intel board (milestone 6 step 2, docs/design/INTEL.md): reports from the pilot's intel
//! channels that matter to their characters right now.
//!
//! A chat line from a chosen channel (EVE System lines aside) is read by the intel reader
//! (crates/intel). Duplicates seen by several characters within 5 s count once. Silenced
//! systems are left out. Each system gets its gate jumps to each character (in J-space only
//! "in your system"), and the report shows while one of its systems is within the danger zone
//! of a character. It is about the main when the main is in range, else the nearest alt. A
//! report lasts 10 min from the time on its line; a clear report ends the hostile reports for
//! its systems. Lines already in the logs at start-up come in as read (never spoken).
//!
//! What was said (pilot names included) is kept in memory only while the report lasts:
//! never written anywhere (decided 2026-12-13).
//!
//! Voice (step 5): a new report is said once, about the same character as on screen. A hostile
//! report on a system already said in the last 60 s, and not closer, stays quiet. A clear is
//! said only when it ended a hostile report. Start-up lines are never said.

use log_reader::{clean, Kind, TailEvent};
use rules::Deduper;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use crate::map::{Map, Space};

/// How long a report shows.
pub const LIFE_MS: i64 = 10 * 60 * 1000;
/// The same line from several characters within this long counts once.
const SAME_LINE: Duration = Duration::from_secs(5);
/// A system said this recently is not said again unless it came closer.
pub const REPEAT_MS: i64 = 60_000;

/// What the voice says for a new report: hostile or clear, how far, about the main or an alt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Say {
    pub clear: bool,
    pub jumps: u32,
    pub main: bool,
}

/// The settings the board follows (Settings › Intel, and the main character).
#[derive(Debug, Clone, Default)]
pub struct IntelSettings {
    pub channels: Vec<String>,
    pub zone: u32,
    pub words: intel::Words,
    pub silenced: Vec<String>,
    pub main: Option<String>,
}

impl IntelSettings {
    pub fn of(s: &crate::settings::Settings) -> IntelSettings {
        IntelSettings {
            channels: s.intel_channels.clone(),
            zone: s.danger_zone.clamp(1, 10),
            words: intel::Words { clear: s.clear_words.clone(), ignore: s.ignore_words.clone() },
            silenced: s.silenced_systems.clone(),
            main: s.main.clone(),
        }
    }
}

/// The intel reader's words, built once.
fn dictionary() -> &'static intel::Dictionary {
    static DICT: OnceLock<intel::Dictionary> = OnceLock::new();
    DICT.get_or_init(|| {
        intel::Dictionary::from_json(include_str!("../../data/sde/vigil_intel_dictionary.json"), crate::map::WORMHOLES)
            .expect("built-in intel dictionary")
    })
}

/// One system of a report, for the character it is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spot {
    pub system: String,
    /// Gate jumps from that character (0: in the same system).
    pub jumps: u32,
    pub character: String,
    pub main: bool,
}

/// A report as the windows get it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    pub id: u64,
    /// The time on the line (ms).
    pub at: i64,
    pub channel: String,
    /// Who said it, and what (memory only).
    pub reporter: String,
    pub text: String,
    pub clear: bool,
    pub count: Option<u32>,
    pub ships: Vec<(String, u32)>,
    pub tags: Vec<String>,
    /// The systems within the danger zone, nearest first.
    pub spots: Vec<Spot>,
    /// Read from the logs at start-up: shown, never spoken.
    pub quiet: bool,
}

struct Held {
    id: u64,
    at: i64,
    channel: String,
    reporter: String,
    report: intel::Report,
    quiet: bool,
    /// New and not yet weighed for the voice.
    pending: bool,
    /// A clear that ended a hostile report.
    ended: bool,
}

#[derive(Default)]
pub struct Board {
    dedupe: Option<Deduper>,
    held: Vec<Held>,
    next_id: u64,
    /// Systems near the characters (for short names), worked out on every refresh.
    nearby: Vec<String>,
    shown: Vec<Shown>,
    changed: bool,
    /// Each system last said: when, and how far.
    last_said: HashMap<String, (i64, u32)>,
    /// What the voice should say, oldest first (taken by the log loop).
    said: Vec<Say>,
}

/// Where each character is: name and system.
pub type Positions = [(String, String)];

impl Board {
    /// A chat line from the logs. Returns true when it became a report.
    pub fn feed(&mut self, e: &TailEvent, s: &IntelSettings, now_ms: i64) -> bool {
        if e.kind != Kind::Chat || e.line.sender.as_deref() == Some("EVE System") {
            return false;
        }
        let Some(channel) = e.channel.as_deref().filter(|c| s.channels.iter().any(|x| x.eq_ignore_ascii_case(c))) else {
            return false;
        };
        let at = e.line.time.unix_seconds() * 1000;
        if now_ms - at > LIFE_MS {
            return false;
        }
        if !self.dedupe.get_or_insert_with(|| Deduper::new(SAME_LINE)).is_new(e) {
            return false;
        }
        let text = clean(&e.line.message).text;
        let Some(mut report) = dictionary().read(&text, &s.words, &self.nearby) else { return false };
        report.systems.retain(|sys| !s.silenced.iter().any(|x| x.trim().eq_ignore_ascii_case(sys)));
        if report.systems.is_empty() {
            return false;
        }
        let mut ended = false;
        if report.clear {
            // A clear ends the hostile reports for its systems.
            for h in &mut self.held {
                if !h.report.clear {
                    let before = h.report.systems.len();
                    h.report.systems.retain(|sys| !report.systems.contains(sys));
                    ended |= h.report.systems.len() < before;
                }
            }
            self.held.retain(|h| !h.report.systems.is_empty());
        }
        self.next_id += 1;
        self.held.push(Held {
            id: self.next_id,
            at,
            channel: channel.to_owned(),
            reporter: e.line.sender.clone().unwrap_or_default(),
            report,
            quiet: e.backlog,
            pending: !e.backlog,
            ended,
        });
        self.changed = true;
        true
    }

    /// Ages the reports out and works their distances out again. True when what shows changed.
    pub fn refresh(&mut self, positions: &Positions, s: &IntelSettings, now_ms: i64) -> bool {
        self.held.retain(|h| now_ms - h.at <= LIFE_MS);
        let map = Map::get();
        let zone = s.zone;
        // Each character's distances, k-space by gates; a J-space character only its system.
        let reach: Vec<(&str, HashMap<String, u32>)> = positions
            .iter()
            .map(|(who, sys)| {
                let mut d = HashMap::new();
                match map.system(sys) {
                    Some(info) if info.space == Space::K => {
                        for (id, jumps) in map.within(&[info.id], zone) {
                            if let Some(n) = map.by_id(id) {
                                d.insert(n.name.clone(), jumps);
                            }
                        }
                    }
                    _ => {
                        d.insert(sys.clone(), 0);
                    }
                }
                (who.as_str(), d)
            })
            .collect();
        let mut nearby: Vec<String> = reach.iter().flat_map(|(_, d)| d.keys().cloned()).collect();
        nearby.sort();
        nearby.dedup();
        self.nearby = nearby;

        let main = s
            .main
            .as_deref()
            .filter(|m| positions.iter().any(|(w, _)| w == m))
            .or_else(|| positions.iter().map(|(w, _)| w.as_str()).min());
        let spot = |system: &str| -> Option<Spot> {
            let near = |who: &str| reach.iter().find(|(w, _)| *w == who).and_then(|(_, d)| d.get(system).copied());
            if let Some(m) = main {
                if let Some(jumps) = near(m) {
                    return Some(Spot { system: system.to_owned(), jumps, character: m.to_owned(), main: true });
                }
            }
            reach
                .iter()
                .filter_map(|(w, d)| d.get(system).map(|j| (*j, *w)))
                .min()
                .map(|(jumps, who)| Spot { system: system.to_owned(), jumps, character: who.to_owned(), main: false })
        };
        let spots_of: HashMap<u64, Vec<Spot>> = self
            .held
            .iter()
            .map(|h| {
                let mut spots: Vec<Spot> = h.report.systems.iter().filter_map(|sys| spot(sys)).collect();
                spots.sort_by_key(|p| p.jumps);
                (h.id, spots)
            })
            .collect();
        // The voice: each new report once, about the main's system if in range, else the nearest.
        for h in self.held.iter_mut().filter(|h| h.pending) {
            h.pending = false;
            let Some(p) = spots_of.get(&h.id).and_then(|s| s.iter().find(|p| p.main).or(s.first())) else { continue };
            if h.report.clear {
                if h.ended {
                    self.said.push(Say { clear: true, jumps: p.jumps, main: p.main });
                }
                continue;
            }
            let recent = self.last_said.get(&p.system).is_some_and(|&(t, j)| h.at - t < REPEAT_MS && p.jumps >= j);
            if !recent {
                self.last_said.insert(p.system.clone(), (h.at, p.jumps));
                self.said.push(Say { clear: false, jumps: p.jumps, main: p.main });
            }
        }
        let mut shown: Vec<Shown> = self
            .held
            .iter()
            .filter_map(|h| {
                let spots = spots_of.get(&h.id).cloned().unwrap_or_default();
                if spots.is_empty() {
                    return None;
                }
                Some(Shown {
                    id: h.id,
                    at: h.at,
                    channel: h.channel.clone(),
                    reporter: h.reporter.clone(),
                    text: h.report.text.clone(),
                    clear: h.report.clear,
                    count: h.report.count,
                    ships: h.report.ships.clone(),
                    tags: h.report.tags.clone(),
                    spots,
                    quiet: h.quiet,
                })
            })
            .collect();
        shown.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
        let changed = self.changed || shown != self.shown;
        self.changed = false;
        self.shown = shown;
        changed
    }

    pub fn shown(&self) -> &[Shown] {
        &self.shown
    }

    /// What the voice should say since the last call.
    pub fn take_said(&mut self) -> Vec<Say> {
        std::mem::take(&mut self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_reader::{EveTime, LogLine};
    use std::path::Path;
    use std::sync::Arc;

    // Systems are CCP's public names; channels, characters and pilots are invented.
    // Tama and Nourvukaiken are in The Citadel:
    // Tama - Nourvukaiken is 1 jump; Amarr is far away (Jita is within 5 jumps of Tama).

    const T0: i64 = 1_796_148_005_000;

    fn line(channel: &str, listener: &str, sender: &str, text: &str, at_ms: i64, backlog: bool) -> TailEvent {
        let secs = at_ms / 1000;
        TailEvent {
            path: Arc::from(Path::new("Chatlogs/x.txt")),
            kind: Kind::Chat,
            character: Some(listener.into()),
            character_id: None,
            channel: Some(channel.into()),
            line: LogLine { time: eve_time(secs), tag: None, sender: Some(sender.into()), message: text.into() },
            signal: None,
            backlog,
        }
    }

    /// Seconds since 1970 as a log line's time (UTC), by the civil-from-days rule.
    fn eve_time(secs: i64) -> EveTime {
        let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        EveTime { year: year as u16, month: month as u8, day: day as u8, hour: (rest / 3600) as u8, minute: (rest % 3600 / 60) as u8, second: (rest % 60) as u8 }
    }

    #[test]
    fn eve_time_helper_round_trips() {
        assert_eq!(eve_time(T0 / 1000).unix_seconds(), T0 / 1000);
    }

    fn settings() -> IntelSettings {
        IntelSettings {
            channels: vec!["Test Intel North".into()],
            zone: 5,
            words: intel::Words { clear: vec!["clr".into(), "clear".into(), "nv".into()], ignore: vec!["status".into(), "?".into()] },
            silenced: vec![],
            main: Some("Test Pilot Alpha".into()),
        }
    }

    fn at(system: &str) -> Vec<(String, String)> {
        vec![("Test Pilot Alpha".into(), system.into())]
    }

    fn fed(b: &mut Board, s: &IntelSettings, pos: &Positions, text: &str, t: i64) -> bool {
        b.refresh(pos, s, t);
        let ok = b.feed(&line("Test Intel North", "Test Pilot Alpha", "Test Scout One", text, t, false), s, t);
        b.refresh(pos, s, t);
        ok
    }

    #[test]
    fn only_chosen_channels_and_not_eve_system() {
        let s = settings();
        let mut b = Board::default();
        b.refresh(&at("Tama"), &s, T0);
        assert!(!b.feed(&line("Test Fleet Chat", "Test Pilot Alpha", "Test Scout One", "Tama +3", T0, false), &s, T0));
        assert!(!b.feed(&line("Test Intel North", "Test Pilot Alpha", "EVE System", "Tama +3", T0, false), &s, T0));
        assert!(b.feed(&line("test intel north", "Test Pilot Alpha", "Test Scout One", "Tama +3", T0, false), &s, T0), "any case");
    }

    #[test]
    fn the_same_line_from_two_characters_counts_once() {
        let s = settings();
        let mut b = Board::default();
        let pos = vec![("Test Pilot Alpha".to_string(), "Tama".to_string()), ("Test Pilot Bravo".to_string(), "Tama".to_string())];
        b.refresh(&pos, &s, T0);
        assert!(b.feed(&line("Test Intel North", "Test Pilot Alpha", "Test Scout One", "Tama +3", T0, false), &s, T0));
        assert!(!b.feed(&line("Test Intel North", "Test Pilot Bravo", "Test Scout One", "Tama +3", T0 + 2000, false), &s, T0));
        b.refresh(&pos, &s, T0);
        assert_eq!(b.shown().len(), 1);
    }

    #[test]
    fn inside_the_zone_shown_outside_not_and_who_it_is_about() {
        let s = settings();
        let mut b = Board::default();
        assert!(fed(&mut b, &s, &at("Tama"), "Nourvukaiken +2", T0));
        let r = &b.shown()[0];
        assert_eq!((r.spots[0].system.as_str(), r.spots[0].jumps, r.spots[0].main), ("Nourvukaiken", 1, true));
        assert_eq!(r.count, Some(2));
        assert_eq!(r.text, "Nourvukaiken +2");
        // Amarr is far from Tama: read, but not shown.
        assert!(fed(&mut b, &s, &at("Tama"), "Amarr +40", T0 + 1000));
        assert_eq!(b.shown().len(), 1);
        // The main far away, an alt near: the nearest alt.
        let pos = vec![("Test Pilot Alpha".to_string(), "Amarr".to_string()), ("Test Pilot Bravo".to_string(), "Tama".to_string())];
        b.refresh(&pos, &s, T0 + 2000);
        let r = b.shown().iter().find(|r| r.spots[0].system == "Nourvukaiken").unwrap();
        assert_eq!((r.spots[0].character.as_str(), r.spots[0].main), ("Test Pilot Bravo", false));
        // And the Amarr report is now in range, about the main there.
        let r = b.shown().iter().find(|r| r.spots[0].system == "Amarr").unwrap();
        assert_eq!((r.spots[0].character.as_str(), r.spots[0].jumps, r.spots[0].main), ("Test Pilot Alpha", 0, true));
    }

    #[test]
    fn distances_follow_the_characters() {
        let s = settings();
        let mut b = Board::default();
        fed(&mut b, &s, &at("Tama"), "Nourvukaiken +2", T0);
        assert_eq!(b.shown()[0].spots[0].jumps, 1);
        assert!(b.refresh(&at("Nourvukaiken"), &s, T0 + 5000), "the main jumped: changed");
        assert_eq!(b.shown()[0].spots[0].jumps, 0);
        assert!(!b.refresh(&at("Nourvukaiken"), &s, T0 + 6000), "nothing new");
        b.refresh(&at("Amarr"), &s, T0 + 7000);
        assert!(b.shown().is_empty(), "out of range now");
    }

    #[test]
    fn silenced_systems_and_clear_reports() {
        let mut s = settings();
        s.silenced = vec![" tama ".into()];
        let mut b = Board::default();
        assert!(!fed(&mut b, &s, &at("Tama"), "Tama +5", T0), "silenced");
        s.silenced.clear();
        fed(&mut b, &s, &at("Tama"), "Tama +5", T0);
        fed(&mut b, &s, &at("Tama"), "Nourvukaiken 2 sabre", T0 + 1000);
        assert_eq!(b.shown().len(), 2);
        fed(&mut b, &s, &at("Tama"), "Tama clr", T0 + 2000);
        let left: Vec<(bool, &str)> = b.shown().iter().map(|r| (r.clear, r.spots[0].system.as_str())).collect();
        assert_eq!(left, [(true, "Tama"), (false, "Nourvukaiken")], "the Tama report ended; the clear shows");
    }

    #[test]
    fn reports_last_ten_minutes() {
        let s = settings();
        let mut b = Board::default();
        fed(&mut b, &s, &at("Tama"), "Tama +5", T0);
        assert!(!b.refresh(&at("Tama"), &s, T0 + LIFE_MS));
        assert!(b.refresh(&at("Tama"), &s, T0 + LIFE_MS + 1), "gone after 10 min");
        assert!(b.shown().is_empty());
        // A line older than 10 min is not read at all.
        assert!(!b.feed(&line("Test Intel North", "Test Pilot Alpha", "Test Scout One", "Tama +1", T0, false), &s, T0 + LIFE_MS + 5000));
    }

    #[test]
    fn start_up_lines_are_quiet() {
        let s = settings();
        let mut b = Board::default();
        b.refresh(&at("Tama"), &s, T0);
        assert!(b.feed(&line("Test Intel North", "Test Pilot Alpha", "Test Scout One", "Tama +3", T0 - 60_000, true), &s, T0));
        b.refresh(&at("Tama"), &s, T0);
        assert!(b.shown()[0].quiet);
    }

    #[test]
    fn j_space_only_in_your_system() {
        let s = settings();
        let mut b = Board::default();
        assert!(fed(&mut b, &s, &at("J114712"), "J114712 2 loki", T0));
        assert_eq!(b.shown()[0].spots[0].jumps, 0);
        fed(&mut b, &s, &at("J114712"), "J100001 +3", T0 + 1000);
        assert_eq!(b.shown().len(), 1, "another hole: no distance by gates");
    }

    #[test]
    fn what_the_voice_says() {
        let s = settings();
        let mut b = Board::default();
        let pos = vec![("Test Pilot Alpha".to_string(), "Amarr".to_string()), ("Test Pilot Bravo".to_string(), "Tama".to_string())];
        let feed = |b: &mut Board, text: &str, t: i64| {
            b.refresh(&pos, &s, t);
            b.feed(&line("Test Intel North", "Test Pilot Bravo", "Test Scout One", text, t, false), &s, t);
            b.refresh(&pos, &s, t);
            b.take_said()
        };
        // About the alt near Tama: one jump away.
        assert_eq!(feed(&mut b, "Nourvukaiken +3", T0), [Say { clear: false, jumps: 1, main: false }]);
        // The same system again within 60 s, not closer: quiet (still shown).
        assert_eq!(feed(&mut b, "Nourvukaiken +4", T0 + 20_000), []);
        assert_eq!(b.shown().len(), 2);
        // Closer: said again.
        assert_eq!(feed(&mut b, "Tama +4", T0 + 30_000), [Say { clear: false, jumps: 0, main: false }]);
        // After 60 s: said again.
        assert_eq!(feed(&mut b, "Nourvukaiken +2", T0 + 90_000), [Say { clear: false, jumps: 1, main: false }]);
        // A clear that ends a hostile report is said; a clear for a quiet system is not.
        assert_eq!(feed(&mut b, "Nourvukaiken clr", T0 + 100_000), [Say { clear: true, jumps: 1, main: false }]);
        assert_eq!(feed(&mut b, "Kedama clr", T0 + 110_000), []);
        // About the main when it is in range.
        assert_eq!(feed(&mut b, "Amarr 2 sabre", T0 + 120_000), [Say { clear: false, jumps: 0, main: true }]);
        // Out of range: nothing said.
        assert_eq!(feed(&mut b, "Jita +5", T0 + 130_000).len(), 1, "Jita is near Tama");
        assert_eq!(feed(&mut b, "Hek +5", T0 + 140_000), [], "Hek is far from both");
    }

    #[test]
    fn start_up_lines_are_never_said() {
        let s = settings();
        let mut b = Board::default();
        b.refresh(&at("Tama"), &s, T0);
        b.feed(&line("Test Intel North", "Test Pilot Alpha", "Test Scout One", "Tama +3", T0 - 60_000, true), &s, T0);
        b.refresh(&at("Tama"), &s, T0);
        assert!(b.take_said().is_empty());
    }

    #[test]
    fn short_names_inside_the_zone() {
        let s = settings();
        let mut b = Board::default();
        // "Nourv" fits one system near Tama.
        assert!(fed(&mut b, &s, &at("Tama"), "nourv +2", T0));
        assert_eq!(b.shown()[0].spots[0].system, "Nourvukaiken");
    }
}
