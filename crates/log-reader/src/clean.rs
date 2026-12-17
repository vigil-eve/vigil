//! The clean step of the spec ("clean" block of vigil_log_patterns.json).

use regex::Regex;
use std::sync::OnceLock;

/// A message after the clean step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    /// The `<color=0x........>` value the raw message starts with, lower-cased.
    pub colour: Option<String>,
    /// The message without markup, with whitespace collapsed and trimmed.
    pub text: String,
}

fn colour_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"\A<color=(0x[0-9a-fA-F]{8})>").unwrap())
}

fn tag_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"<[^>]*>").unwrap())
}

/// Cleans a raw log message:
/// 1. remembers the `<color=0x........>` it starts with (the colour checks use it),
/// 2. removes every markup tag,
/// 3. turns U+00A0 (no-break space) into a space,
/// 4. collapses runs of whitespace to one space and trims.
pub fn clean(raw: &str) -> Cleaned {
    let colour = colour_rx().captures(raw).map(|c| c[1].to_ascii_lowercase());
    let stripped = tag_rx().replace_all(raw, "");
    let mut text = String::with_capacity(stripped.len());
    for word in stripped.split(is_space).filter(|w| !w.is_empty()) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    Cleaned { colour, text }
}

/// Whitespace as Python's `str.isspace()` sees it (the reference test uses Python's `\s` and
/// `strip()`): Unicode White_Space, which includes U+00A0, plus the separators U+001C..U+001F.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1C}'..='\u{1F}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tags_and_remembers_first_colour() {
        let c = clean("<color=0xFFCC0000><b>87</b> <color=0x77ffffff>from <b>Some Rat</b>");
        assert_eq!(c.colour.as_deref(), Some("0xffcc0000"));
        assert_eq!(c.text, "87 from Some Rat");
    }

    #[test]
    fn colour_only_counts_at_the_start() {
        assert_eq!(clean("x <color=0xffcc0000>y").colour, None);
        assert_eq!(clean("<b><color=0xffcc0000>y").colour, None);
    }

    #[test]
    fn no_break_space_and_whitespace_runs() {
        assert_eq!(clean("  a\u{a0}\u{a0}b \t c  ").text, "a b c");
        assert_eq!(clean("<b> </b>").text, "");
    }
}
