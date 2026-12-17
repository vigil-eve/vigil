//! Following log files while EVE writes them (`files.reading` in vigil_log_patterns.json).
//!
//! The caller calls [`Tailer::poll`] every 250-500 ms. Each poll lists the log folders (at
//! most every [`TailOptions::rescan_every`]), then reads whatever was added to each followed
//! file since the last poll, from a byte offset kept per file. No file watcher is used:
//! Windows does not update the size of files EVE keeps open, so watchers miss lines.
//!
//! Only whole lines are read: a line EVE has only half written stays in the file until the
//! next poll. Sessions that started more than 26 h ago (from the date and time in the file
//! name) are ignored.

use crate::decode::{split_lines, Encoding};
use crate::file::{FileName, Header, LogLine};
use crate::spec::{Kind, Match, Spec};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Settings for [`Tailer`].
#[derive(Debug, Clone)]
pub struct TailOptions {
    /// Sessions that started longer ago than this are ignored (spec: 26 h).
    pub max_age: Duration,
    /// How often the log folders are listed to find new files. Followed files are read on
    /// every poll whatever this is.
    pub rescan_every: Duration,
}

impl Default for TailOptions {
    fn default() -> Self {
        TailOptions { max_age: Duration::from_secs(26 * 3600), rescan_every: Duration::from_secs(2) }
    }
}

/// One log line read from a followed file.
#[derive(Debug, Clone)]
pub struct TailEvent {
    pub path: Arc<Path>,
    pub kind: Kind,
    /// The `Listener:` of the file (the character whose client wrote it), once known.
    pub character: Option<String>,
    pub character_id: Option<String>,
    /// Chat logs only: the channel.
    pub channel: Option<String>,
    pub line: LogLine,
    /// The pattern match, if any (see [`Spec::classify_line`]).
    pub signal: Option<Match>,
    /// True for lines that were already in the file when Vigil started. They tell the
    /// current state (e.g. the last system) but are not news: no callouts for them.
    pub backlog: bool,
}

/// A file being followed.
#[derive(Debug)]
pub struct TailedFile {
    pub path: Arc<Path>,
    pub kind: Kind,
    pub name: FileName,
    pub header: Header,
    pub started: SystemTime,
    file: Option<File>,
    encoding: Option<Encoding>,
    offset: u64,
    backlog: bool,
}

/// Follows every recent game and chat log under one `Documents\EVE\logs` folder.
pub struct Tailer {
    spec: Arc<Spec>,
    logs_dir: PathBuf,
    options: TailOptions,
    files: HashMap<PathBuf, TailedFile>,
    last_scan: Option<SystemTime>,
}

impl Tailer {
    pub fn new(spec: Arc<Spec>, logs_dir: impl Into<PathBuf>, options: TailOptions) -> Self {
        Tailer { spec, logs_dir: logs_dir.into(), options, files: HashMap::new(), last_scan: None }
    }

    /// The files followed right now.
    pub fn files(&self) -> impl Iterator<Item = &TailedFile> {
        self.files.values()
    }

    /// Finds new files and reads new lines. `now` is the current time (passed in so tests
    /// can choose it).
    ///
    /// Lines come out in file order within each file; files are read in path order.
    pub fn poll(&mut self, now: SystemTime) -> Vec<TailEvent> {
        let due = match self.last_scan {
            None => true,
            Some(t) => now.duration_since(t).map_or(true, |d| d >= self.options.rescan_every),
        };
        if due {
            let first = self.last_scan.is_none();
            self.scan(now, first);
            self.last_scan = Some(now);
        }

        let mut paths: Vec<PathBuf> = self.files.keys().cloned().collect();
        paths.sort();
        let mut events = Vec::new();
        for path in paths {
            let file = self.files.get_mut(&path).expect("listed above");
            match read_new(file, &self.spec, &mut events) {
                Ok(()) => file.backlog = false,
                // Not readable right now (e.g. just deleted): drop the handle and try again
                // on the next poll; the next scan forgets the file if it is gone.
                Err(_) => file.file = None,
            }
        }
        events
    }

    /// Lists the log folders: starts following new recent files, forgets missing or old ones.
    fn scan(&mut self, now: SystemTime, first: bool) {
        let mut present = Vec::new();
        for kind in [Kind::Game, Kind::Chat] {
            let format = self.spec.format(kind);
            let Ok(entries) = std::fs::read_dir(self.logs_dir.join(&format.folder)) else {
                continue;
            };
            for entry in entries.flatten() {
                if !entry.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let Some(name) = format.parse_file_name(&file_name) else {
                    continue;
                };
                let Some(started) = name.started() else {
                    continue;
                };
                // A start time in the future (clock difference) counts as age 0.
                let age = now.duration_since(started).unwrap_or_default();
                if age > self.options.max_age {
                    continue;
                }
                let path = entry.path();
                present.push(path.clone());
                self.files.entry(path.clone()).or_insert_with(|| TailedFile {
                    path: Arc::from(path.as_path()),
                    kind,
                    name,
                    header: Header::default(),
                    started,
                    file: None,
                    encoding: None,
                    offset: 0,
                    backlog: first,
                });
            }
        }
        self.files.retain(|path, _| present.contains(path));
    }
}

/// Reads the complete lines added to `t` since the last call and appends them to `events`.
fn read_new(t: &mut TailedFile, spec: &Spec, events: &mut Vec<TailEvent>) -> io::Result<()> {
    if t.file.is_none() {
        t.file = Some(File::open(&t.path)?);
    }
    let file = t.file.as_mut().expect("opened above");

    // Shorter than what was read: the file was cut or replaced. Start again.
    if file.metadata()?.len() < t.offset {
        t.offset = 0;
        t.encoding = None;
        t.header = Header::default();
    }

    file.seek(SeekFrom::Start(t.offset))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;

    let mut start = 0;
    let encoding = match t.encoding {
        Some(e) => e,
        None => {
            // Wait until the byte order mark (up to 3 bytes) can be read.
            if buf.len() < 3 {
                return Ok(());
            }
            let (e, bom) = Encoding::detect(&buf);
            t.encoding = Some(e);
            start = bom;
            e
        }
    };
    let complete = encoding.complete_len(&buf[start..]);
    t.offset += (start + complete) as u64;
    if complete == 0 {
        return Ok(());
    }

    let text = encoding.decode(&buf[start..start + complete]);
    let format = spec.format(t.kind);
    for row in split_lines(&text) {
        if format.read_header_row(row, &mut t.header) {
            continue;
        }
        let Some(line) = format.parse_line(row) else {
            continue;
        };
        events.push(TailEvent {
            path: t.path.clone(),
            kind: t.kind,
            character: t.header.listener().map(str::to_owned),
            character_id: t.name.character_id.clone(),
            channel: t.name.channel.clone(),
            signal: spec.classify_line(t.kind, &line),
            line,
            backlog: t.backlog,
        });
    }
    Ok(())
}
