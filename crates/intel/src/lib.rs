//! Vigil's intel reader (milestone 6 step 1): one chat line from an intel channel into a report.
//!
//! EVE's chat logs keep no links, only plain text, so systems are found by name:
//! - whole names, any case, multi-word ("Old Man Star") and dashed ("O-PNSN", also typed
//!   "OPNSN");
//! - an abbreviation of 3 or more characters ("1dq" for 1DQ1-A) only when it fits exactly one of
//!   the systems near the pilot's characters (the caller gives that list).
//!
//! A line with no system is chatter: no report. The pilot's ignore words drop a line (a word
//! that is only punctuation, like "?", matches anywhere); clear words make it a clear report.
//! A count ("+3", or a lone "5"), ships and ship groups ("2 loki", "loki x2", "2x loki") and
//! shorthand tags (camp, bubble, cyno…) are picked up too. The cleaned text is kept so the
//! pilot can read what was said; the app holds it only while the report lasts and never
//! stores it (decided 2026-12-13).
//!
//! Plain logic, no network, no files: the app gives the dictionary's text.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// System names that are also ordinary words in chat ("half", "reset", "toon"): they count
/// only when the line also has an intel cue (a count, a ship, a shorthand tag or a clear
/// word), so "half the time it works" is not a report from Half. Checked against real chat
/// logs on 2026-12-13 (counts only): these were the words matched most often in plain chat.
pub const WORD_NAMES: &[&str] = &[
    "access", "adroit", "ala", "alf", "ami", "amo", "ana", "ane", "arena", "bar", "bei", "cat", "celerity", "col",
    "couth", "dal", "decorum", "dour", "equity", "erudite", "exit", "forte", "gallant", "gare", "gateway", "gens",
    "gid", "hai", "half", "ham", "hare", "hier", "ides", "jan", "lang", "lazer", "lenity", "lor", "lour", "lustre",
    "mai", "manifest", "mara", "martha", "mettle", "minin", "mod", "mora", "ned", "nein", "ney", "obe", "odin", "ono",
    "pain", "parses", "parts", "pasha", "polaris", "pout", "prism", "rand", "repute", "reset", "rigor", "sagacity",
    "slays", "solemn", "sota", "tar", "tenacity", "tew", "toon", "triumph", "upt", "utopia", "vale", "valiance",
    "van", "venerate", "weld", "yong", "zet",
];

/// Shortest abbreviation matched against nearby systems.
pub const MIN_ABBREV: usize = 3;
/// Longest name looked for, in words (ship names have up to 5).
const MAX_WORDS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Systems named, in the order said (the names as CCP writes them).
    pub systems: Vec<String>,
    /// A clear report (a clear word was used).
    pub clear: bool,
    /// How many hostiles, when said ("+3", "5").
    pub count: Option<u32>,
    /// Ships and ship groups, with how many (1 when not said), in the order said.
    pub ships: Vec<(String, u32)>,
    /// Shorthand meanings ("gate camp", "warp bubble"), in the order said, each once.
    pub tags: Vec<String>,
    /// The line as said (markup already removed by the log reader).
    pub text: String,
}

/// The pilot's words from Settings › Intel.
#[derive(Debug, Clone, Default)]
pub struct Words {
    pub clear: Vec<String>,
    pub ignore: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    System,
    Ship,
    Tag,
}

