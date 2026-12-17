//! Log files: file name, header and lines (`files` block of vigil_log_patterns.json).

use crate::decode::{decode, split_lines};
use crate::spec::{Format, Kind, Match, Spec};
use regex::Captures;
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a log file name tells us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName {
    /// `YYYYMMDD`
    pub date: String,
    /// `HHMMSS`
    pub time: String,
    /// Character ID (always in game log names; in chat log names too since 2017).
    pub character_id: Option<String>,
    /// Chat logs only: the channel name.
    pub channel: Option<String>,
}

impl FileName {
    /// When the session started, from the date and time in the file name (EVE time = UTC).
    pub fn started(&self) -> Option<SystemTime> {
        let digits = |s: &str, r: std::ops::Range<usize>| -> Option<i64> {
            let part = s.get(r)?;
            part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
        };
        let (y, mo, d) = (digits(&self.date, 0..4)?, digits(&self.date, 4..6)?, digits(&self.date, 6..8)?);
        let (h, mi, s) = (digits(&self.time, 0..2)?, digits(&self.time, 2..4)?, digits(&self.time, 4..6)?);
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
            return None;
        }
        let secs = days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + s;
        let secs = u64::try_from(secs).ok()?;
        UNIX_EPOCH.checked_add(Duration::from_secs(secs))
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Header values, by the spec's header key (`listener`, `started`, `channelId`, `channelName`).
/// A key can appear more than once in a file; every occurrence is kept, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub values: BTreeMap<String, Vec<String>>,
}

impl Header {
    /// Every value found for a header key.
    pub fn all(&self, key: &str) -> &[String] {
        self.values.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The first value found for a header key.
    pub fn first(&self, key: &str) -> Option<&str> {
        self.all(key).first().map(String::as_str)
    }

    /// The character whose client wrote the file.
    pub fn listener(&self) -> Option<&str> {
        self.first("listener")
    }
}

/// A log timestamp (EVE time, which is UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EveTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl EveTime {
    /// Seconds since 1970-01-01 00:00:00 UTC.
    pub fn unix_seconds(&self) -> i64 {
        days_from_civil(self.year.into(), self.month.into(), self.day.into()) * 86_400
            + i64::from(self.hour) * 3_600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }
}

/// One log line, before matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub time: EveTime,
    /// Game logs: the tag in brackets (`combat`, `notify`, `None`, ...).
    pub tag: Option<String>,
    /// Chat logs: who wrote the line.
    pub sender: Option<String>,
    /// The raw message, markup included.
    pub message: String,
}

/// A whole log file, parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFile {
    pub kind: Kind,
    /// `None` when the file name does not match the spec's name pattern.
    pub name: Option<FileName>,
    pub header: Header,
    pub lines: Vec<LogLine>,
}

impl Format {
    /// Reads a file name (no folder) such as `20261201_180000_90000001.txt`.
    pub fn parse_file_name(&self, file_name: &str) -> Option<FileName> {
        let c = self.name.captures(file_name)?;
        let get = |k: &str| c.name(k).map(|m| m.as_str().to_owned());
        Some(FileName {
            date: get("date")?,
            time: get("time")?,
            character_id: get("characterId"),
            channel: get("channel"),
        })
    }

    /// Adds a row to `header` if it is a header row. Returns whether it was one.
    pub fn read_header_row(&self, row: &str, header: &mut Header) -> bool {
        for (key, rx) in &self.header {
            if let Some(c) = rx.captures(row) {
                if let Some(v) = first_named_group(rx, &c) {
                    header.values.entry(key.clone()).or_default().push(v);
                    return true;
                }
            }
        }
        false
    }

    /// Reads one log line. Returns `None` for header rows, blank rows and anything else that
    /// is not a log line. A leading U+FEFF is ignored.
    pub fn parse_line(&self, row: &str) -> Option<LogLine> {
        let c = self.line.captures(row.trim_start_matches('\u{FEFF}'))?;
        let num = |k: &str| c.name(k)?.as_str().parse().ok();
        let time = EveTime {
            year: num("y")?,
            month: num("mo")? as u8,
            day: num("d")? as u8,
            hour: num("h")? as u8,
            minute: num("mi")? as u8,
            second: num("s")? as u8,
        };
        let text = |k: &str| c.name(k).map(|m| m.as_str().to_owned());
        Some(LogLine { time, tag: text("tag"), sender: text("sender"), message: text("message")? })
    }
}

fn first_named_group(rx: &regex::Regex, c: &Captures) -> Option<String> {
    rx.capture_names().flatten().find_map(|n| c.name(n)).map(|m| m.as_str().to_owned())
}

impl LogFile {
    /// Parses a whole log file from its name (no folder) and bytes.
    pub fn parse(spec: &Spec, kind: Kind, file_name: &str, bytes: &[u8]) -> LogFile {
        let format = spec.format(kind);
        let text = decode(bytes);
        let mut header = Header::default();
        let mut lines = Vec::new();
        for row in split_lines(&text) {
            if format.read_header_row(row, &mut header) {
                continue;
            }
            if let Some(line) = format.parse_line(row) {
                lines.push(line);
            }
        }
        LogFile { kind, name: format.parse_file_name(file_name), header, lines }
    }
}

impl Spec {
    /// Matches one log line of a file of the given kind.
    ///
    /// Game lines are matched with their tag. Chat lines are only matched when the sender is
    /// the spec's system sender (`EVE System`); other chat lines give `None` here.
    pub fn classify_line(&self, kind: Kind, line: &LogLine) -> Option<Match> {
        match kind {
            Kind::Game => self.classify(Kind::Game, line.tag.as_deref(), &line.message),
            Kind::Chat => {
                let system = self.chat.system_sender.as_deref()?;
                if line.sender.as_deref() == Some(system) {
                    self.classify(Kind::Chat, None, &line.message)
                } else {
                    None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(date: &str, time: &str) -> FileName {
        FileName { date: date.into(), time: time.into(), character_id: None, channel: None }
    }

    fn secs(n: &FileName) -> Option<u64> {
        n.started().map(|t| t.duration_since(UNIX_EPOCH).unwrap().as_secs())
    }

    #[test]
    fn session_start_from_file_name() {
        assert_eq!(secs(&name("19700101", "000000")), Some(0));
        assert_eq!(secs(&name("20000301", "000001")), Some(11_017 * 86_400 + 1));
        assert_eq!(secs(&name("20261201", "180000")), Some(1_764_612_000 + 365 * 86_400));
        assert_eq!(secs(&name("20261301", "180000")), None);
        assert_eq!(secs(&name("2026120", "180000")), None);
    }

    #[test]
    fn eve_time_to_unix_seconds() {
        let t = EveTime { year: 2026, month: 12, day: 1, hour: 18, minute: 0, second: 5 };
        assert_eq!(t.unix_seconds(), 1_796_148_005);
    }
}
