//! Loading `vigil_log_patterns.json` and matching cleaned messages against its patterns.

use crate::clean::clean;
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

/// Which kind of log a file or a pattern belongs to (`files.game` / `files.chat`, and a
/// pattern's `source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Game,
    Chat,
}

/// One log format (`files.game` or `files.chat`), compiled.
#[derive(Debug)]
pub struct Format {
    pub kind: Kind,
    /// Sub-folder of `Documents\EVE\logs` (`Gamelogs`, `Chatlogs`).
    pub folder: String,
    /// File name pattern (date, time, character ID; channel for chat logs).
    pub name: Regex,
    /// Header patterns by key (`listener`, `started`, `channelId`, `channelName`).
    pub header: Vec<(String, Regex)>,
    /// Log line pattern (time; tag for game logs, sender for chat logs; message).
    pub line: Regex,
    /// Chat logs only: the sender whose lines are matched against the patterns.
    pub system_sender: Option<String>,
}

/// One entry of `patterns`, compiled.
#[derive(Debug)]
pub struct Pattern {
    pub signal: String,
    pub source: Kind,
    /// Game log tag the line must have (`combat`, `notify`, ...); `None` = any tag.
    pub tag: Option<String>,
    /// Remembered colour the message must have (lower-case); `None` = any colour.
    pub colour: Option<String>,
    /// Optional sub-kind given by the spec (e.g. `scram` / `point` for `tackle_out`).
    pub kind: Option<String>,
    pub regex: Regex,
}

/// The result of matching a message: the first pattern that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub signal: String,
    /// Position of the pattern in the spec's `patterns` list.
    pub pattern: usize,
    pub kind: Option<String>,
    /// Named groups that took part in the match (groups that did not match are left out).
    pub groups: BTreeMap<String, String>,
}

/// `vigil_log_patterns.json`, loaded and compiled.
#[derive(Debug)]
pub struct Spec {
    pub version: u32,
    pub game: Format,
    pub chat: Format,
    pub patterns: Vec<Pattern>,
    /// Every signal ID the spec defines, in order.
    pub signals: Vec<String>,
}

/// Why a spec file could not be loaded.
#[derive(Debug)]
pub enum SpecError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Regex { what: String, error: regex::Error },
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpecError::Io(e) => write!(f, "cannot read the patterns file: {e}"),
            SpecError::Json(e) => write!(f, "the patterns file is not valid: {e}"),
            SpecError::Regex { what, error } => write!(f, "bad regex in {what}: {error}"),
        }
    }
}

impl std::error::Error for SpecError {}

// ---- raw JSON shape -------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawSpec {
    version: u32,
    files: RawFiles,
    signals: Vec<RawSignal>,
    patterns: Vec<RawPattern>,
}

#[derive(Deserialize)]
struct RawFiles {
    game: RawFormat,
    chat: RawFormat,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFormat {
    folder: String,
    name: String,
    header: BTreeMap<String, String>,
    line: String,
    system_sender: Option<String>,
}

#[derive(Deserialize)]
struct RawSignal {
    id: String,
}

#[derive(Deserialize)]
struct RawPattern {
    signal: String,
    source: Kind,
    tag: Option<String>,
    colour: Option<String>,
    kind: Option<String>,
    regex: String,
}

// ---- loading --------------------------------------------------------------------------------

/// Compiles a regex used with Python's `re.match` (anchored at the start only).
fn compile_anchored(re: &str, what: impl Fn() -> String) -> Result<Regex, SpecError> {
    Regex::new(&format!(r"\A(?:{re})")).map_err(|error| SpecError::Regex { what: what(), error })
}

/// Compiles a regex used with Python's `re.search` (anywhere in the text).
fn compile(re: &str, what: impl Fn() -> String) -> Result<Regex, SpecError> {
    Regex::new(re).map_err(|error| SpecError::Regex { what: what(), error })
}

impl Format {
    fn compile(kind: Kind, raw: RawFormat) -> Result<Self, SpecError> {
        let k = match kind {
            Kind::Game => "game",
            Kind::Chat => "chat",
        };
        let header = raw
            .header
            .iter()
            .map(|(key, re)| Ok((key.clone(), compile_anchored(re, || format!("files.{k}.header.{key}"))?)))
            .collect::<Result<_, SpecError>>()?;
        Ok(Format {
            kind,
            folder: raw.folder,
            name: compile_anchored(&raw.name, || format!("files.{k}.name"))?,
            header,
            line: compile_anchored(&raw.line, || format!("files.{k}.line"))?,
            system_sender: raw.system_sender,
        })
    }
}

impl Spec {
    /// Loads the spec from a file.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, SpecError> {
        let text = std::fs::read_to_string(path).map_err(SpecError::Io)?;
        Self::from_json(&text)
    }