/// Every name the reader knows, by its normalised words.
#[derive(Debug, Default)]
pub struct Dictionary {
    /// Normalised phrase → (kind, name as shown). A phrase may have two kinds ("naga").
    phrases: HashMap<String, Vec<(Kind, String)>>,
    /// Every system: its normalised name without dashes or spaces, and its name.
    systems: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct IntelFile {
    words: Vec<WordEntry>,
}

#[derive(Deserialize)]
struct WordEntry {
    word: String,
    meaning: String,
    kind: String,
}

#[derive(Deserialize)]
struct WormholeFile {
    systems: Vec<WormholeSystem>,
}

#[derive(Deserialize)]
struct WormholeSystem {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
}

/// Lower case, punctuation as spaces ('-' and '+' kept: system names and counts use them).
fn normalise(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '+' { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Dictionary {
    /// From `data/sde/vigil_intel_dictionary.json` and, for J-space names,
    /// `data/wormholes/vigil_wormhole_systems.json`.
    pub fn from_json(intel: &str, wormholes: &str) -> Result<Dictionary, String> {
        let intel: IntelFile = serde_json::from_str(intel).map_err(|e| format!("intel dictionary: {e}"))?;
        let holes: WormholeFile = serde_json::from_str(wormholes).map_err(|e| format!("wormhole systems: {e}"))?;
        let mut d = Dictionary::default();
        for w in intel.words {
            let kind = match w.kind.as_str() {
                "system" => Kind::System,
                "ship" | "ship group" => Kind::Ship,
                "shorthand" => Kind::Tag,
                _ => continue,
            };
            d.add(&w.word, kind, &w.meaning);
        }
        for s in holes.systems {
            d.add(&s.name, Kind::System, &s.name);
            for alias in &s.aliases {
                d.add(alias, Kind::System, &s.name);
            }
        }
        Ok(d)
    }

    fn add(&mut self, phrase: &str, kind: Kind, name: &str) {
        let key = normalise(phrase);
        if key.is_empty() {
            return;
        }
        if kind == Kind::System {
            self.systems.push((squash(&key), name.to_owned()));
            // "OPNSN" for "O-PNSN": the name without its dashes, when that is still long enough.
            let plain = key.replace('-', "");
            if plain != key && plain.len() >= 4 {
                self.insert(plain, kind, name);
            }
        }
        self.insert(key, kind, name);
    }

    fn insert(&mut self, key: String, kind: Kind, name: &str) {
        let list = self.phrases.entry(key).or_default();
        if !list.iter().any(|(k, n)| *k == kind && n == name) {
            list.push((kind, name.to_owned()));
        }
    }

    /// The system a typed word stands for, among `nearby`: a whole name first, then an
    /// abbreviation that fits exactly one nearby system.
    fn abbreviation(&self, token: &str, nearby: &[String]) -> Option<String> {
        let typed = squash(token);
        if typed.len() < MIN_ABBREV || typed.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut found = nearby.iter().filter(|n| squash(&normalise(n)).starts_with(&typed));
        let first = found.next()?;
        found.next().is_none().then(|| first.clone())
    }

    /// Reads one line. `nearby`: the systems near the pilot's characters (abbreviations are
    /// matched against these only). None: chatter, or a line the pilot's ignore words drop.
    pub fn read(&self, text: &str, words: &Words, nearby: &[String]) -> Option<Report> {
        let line = normalise(text);
        if line.is_empty() || ignored(text, &line, &words.ignore) {
            return None;
        }
        let tokens: Vec<&str> = line.split(' ').collect();

        // Longest phrase first at each place; what is not a name stays a plain word.
        enum Item {
            Name(Vec<(Kind, String)>),
            Word(String),
        }
        let mut items = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let longest = (1..=MAX_WORDS.min(tokens.len() - i)).rev().find_map(|n| {
                let phrase = tokens[i..i + n].join(" ");
                self.phrases.get(&phrase).map(|k| (n, k.clone()))
            });
            match longest {
                Some((n, kinds)) => {
                    items.push(Item::Name(kinds));
                    i += n;
                }
                None => {
                    match self.abbreviation(tokens[i], nearby) {
                        Some(system) => items.push(Item::Name(vec![(Kind::System, system)])),
                        None => items.push(Item::Word(tokens[i].to_owned())),
                    }
                    i += 1;
                }
            }
        }

        // A name that is both a system and a ship ("Naga") is the system, unless the line
        // names another system.
        let sure_systems = items
            .iter()
            .filter(|it| matches!(it, Item::Name(k) if k.iter().all(|(kind, _)| *kind == Kind::System)))
            .count();
        let pick = |kinds: &Vec<(Kind, String)>| -> (Kind, String) {
            let has = |want: Kind| kinds.iter().find(|(k, _)| *k == want).cloned();
            if let (Some(sys), Some(ship)) = (has(Kind::System), has(Kind::Ship)) {
                return if sure_systems > 0 { ship } else { sys };
            }
            // A shorthand that is also a ship group ("titan", "carrier") counts as the ship.
            has(Kind::System).or_else(|| has(Kind::Ship)).or_else(|| has(Kind::Tag)).expect("a name has a kind")
        };
        let resolved: Vec<Option<(Kind, String)>> = items
            .iter()
            .map(|it| match it {
                Item::Name(k) => Some(pick(k)),
                Item::Word(_) => None,
            })
            .collect();
        let word = |j: usize| match items.get(j) {
            Some(Item::Word(w)) => Some(w.as_str()),
            _ => None,
        };

        let mut systems: Vec<String> = Vec::new();
        let mut ships: Vec<(String, u32)> = Vec::new();
        let mut tags: Vec<String> = Vec::new();
        let mut used = vec![false; items.len()];
        for (j, r) in resolved.iter().enumerate() {
            let Some((kind, name)) = r else { continue };
            match kind {
                Kind::System => {
                    if !systems.contains(name) {
                        systems.push(name.clone());
                    }
                }
                Kind::Tag => {
                    if !tags.contains(name) {
                        tags.push(name.clone());
                    }
                }
                Kind::Ship => {
                    // "2 loki", "2x loki" before; "x2" after.
                    let before = j.checked_sub(1).and_then(word).and_then(|w| number(w.strip_suffix('x').unwrap_or(w)));
                    let after = word(j + 1).and_then(|w| w.strip_prefix('x')).and_then(number);
                    let n = if let Some(n) = before {
                        used[j - 1] = true;
                        n
                    } else if let Some(n) = after {
                        used[j + 1] = true;
                        n
                    } else {
                        1
                    };
                    match ships.iter_mut().find(|(s, _)| s == name) {
                        Some((_, c)) => *c += n,
                        None => ships.push((name.clone(), n)),
                    }
                }
            }
        }
        let clear = said(&line, &words.clear);
        // Systems named by an ordinary word need a cue in the line.
        let cue = clear || !ships.is_empty() || !tags.is_empty() || items.iter().enumerate().any(|(j, it)| matches!(it, Item::Word(w) if !used[j] && (number(w).is_some() || w.strip_prefix('+').and_then(number).is_some())));
        if !cue {
            systems.retain(|s| !WORD_NAMES.contains(&s.to_lowercase().as_str()));
        }
        if systems.is_empty() {
            return None;
        }
        // The count: "+3" first, else a lone number not taken by a ship.
        let plus = items.iter().find_map(|it| match it {
            Item::Word(w) => w.strip_prefix('+').and_then(number),
            _ => None,
        });
        let lone = items.iter().enumerate().find_map(|(j, it)| match it {
            Item::Word(w) if !used[j] => number(w),
            _ => None,
        });
        Some(Report { systems, clear, count: plus.or(lone), ships, tags, text: text.trim().to_owned() })
    }
}

/// A small whole number (1 to 999): counts, not years or IDs.
fn number(w: &str) -> Option<u32> {
    let n: u32 = w.parse().ok()?;
    (1..1000).contains(&n).then_some(n)
}

/// One of `list` is in the normalised line as whole words.
fn said(line: &str, list: &[String]) -> bool {
    let padded = format!(" {line} ");
    list.iter().map(|w| normalise(w)).filter(|w| !w.is_empty()).any(|w| padded.contains(&format!(" {w} ")))
}

/// The pilot's ignore words drop the line: whole words, or anywhere for one made only of
/// punctuation ("?").
fn ignored(raw: &str, line: &str, ignore: &[String]) -> bool {
    let marks = ignore.iter().map(|w| w.trim()).filter(|w| !w.is_empty() && normalise(w).is_empty());
    marks.into_iter().any(|m| raw.contains(m)) || said(line, ignore)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        Dictionary::from_json(
            include_str!("../../../data/sde/vigil_intel_dictionary.json"),
            include_str!("../../../data/wormholes/vigil_wormhole_systems.json"),
        )
        .unwrap()
    }

    /// Settings › Intel defaults.
    fn defaults() -> Words {
        Words { clear: vec!["clr".into(), "clear".into(), "nv".into()], ignore: vec!["status".into(), "?".into()] }
    }

    fn read(d: &Dictionary, text: &str) -> Option<Report> {
        d.read(text, &defaults(), &[])
    }

    // System and ship names are CCP's public data; pilot names are invented.

    #[test]
    fn a_plain_report_with_a_count() {
        let d = dict();
        let r = read(&d, "Tama +3 Test Pilot Red").unwrap();
        assert_eq!(r.systems, ["Tama"]);
        assert_eq!(r.count, Some(3));
        assert!(!r.clear && r.ships.is_empty());
        assert_eq!(r.text, "Tama +3 Test Pilot Red");
        assert_eq!(read(&d, "amamake 5").unwrap().count, Some(5), "a lone number, any case");
    }

    #[test]
    fn ships_and_groups_with_counts() {
        let d = dict();
        let r = read(&d, "Rancer 2 loki, sabre x2, 3x Stratios and a battleship").unwrap();
        assert_eq!(r.systems, ["Rancer"]);
        assert_eq!(r.ships, [("Loki".to_string(), 2), ("Sabre".to_string(), 2), ("Stratios".to_string(), 3), ("Battleship".to_string(), 1)]);
        assert_eq!(r.count, None, "numbers next to ships are ship counts");
    }

    #[test]
    fn multi_word_dashed_and_wormhole_names() {
        let d = dict();
        assert_eq!(read(&d, "old man star gate camp").unwrap().systems, ["Old Man Star"]);
        assert_eq!(read(&d, "o-pnsn hic").unwrap().systems, ["O-PNSN"]);
        assert_eq!(read(&d, "OPNSN hic").unwrap().systems, ["O-PNSN"], "typed without the dash");
        assert_eq!(read(&d, "Thera inbound").unwrap().systems, ["Thera"]);
        assert_eq!(read(&d, "J055520 2 tengu").unwrap().systems, ["Sentinel MZ"], "a Drifter hole by its J-name");
    }

    #[test]
    fn two_systems_in_one_line() {
        let d = dict();
        let r = read(&d, "Tama > Nourvukaiken 4 gang").unwrap();
        assert_eq!(r.systems, ["Tama", "Nourvukaiken"]);
        assert_eq!(r.count, Some(4));
        assert_eq!(r.tags, ["small gang"]);
    }

    #[test]
    fn shorthand_tags() {
        let d = dict();
        let r = read(&d, "Rancer gate camp, bubble up, cyno lit, no vis on the rest").unwrap();
        assert!(r.tags.contains(&"gate camp".to_string()));
        assert!(r.tags.contains(&"warp bubble".to_string()));
        assert!(r.tags.contains(&"cyno lit".to_string()));
        assert!(!r.clear, "\"no vis\" is not one of the clear words");
    }

    #[test]
    fn clear_words_and_ignore_words() {
        let d = dict();
        let r = read(&d, "Tama clr").unwrap();
        assert!(r.clear);
        assert!(read(&d, "Tama nv").unwrap().clear);
        assert!(read(&d, "anyone in Tama?").is_none(), "a question is never a report");
        assert!(read(&d, "Tama status").is_none());
        assert!(read(&d, "Tama statuses look fine").is_some(), "ignore words match whole words");
        let mine = Words { clear: vec!["all good".into()], ignore: vec![] };
        assert!(d.read("Tama all good now", &mine, &[]).unwrap().clear, "a clear phrase of two words");
    }

    #[test]
    fn chatter_with_no_system_is_not_a_report() {
        let d = dict();
        assert!(read(&d, "o7 fly safe").is_none());
        assert!(read(&d, "anyone want to roam tonight").is_none());
        assert!(read(&d, "").is_none());
    }

    #[test]
    fn abbreviations_only_among_nearby_systems() {
        let d = dict();
        let nearby = vec!["1DQ1-A".to_string(), "8WA-Z6".to_string(), "T5ZI-S".to_string()];
        let r = d.read("1dq +5", &defaults(), &nearby).unwrap();
        assert_eq!(r.systems, ["1DQ1-A"]);
        assert_eq!(r.count, Some(5));
        assert_eq!(d.read("8wa 2 sabre", &defaults(), &nearby).unwrap().systems, ["8WA-Z6"]);
        assert!(d.read("1dq +5", &defaults(), &[]).is_none(), "nothing nearby: no guess");
        let two = vec!["T5ZI-S".to_string(), "T5ZA-X".to_string()];
        assert!(d.read("t5z 3", &defaults(), &two).is_none(), "fits two systems: no guess");
        assert!(d.read("1d +5", &defaults(), &nearby).is_none(), "under 3 characters");
    }

    #[test]
    fn system_names_that_are_ordinary_words_need_a_cue() {
        let d = dict();
        assert!(read(&d, "half the time it works").is_none());
        assert!(read(&d, "reset the timer please").is_none());
        assert_eq!(read(&d, "Half +3").unwrap().systems, ["Half"], "with a count");
        assert_eq!(read(&d, "exit 2 sabre").unwrap().systems, ["Exit"], "with ships");
        assert_eq!(read(&d, "toon gate camp").unwrap().systems, ["Toon"], "with a tag");
        assert!(read(&d, "Reset clr").unwrap().clear, "with a clear word");
        // A real name in the line still counts on its own; the word is dropped.
        assert_eq!(read(&d, "Tama, my toon needs a nap").unwrap().systems, ["Tama"]);
        let names: std::collections::HashSet<&str> = d.systems.iter().map(|(_, n)| n.as_str()).collect();
        for w in WORD_NAMES {
            assert!(names.iter().any(|n| n.eq_ignore_ascii_case(w)), "{w} is a system");
        }
    }

    #[test]
    fn a_name_that_is_a_ship_and_a_system() {
        let d = dict();
        assert_eq!(read(&d, "Naga +2").unwrap().systems, ["Naga"]);
        let r = read(&d, "Tama naga and a sabre").unwrap();
        assert_eq!(r.systems, ["Tama"]);
        assert_eq!(r.ships, [("Naga".to_string(), 1), ("Sabre".to_string(), 1)]);
    }
}

/// A check on real logs (never run by `cargo test`; prints counts and CCP system names only,
/// never a line or a pilot name): `VIGIL_CHATLOGS=<Chatlogs folder> cargo test -p intel -- --ignored --nocapture`.
#[cfg(test)]
mod real_logs {
    use super::*;

