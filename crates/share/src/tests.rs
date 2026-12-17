use super::local::{OrgIn, PilotIn};
use super::*;
use copies::dscan::{analyse, Dictionary, Report};

const VIEWER: &str = "https://vigil-eve.github.io/vigil/share/";
/// 2026-12-16 19:42 UTC.
const AT: i64 = 1_797_450_120_000;

fn dict() -> Dictionary {
    Dictionary::from_json(include_str!("../../../data/sde/vigil_dscan_dictionary.json"), include_str!("../../../data/sde/vigil_npc_names.json")).unwrap()
}

/// A d-scan copy: (type ID, type name, how many). Item names are invented.
fn scan(lines: &[(u32, &str, u32)]) -> Report {
    let text = copy_of(lines);
    match copies::parse(&text) {
        Some(copies::Copy::Dscan { rows }) => analyse(&rows, &dict(), true),
        other => panic!("not a d-scan: {other:?}"),
    }
}

fn copy_of(lines: &[(u32, &str, u32)]) -> String {
    lines.iter().flat_map(|&(id, ty, n)| (0..n).map(move |i| format!("{id}\tSecret Item {i}\t{ty}\t{} km\r\n", 1000 + i))).collect()
}

const GANG: [(u32, &str, u32); 8] = [
    (11995, "Onyx", 1),
    (29990, "Loki", 2),
    (11987, "Guardian", 2),
    (17738, "Machariel", 8),
    (22544, "Hulk", 1),
    (30028, "Combat Scanner Probe I", 4),
    (33475, "Mobile Tractor Unit", 1),
    (26468, "Rifter Wreck", 7),
];

fn gang() -> Report {
    scan(&GANG)
}

/// A small generator, so the tests give the same pilots every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

fn org(id: u32, what: &str) -> OrgIn {
    OrgIn { id, name: Some(format!("Test {what} {id}")), ticker: Some(format!("T{}", id % 1000)), npc: id < 2_000_000 }
}

/// Invented pilots in invented corporations, IDs as spread out as EVE's.
fn pilots(n: usize) -> Vec<PilotIn> {
    let mut d = Dice(7);
    (0..n)
        .map(|i| {
            let corp = d.roll(1 + n as u64 / 3) as u32;
            let (kills, danger) = (d.roll(3000) as u32, d.roll(101) as u32);
            PilotIn {
                name: format!("Tst Plt {:x}{i}", d.roll(1 << 30)),
                id: (i % 17 != 16).then(|| 2_112_000_000 + d.roll(10_000_000) as u32),
                corp: Some(if corp == 0 { org(1_000_000 + d.roll(200) as u32, "Corp") } else { org(98_000_000 + corp * 7919, "Corp") }),
                alliance: (corp % 3 == 1).then(|| org(99_000_000 + corp * 101, "Alliance")),
                stats: (i < 100).then_some((kills, danger, danger >= 50 && kills >= 10)),
                wh: corp % 4 == 1,
            }
        })
        .collect()
}

#[test]
fn a_dscan_comes_back_the_same() {
    let r = gang();
    let head = Head::new(AT, Some(31_000_005));
    let l = dscan_link(VIEWER, &head, &r);
    assert!(l.starts_with("https://vigil-eve.github.io/vigil/share/#v1.d."), "{l}");
    assert_eq!(decode(&l), Some((head, Body::Dscan(Dscan::from(&r)))));
    let hidden = dscan_link(VIEWER, &Head::new(AT, None), &r);
    assert_eq!(decode(&hidden).unwrap().0.system, None);
}

#[test]
fn a_local_comes_back_the_same() {
    let l = Local::new(&pilots(30), false, true);
    let head = Head::new(AT, Some(30_000_142));
    assert_eq!(decode(&l.link(VIEWER, &head)), Some((head, Body::Local(l))));
}

#[test]
fn links_stay_under_the_limit_and_keep_their_totals() {
    let head = Head::new(AT, Some(31_000_005));
    let mut listed = Vec::new();
    for n in (1..60).chain([80, 100, 150, 200, 400, 1000]) {
        let full = Local::new(&pilots(n), false, false);
        let link = full.link(VIEWER, &head);
        assert!(link.len() <= MAX_LINK, "{n} pilots: {}", link.len());
        let Some((_, Body::Local(l))) = decode(&link) else { panic!("{n} pilots: not read back") };
        assert_eq!((l.total, l.dangerous, l.wh, l.unknown, l.with_stats), (full.total, full.dangerous, full.wh, full.unknown, full.with_stats));
        // Every known pilot is counted in one group.
        let grouped = l.corps.iter().map(|c| c.count).sum::<u32>() + l.rest + l.rest_npc;
        assert_eq!(grouped + l.unknown, l.total, "{n} pilots");
        // Those listed are the most dangerous, in order.
        assert!(l.pilots.iter().zip(&full.pilots).all(|(a, b)| (a.id, a.stats) == (b.id, b.stats)));
        listed.push((n, l.pilots.len(), l.pilots.iter().all(|p| p.name.is_some()), link.len()));
    }
    println!("(in Local, listed, with names, length) {listed:?}");
    assert!(listed.iter().filter(|x| x.0 <= 25).all(|x| x.2), "small Locals carry their names: {listed:?}");
    assert!(listed.last().unwrap().1 >= 50, "{listed:?}");
}