    /// Loads the spec from JSON text.
    pub fn from_json(json: &str) -> Result<Self, SpecError> {
        let raw: RawSpec = serde_json::from_str(json).map_err(SpecError::Json)?;
        let patterns = raw
            .patterns
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let regex = compile(&p.regex, || format!("patterns[{i}] ({})", p.signal))?;
                Ok(Pattern {
                    // An empty tag or colour is treated like a missing one, as in the reference.
                    tag: p.tag.filter(|t| !t.is_empty()),
                    colour: p.colour.filter(|c| !c.is_empty()).map(|c| c.to_ascii_lowercase()),
                    signal: p.signal,
                    source: p.source,
                    kind: p.kind,
                    regex,
                })
            })
            .collect::<Result<_, SpecError>>()?;
        Ok(Spec {
            version: raw.version,
            game: Format::compile(Kind::Game, raw.files.game)?,
            chat: Format::compile(Kind::Chat, raw.files.chat)?,
            patterns,
            signals: raw.signals.into_iter().map(|s| s.id).collect(),
        })
    }

    pub fn format(&self, kind: Kind) -> &Format {
        match kind {
            Kind::Game => &self.game,
            Kind::Chat => &self.chat,
        }
    }

    // ---- matching ---------------------------------------------------------------------------

    /// Cleans a raw message and tries the patterns in order; the first match wins.
    ///
    /// `tag` is the game log tag (`None` for chat lines). A pattern is skipped when its
    /// source is not `source`, when it names a tag other than `tag`, or when it names a colour
    /// other than the message's remembered colour.
    pub fn classify(&self, source: Kind, tag: Option<&str>, raw_message: &str) -> Option<Match> {
        let cleaned = clean(raw_message);
        let colour = cleaned.colour.as_deref();
        self.patterns.iter().enumerate().find_map(|(i, p)| {
            if p.source != source
                || p.tag.as_deref().is_some_and(|t| Some(t) != tag)
                || p.colour.as_deref().is_some_and(|c| Some(c) != colour)
            {
                return None;
            }
            let caps = p.regex.captures(&cleaned.text)?;
            let groups = p
                .regex
                .capture_names()
                .flatten()
                .filter_map(|name| caps.name(name).map(|m| (name.to_owned(), m.as_str().to_owned())))
                .collect();
            Some(Match { signal: p.signal.clone(), pattern: i, kind: p.kind.clone(), groups })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINI: &str = r#"{
      "version": 1,
      "files": {
        "game": { "folder": "Gamelogs", "name": "^x$", "header": {}, "line": "^(?P<message>.*)$" },
        "chat": { "folder": "Chatlogs", "name": "^x$", "header": {}, "line": "^(?P<message>.*)$",
                  "systemSender": "EVE System" }
      },
      "signals": [ { "id": "first" }, { "id": "second" }, { "id": "red" } ],
      "patterns": [
        { "signal": "red", "source": "game", "tag": "combat", "colour": "0xFFCC0000",
          "regex": "^(?P<n>\\d+) from (?P<who>.+)$" },
        { "signal": "first", "source": "game", "tag": null, "regex": "^Hello (?P<who>.+)$" },
        { "signal": "second", "source": "game", "tag": null,
          "regex": "^Hello (?P<who>.+?)(?: and (?P<other>.+))?$" }
      ]
    }"#;

    fn spec() -> Spec {
        Spec::from_json(MINI).unwrap()
    }

    #[test]
    fn first_match_wins() {
        let m = spec().classify(Kind::Game, Some("notify"), "Hello Ann and Bob").unwrap();
        assert_eq!(m.signal, "first");
        assert_eq!(m.pattern, 1);
    }

    #[test]
    fn source_is_checked() {
        assert_eq!(spec().classify(Kind::Chat, None, "Hello Ann"), None);
    }

    #[test]
    fn colour_and_tag_are_checked() {
        let s = spec();
        let red = "<color=0xffcc0000><b>5</b> from Rat";
        assert_eq!(s.classify(Kind::Game, Some("combat"), red).unwrap().signal, "red");
        assert_eq!(s.classify(Kind::Game, Some("notify"), red), None);
        assert_eq!(s.classify(Kind::Game, Some("combat"), "<color=0xff00ffff>5 from Rat"), None);
        assert_eq!(s.classify(Kind::Game, Some("combat"), "5 from Rat"), None);
    }

    #[test]
    fn unmatched_groups_are_left_out() {
        // Drop the "first" pattern so "second" (with an optional group) is reached.
        let s = Spec::from_json(&MINI.replace("^Hello (?P<who>.+)$", "^never$")).unwrap();
        let m = s.classify(Kind::Game, None, "Hello Ann").unwrap();
        assert_eq!(m.signal, "second");
        assert_eq!(m.groups.get("who").map(String::as_str), Some("Ann"));
        assert!(!m.groups.contains_key("other"));
        let m = s.classify(Kind::Game, None, "Hello Ann and Bob").unwrap();
        assert_eq!(m.groups.get("other").map(String::as_str), Some("Bob"));
    }

    #[test]
    fn bad_regex_names_the_pattern() {
        let err = Spec::from_json(&MINI.replace("^Hello (?P<who>.+)$", "(")).unwrap_err();
        assert!(err.to_string().contains("patterns[1] (first)"), "{err}");
    }
}
