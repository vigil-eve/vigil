//! Tailer tests: copies of data/fixtures written into a temporary logs folder, whole or a few
//! bytes at a time, must give exactly the lines and matches of a whole-file parse (which
//! tests/fixtures.rs checks against expected.json).

use log_reader::{Kind, LogFile, LogLine, Match, Spec, TailEvent, TailOptions, Tailer};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const FIXTURES: [(Kind, &str); 4] = [
    (Kind::Game, "Gamelogs/20261201_180000_90000001.txt"),
    (Kind::Game, "Gamelogs/20261201_180001_90000002.txt"),
    (Kind::Chat, "Chatlogs/Local_20261201_180000_90000001.txt"),
    (Kind::Chat, "Chatlogs/Fleet_20261201_180000_90000001.txt"),
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn spec() -> Arc<Spec> {
    Arc::new(Spec::from_path(repo().join("data/patterns/vigil_log_patterns.json")).unwrap())
}

fn fixture(rel: &str) -> Vec<u8> {
    fs::read(repo().join("data/fixtures").join(rel)).unwrap()
}

/// 2026-12-01 18:00:00 UTC, when the fixture sessions start.
fn fixture_start() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_148_000)
}

/// An empty logs folder (with Gamelogs and Chatlogs) unique to one test.
struct TempLogs(PathBuf);

impl TempLogs {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("vigil-tail-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Gamelogs")).unwrap();
        fs::create_dir_all(dir.join("Chatlogs")).unwrap();
        TempLogs(dir)
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for TempLogs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn instant_rescan() -> TailOptions {
    TailOptions { rescan_every: Duration::ZERO, ..TailOptions::default() }
}

/// Lines and matches of a whole-file parse.
fn whole_file(spec: &Spec, kind: Kind, rel: &str) -> (String, Vec<(LogLine, Option<Match>)>) {
    let bytes = fixture(rel);
    let log = LogFile::parse(spec, kind, rel.rsplit('/').next().unwrap(), &bytes);
    let listener = log.header.listener().unwrap().to_owned();
    let lines = log.lines.into_iter().map(|l| (spec.classify_line(kind, &l), l)).map(|(m, l)| (l, m)).collect();
    (listener, lines)
}

/// Checks the events of each fixture against a whole-file parse. Returns the line count.
fn check(spec: &Spec, logs: &TempLogs, events: &[TailEvent], backlog: bool) -> usize {
    let mut by_file: BTreeMap<PathBuf, Vec<&TailEvent>> = BTreeMap::new();
    for e in events {
        by_file.entry(e.path.to_path_buf()).or_default().push(e);
    }
    let mut total = 0;
    for (kind, rel) in FIXTURES {
        let (listener, expected) = whole_file(spec, kind, rel);
        let got = by_file.remove(&logs.path(rel)).unwrap_or_default();
        assert_eq!(got.len(), expected.len(), "{rel}: line count");
        for (i, (e, (line, m))) in got.iter().zip(&expected).enumerate() {
            assert_eq!(&e.line, line, "{rel} line {}", i + 1);
            assert_eq!(&e.signal, m, "{rel} line {}", i + 1);
            assert_eq!(e.kind, kind);
            assert_eq!(e.character.as_deref(), Some(listener.as_str()), "{rel} line {}", i + 1);
            assert_eq!(e.backlog, backlog, "{rel} line {}", i + 1);
        }
        total += got.len();
    }
    assert!(by_file.is_empty(), "events from unexpected files: {:?}", by_file.keys());
    total
}

#[test]
fn files_present_at_start_are_read_as_backlog() {
    let logs = TempLogs::new("backlog");
    for (_, rel) in FIXTURES {
        fs::write(logs.path(rel), fixture(rel)).unwrap();
    }
    let spec = spec();
    let mut tailer = Tailer::new(spec.clone(), &logs.0, TailOptions::default());
    let now = fixture_start() + Duration::from_secs(3600);

    let events = tailer.poll(now);
    assert_eq!(check(&spec, &logs, &events, true), 82);
    assert_eq!(tailer.files().count(), 4);
    assert!(tailer.poll(now + Duration::from_secs(1)).is_empty(), "nothing new on the next poll");
    drop(tailer);
}