    #[test]
    #[ignore]
    fn which_systems_chat_lines_name() {
        let Some(dir) = std::env::var_os("VIGIL_CHATLOGS") else { return };
        let d = tests_dict();
        let words = Words { clear: vec!["clr".into(), "clear".into(), "nv".into()], ignore: vec!["status".into(), "?".into()] };
        let (mut lines, mut reports) = (0usize, 0usize);
        let mut hits: HashMap<String, usize> = HashMap::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("local_") {
                continue;
            }
            let raw = std::fs::read(entry.path()).unwrap_or_default();
            let text = if raw.starts_with(&[0xff, 0xfe]) {
                let units: Vec<u16> = raw[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                String::from_utf16_lossy(&units)
            } else {
                String::from_utf8_lossy(&raw).into_owned()
            };
            for line in text.lines() {
                let line = line.trim_start_matches(['\u{feff}', ' ']);
                let Some(msg) = line.strip_prefix("[ ").and_then(|l| l.split_once(" ] ")).map(|(_, rest)| rest) else { continue };
                let Some((sender, message)) = msg.split_once(" > ") else { continue };
                if sender == "EVE System" {
                    continue;
                }
                lines += 1;
                if let Some(r) = d.read(message, &words, &[]) {
                    reports += 1;
                    for s in r.systems {
                        *hits.entry(s).or_default() += 1;
                    }
                }
            }
        }
        let mut top: Vec<_> = hits.into_iter().collect();
        top.sort_by_key(|t| std::cmp::Reverse(t.1));
        println!("player lines: {lines}; lines naming a system: {reports}; distinct systems: {}", top.len());
        for (s, n) in top.iter().take(40) {
            println!("{n:6}  {s}");
        }
    }

    fn tests_dict() -> Dictionary {
        Dictionary::from_json(
            include_str!("../../../data/sde/vigil_intel_dictionary.json"),
            include_str!("../../../data/wormholes/vigil_wormhole_systems.json"),
        )
        .unwrap()
    }
}