#[test]
fn the_worst_dscan_fits() {
    let ships: serde_json::Value = serde_json::from_str(include_str!("../../../data/sde/vigil_ship_types.json")).unwrap();
    let all: Vec<(u32, &str, u32)> =
        ships["ships"].as_array().unwrap().iter().enumerate().map(|(i, s)| (s["id"].as_u64().unwrap() as u32, s["name"].as_str().unwrap(), 1 + i as u32 % 7)).collect();
    let r = scan(&all);
    let l = dscan_link(VIEWER, &Head::new(AT, Some(31_000_005)), &r);
    assert!(l.len() <= MAX_LINK, "{}", l.len());
    let Some((_, Body::Dscan(d))) = decode(&l) else { panic!() };
    for (s, full) in d.signals.iter().zip(&r.signals) {
        assert_eq!(s.hulls.iter().map(|h| h.1).sum::<u32>() + s.more, full.hulls.iter().map(|h| h.1).sum::<u32>());
    }
}

#[test]
fn item_names_and_unknown_names_are_not_in_a_link() {
    let has = |l: &str, word: &str| {
        let raw = open(l).unwrap().1;
        raw.windows(word.len()).any(|w| w == word.as_bytes())
    };
    assert!(!has(&dscan_link(VIEWER, &Head::new(AT, None), &gang()), "Secret"));
    let mut p = pilots(5);
    p[2].id = None;
    p[2].name = "Some Copied Line".into();
    let l = Local::new(&p, false, false);
    let link = l.link(VIEWER, &Head::new(AT, None));
    assert!(has(&link, &p[0].name), "the check finds names that are there");
    assert!(!has(&link, "Some Copied Line"));
    assert_eq!((l.total, l.unknown), (5, 1));
}

#[test]
fn summaries() {
    assert_eq!(dscan_summary(&gang()), "Vigil d-scan: 14 ships · tackle gang · HIC ×1, Loki ×2, Machariel ×8, Guardian ×2 · DANGER");
    assert_eq!(dscan_summary(&scan(&[(28356, "Cosmic Anomaly", 3)])), "Vigil d-scan: no ships");
    let mut p = pilots(6);
    for (i, p) in p.iter_mut().enumerate() {
        p.corp = Some(org(if i < 4 { 98_000_777 } else { 1_000_005 }, "Corp"));
        p.stats = Some((20, if i < 2 { 80 } else { 10 }, i < 2));
        p.wh = i < 3;
    }
    assert_eq!(Local::new(&p, false, false).summary(), "Vigil Local: 6 · 2 dangerous · 3 in WH groups · biggest: [T777] ×4");
    assert_eq!(Local::new(&[], false, false).summary(), "Vigil Local: 0");
}

#[test]
fn damaged_links_are_refused() {
    let l = Local::new(&pilots(20), false, false).link(VIEWER, &Head::new(AT, Some(31_000_005)));
    for cut in l.find('#').unwrap()..l.len() - 1 {
        assert_eq!(decode(&l[..cut]), None, "cut at {cut}");
    }
    assert_eq!(decode("https://example.org/#v2.l.AAAA"), None);
    assert_eq!(decode(&l.replace("v1.l", "v1.x")), None);
    let bomb = link(VIEWER, 'l', &vec![0; MAX_UNPACKED + 1]);
    assert_eq!(decode(&bomb), None);
}

/// The same links for the viewer's own tests (tests/share). After changing a sample, run the
/// tests once with VIGIL_WRITE_SAMPLES=1. An existing v1 link must never stop working.
#[test]
fn the_viewer_tests_use_these_links() {
    use dscan::Line;
    let head = Head::new(AT, Some(31_000_005));
    let r = gang();
    let words = serde_json::json!({
        "lines": r.lines, "fleet": r.fleet,
        "conditions": r.conditions.iter().map(|c| serde_json::json!([c.what, c.why])).collect::<Vec<_>>(),
        "signals": r.signals.iter().map(|s| serde_json::json!([s.chip, s.label, s.hulls])).collect::<Vec<_>>(),
    });
    let local = Local::new(&pilots(20), false, false);
    let all_lines = [
        Line::StructuresOnly, Line::NoShips, Line::OneShip, Line::Small(9), Line::Medium(9), Line::LargeWithLogi(9),
        Line::Large(9), Line::Fleet(9), Line::LogiHeavy(9), Line::LogiHolds(9), Line::LogiLight(9), Line::TackleAndBubble,
    ];
    assert!(all_lines.iter().enumerate().all(|(i, l)| l.code().0 as usize == i));
    let sample = serde_json::json!({
        "dscan": { "link": dscan_link(VIEWER, &head, &r), "words": words, "text": copy_of(&GANG), "summary": dscan_summary(&r) },
        "dscan_hidden": { "link": dscan_link(VIEWER, &Head::new(AT, None), &r) },
        "local": {
            "link": local.link(VIEWER, &head), "summary": local.summary(), "total": local.total, "dangerous": local.dangerous, "wh": local.wh,
            "pilots": local.pilots.iter().map(|p| serde_json::json!([p.id, p.name, p.stats, p.dangerous, p.wh, p.corp.map(|i| &local.corps[i].ticker)])).collect::<Vec<_>>(),
        },
        "local_big": { "link": Local::new(&pilots(400), false, false).link(VIEWER, &head), "total": 400 },
        // Every word the viewer must know, by its code.
        "all_words": {
            "fleets": dscan::FLEETS,
            "signals": dscan::SIGNALS.iter().map(|s| serde_json::json!([s.0, s.1, s.2])).collect::<Vec<_>>(),
            "lines": all_lines.map(|l| l.text()),
        },
    });
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/share/samples.json");
    let text = serde_json::to_string_pretty(&sample).unwrap() + "\n";
    if std::env::var_os("VIGIL_WRITE_SAMPLES").is_some() {
        std::fs::write(path, &text).unwrap();
    }
    let kept = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert!(kept == text, "tests/share/samples.json differs: run once with VIGIL_WRITE_SAMPLES=1");
}