#[test]
fn lines_written_a_few_bytes_at_a_time_are_live_and_whole() {
    let logs = TempLogs::new("chunks");
    let spec = spec();
    let mut tailer = Tailer::new(spec.clone(), &logs.0, instant_rescan());
    let mut now = fixture_start();
    assert!(tailer.poll(now).is_empty());

    // 7 bytes at a time: splits lines, CRLF pairs and UTF-16 units.
    let mut events = Vec::new();
    for (_, rel) in FIXTURES {
        let bytes = fixture(rel);
        let mut out = OpenOptions::new().create(true).append(true).open(logs.path(rel)).unwrap();
        for chunk in bytes.chunks(7) {
            out.write_all(chunk).unwrap();
            out.flush().unwrap();
            now += Duration::from_millis(250);
            events.extend(tailer.poll(now));
        }
    }
    assert_eq!(check(&spec, &logs, &events, false), 82);
    drop(tailer);
}

#[test]
fn sessions_older_than_26_hours_are_ignored() {
    let logs = TempLogs::new("old");
    for (_, rel) in FIXTURES {
        fs::write(logs.path(rel), fixture(rel)).unwrap();
    }
    let spec = spec();

    let mut tailer = Tailer::new(spec.clone(), &logs.0, instant_rescan());
    assert!(tailer.poll(fixture_start() + Duration::from_secs(27 * 3600)).is_empty());
    assert_eq!(tailer.files().count(), 0);

    // A followed file is dropped once its session passes 26 h.
    let mut tailer = Tailer::new(spec.clone(), &logs.0, instant_rescan());
    assert_eq!(tailer.poll(fixture_start() + Duration::from_secs(25 * 3600)).len(), 82);
    tailer.poll(fixture_start() + Duration::from_secs(26 * 3600 + 2));
    assert_eq!(tailer.files().count(), 0);
}

#[test]
fn a_file_cut_short_is_read_again_from_the_start() {
    let logs = TempLogs::new("cut");
    let rel = FIXTURES[0].1;
    let spec = spec();
    let mut tailer = Tailer::new(spec.clone(), &logs.0, instant_rescan());
    let now = fixture_start() + Duration::from_secs(60);
    tailer.poll(now);

    fs::write(logs.path(rel), fixture(rel)).unwrap();
    let first = tailer.poll(now + Duration::from_secs(1));
    assert_eq!(first.len(), whole_file(&spec, Kind::Game, rel).1.len());

    // Replace the content with only its first half: re-read from the start.
    let bytes = fixture(rel);
    let half = &bytes[..bytes.len() / 2];
    fs::write(logs.path(rel), half).unwrap();
    let again = tailer.poll(now + Duration::from_secs(2));
    let expected = LogFile::parse(&spec, Kind::Game, "20261201_180000_90000001.txt", half);
    // The half file may end mid-line; that unfinished line is not read yet.
    assert!(!again.is_empty() && again.len() <= expected.lines.len());
    assert!(again.iter().zip(&expected.lines).all(|(e, l)| &e.line == l));
    assert_eq!(again[0].character.as_deref(), Some("Test Pilot Alpha"));
}

#[test]
fn deleted_files_are_forgotten() {
    let logs = TempLogs::new("deleted");
    let rel = FIXTURES[2].1;
    fs::write(logs.path(rel), fixture(rel)).unwrap();
    let mut tailer = Tailer::new(spec(), &logs.0, instant_rescan());
    let now = fixture_start() + Duration::from_secs(60);
    assert!(!tailer.poll(now).is_empty());
    assert_eq!(tailer.files().count(), 1);

    fs::remove_file(logs.path(rel)).unwrap();
    assert!(tailer.poll(now + Duration::from_secs(1)).is_empty());
    assert_eq!(tailer.files().count(), 0);
}

#[test]
fn files_whose_names_do_not_match_are_skipped() {
    let logs = TempLogs::new("names");
    fs::write(logs.path("Gamelogs/notes.txt"), b"[ 2026.12.01 18:00:00 ] (None) Ship stopping\r\n").unwrap();
    let mut tailer = Tailer::new(spec(), &logs.0, instant_rescan());
    assert!(tailer.poll(fixture_start()).is_empty());
    assert_eq!(tailer.files().count(), 0);
}
