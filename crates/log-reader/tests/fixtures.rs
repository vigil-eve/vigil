//! Runs every line in data/fixtures and compares with data/fixtures/expected.json.
//!
//! This is the Rust twin of `tools/test_fixtures.py`: both must give the same result
//! (82 lines, 0 failures, every signal covered).

use log_reader::{Kind, LogFile, Spec};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Expected {
    files: Vec<ExpectedFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedFile {
    file: String,
    kind: Kind,
    listener: String,
    character_id: Option<String>,
    channel: Option<String>,
    lines: Vec<ExpectedLine>,
}

#[derive(Deserialize)]
struct ExpectedLine {
    signal: Option<String>,
    groups: BTreeMap<String, String>,
    sender: Option<String>,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn fixtures_match_expected_json() {
    let root = repo();
    let spec = Spec::from_path(root.join("data/patterns/vigil_log_patterns.json")).expect("patterns file");
    let fixtures = root.join("data/fixtures");
    let expected: Expected =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("expected.json")).unwrap()).unwrap();

    let mut fails = Vec::new();
    let mut checked = 0;
    let mut seen = BTreeSet::new();

    for f in &expected.files {
        let path = fixtures.join(&f.file);
        let base = path.file_name().unwrap().to_str().unwrap().to_owned();
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let log = LogFile::parse(&spec, f.kind, &base, &bytes);

        match &log.name {
            None => fails.push(format!("{base}: file name does not match")),
            Some(name) => {
                if f.character_id.is_some() && name.character_id != f.character_id {
                    fails.push(format!("{base}: character ID {:?}", name.character_id));
                }
                if f.channel.is_some() && name.channel != f.channel {
                    fails.push(format!("{base}: channel {:?}", name.channel));
                }
            }
        }
        if log.header.all("listener") != [f.listener.clone()] {
            fails.push(format!("{base}: listener {:?}", log.header.all("listener")));
        }
        if log.lines.len() != f.lines.len() {
            fails.push(format!("{base}: {} lines parsed, {} expected", log.lines.len(), f.lines.len()));
        }

        for (i, (line, exp)) in log.lines.iter().zip(&f.lines).enumerate() {
            checked += 1;
            if let Some(sender) = &exp.sender {
                if line.sender.as_ref() != Some(sender) {
                    fails.push(format!("{base} line {}: sender {:?}, expected {sender:?}", i + 1, line.sender));
                }
            }
            let got = spec.classify_line(f.kind, line);
            let signal = got.as_ref().map(|m| m.signal.clone());
            let groups = got.map(|m| m.groups).unwrap_or_default();
            seen.insert(signal.clone());
            let bad = exp.groups.iter().any(|(k, v)| groups.get(k) != Some(v));
            if signal != exp.signal || bad {
                fails.push(format!(
                    "{base} line {}: got {signal:?} {groups:?}, expected {:?} {:?}",
                    i + 1,
                    exp.signal,
                    exp.groups
                ));
            }
        }
    }

    let all: BTreeSet<&str> = spec.signals.iter().map(String::as_str).collect();
    let seen: BTreeSet<&str> = seen.iter().flatten().map(String::as_str).collect();
    let missing: Vec<&str> = all.difference(&seen).copied().collect();
    println!(
        "{checked} lines checked, {} failures; {}/{} signals covered",
        fails.len(),
        all.intersection(&seen).count(),
        all.len()
    );
    println!("signals without a fixture line: {missing:?}");
    for x in &fails {
        println!("FAIL {x}");
    }

    assert!(fails.is_empty(), "{} fixture failures (see FAIL lines above)", fails.len());
    assert_eq!(checked, 82, "expected.json should cover 82 lines");
    assert!(missing.is_empty(), "signals without a fixture line: {missing:?}");
}
