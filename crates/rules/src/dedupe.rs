//! Duplicate intel across clients (rule "dedupe"): the same chat line seen by several of the
//! player's characters within 5 s counts once.

use log_reader::{clean, Kind, TailEvent};
use std::collections::HashMap;
use std::time::Duration;

/// Remembers recent chat lines to drop copies read through another character's log.
///
/// Use it on the chat lines that will be read as intel (the player chooses the channels).
/// Do not use it on Local system lines: each character's own Local change is real.
pub struct Deduper {
    window: i64,
    /// (channel, sender, cleaned text) → (time on the line in ms, character that saw it first)
    seen: HashMap<(String, String, String), (i64, String)>,
}

impl Deduper {
    pub fn new(window: Duration) -> Self {
        Deduper { window: i64::try_from(window.as_millis()).unwrap_or(i64::MAX), seen: HashMap::new() }
    }

    /// False when another character already saw the same line (same channel, sender and text)
    /// within the window. Game lines and lines without a character are always new.
    pub fn is_new(&mut self, e: &TailEvent) -> bool {
        if e.kind != Kind::Chat {
            return true;
        }
        let Some(character) = &e.character else { return true };
        let t = e.line.time.unix_seconds() * 1000;
        if self.seen.len() > 256 {
            let window = self.window;
            self.seen.retain(|_, (seen, _)| (t - *seen).abs() <= window);
        }
        let key = (
            e.channel.clone().unwrap_or_default(),
            e.line.sender.clone().unwrap_or_default(),
            clean(&e.line.message).text,
        );
        if let Some((seen, by)) = self.seen.get(&key) {
            if by != character && (t - seen).abs() <= self.window {
                return false;
            }
        }
        self.seen.insert(key, (t, character.clone()));
        true
    }
}

impl Default for Deduper {
    fn default() -> Self {
        Deduper::new(Duration::from_secs(5))
    }
}
