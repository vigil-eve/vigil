//! Invented samples in the formats EVE copies (tab-separated columns, CRLF line ends).
//! No real pilot, corporation or ship name appears here.

use copies::{parse, Copy, DscanRow, FitItem, SigKind};

const PROBES: &str = "AAA-111\tCosmic Anomaly\tCombat Site\tFrontier Command Post\t100.0%\t17.92 AU\r\n\
BBB-222\tCosmic Signature\t\t\t0.0%\t24.98 AU\r\n\
CCC-333\tCosmic Signature\tGas Site\tOrdinary Perimeter Reservoir\t100.0%\t21.88 AU\r\n\
DDD-444\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t20.57 AU\r\n\
EEE-555\tCosmic Signature\t\t\t12.5%\t3.00 AU\r\n";

const DSCAN: &str = "59584\tТестовый страж SCC Security Commander\tSCC Security Commander\t-\r\n\
59584\tТестовый страж SCC Security Commander\tSCC Security Commander\t-\r\n\
11969\tTest Pilot Alpha's ride\tArazu\t-\r\n\
33475\tMobile Tractor Unit\tMobile Tractor Unit\t1,234 km\r\n\
17715\tTest Pilot Bravo\tGila\t2.5 AU\r\n";

const LOCAL: &str = "Test Pilot Alpha\r\nTest Pilot Bravo\r\nO'Test Charlie\r\nPilot-Delta\r\nxyz\r\n";

const FIT: &str = "[Arazu, Test fit]\r\n\
Damage Control II\r\n\
\r\n\
Warp Disruptor II\r\n\
Warp Scrambler II /OFFLINE\r\n\
[Empty High slot]\r\n\
Light Neutron Blaster II, Null S\r\n\
\r\n\
Hobgoblin II x5\r\n";

#[test]
fn probe_results_scanned_and_not() {
    let Some(Copy::Probes { sigs }) = parse(PROBES) else { panic!("probes") };
    assert_eq!(sigs.len(), 5);
    assert_eq!(sigs[0].id, "AAA-111");
    assert_eq!(sigs[0].kind, SigKind::Anomaly);
    assert_eq!(sigs[0].group.as_deref(), Some("Combat Site"));
    assert_eq!(sigs[0].name.as_deref(), Some("Frontier Command Post"));
    assert_eq!((sigs[0].signal, sigs[0].au), (100.0, Some(17.92)));
    assert_eq!((sigs[1].group.as_deref(), sigs[1].name.as_deref(), sigs[1].signal), (None, None, 0.0), "not scanned yet");
    assert_eq!(sigs[3].group.as_deref(), Some("Wormhole"));
    assert_eq!(sigs[4].signal, 12.5);
}

#[test]
fn dscan_keeps_types_not_item_names() {
    let Some(Copy::Dscan { rows }) = parse(DSCAN) else { panic!("d-scan") };
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2], DscanRow { type_id: 11969, type_name: "Arazu".into(), km: None });
    assert_eq!(rows[3].km, Some(1234.0));
    assert!((rows[4].km.unwrap() - 2.5 * 149_597_870.7).abs() < 1.0);
    // The parsed result holds no item name (they are often chosen by the pilot).
    let json = serde_json::to_string(&Copy::Dscan { rows }).unwrap();
    assert!(!json.contains("Test Pilot") && !json.contains("Тестовый"), "{json}");
}

#[test]
fn local_list() {
    let Some(Copy::Local { pilots }) = parse(LOCAL) else { panic!("local") };
    assert_eq!(pilots, ["Test Pilot Alpha", "Test Pilot Bravo", "O'Test Charlie", "Pilot-Delta", "xyz"]);
}

#[test]
fn eft_fit() {
    let Some(Copy::Fit(fit)) = parse(FIT) else { panic!("fit") };
    assert_eq!(fit.ship, "Arazu");
    let names: Vec<&str> = fit.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Damage Control II", "Warp Disruptor II", "Warp Scrambler II", "Light Neutron Blaster II", "Hobgoblin II"]);
    assert!(fit.items[2].offline);
    assert_eq!(fit.items[3].charge.as_deref(), Some("Null S"));
    assert_eq!(fit.items[4], FitItem { name: "Hobgoblin II".into(), charge: None, count: 5, offline: false });
}

#[test]
fn tabs_turned_into_spaces_still_read() {
    let spaced = PROBES.replace('\t', "    ");
    assert!(matches!(parse(&spaced), Some(Copy::Probes { sigs }) if sigs.len() == 5 && sigs[1].name.is_none()));
    assert!(matches!(parse(&DSCAN.replace('\t', "    ")), Some(Copy::Dscan { rows }) if rows.len() == 5));
}

#[test]
fn other_text_is_not_read() {
    for text in [
        "",
        "   \r\n",
        "o7",
        "anyone around? need a scout",
        "https://zkillboard.com/system/30000142/",
        "Jita IV - Moon 4 - Caldari Navy Assembly Plant",
        "AAA-111\tCosmic Anomaly\tCombat Site", // a probe line cut short
        "[not a fit]",
        "line one\tcolumn two",
    ] {
        assert_eq!(parse(text), None, "{text:?}");
    }
    // One mixed line spoils the whole copy: it is not partly read.
    assert_eq!(parse(&format!("{PROBES}hello there, pilot\r\n")), None);
}

#[test]
fn labels() {
    assert_eq!(parse(PROBES).unwrap().label(), "PROBES");
    assert_eq!(parse(DSCAN).unwrap().label(), "D-SCAN");
    assert_eq!(parse(LOCAL).unwrap().label(), "LOCAL");
    assert_eq!(parse(FIT).unwrap().label(), "FIT");
}

// ---- Locations (saved bookmarks; LOCATIONS_COPY_PROMPT.md) -------------------------------------
// Site names are EVE's own; character and folder names are invented.

use copies::{parse_with, Bookmark, SiteMatch};

/// A stand-in for the app's site guides: the longest of these names in a text, as whole words,
/// any case.
fn site(text: &str) -> Option<SiteMatch> {
    const KNOWN: [(&str, &str); 6] = [
        ("Barren Perimeter Reservoir", "Gas Site"),
        ("Forgotten Frontier Evacuation Center", "Relic Site"),
        ("Vast Frontier Reservoir", "Gas Site"),
        ("Bountiful Frontier Reservoir", "Gas Site"),
        ("Ruins", "Combat Site"),
        ("Frontier Reservoir", "Gas Site"),
    ];
    let words = |s: &str| s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let have = words(text);
    KNOWN
        .iter()
        .filter(|(name, _)| {
            let want = words(name);
            have.windows(want.len()).any(|w| w == want.as_slice())
        })
        .max_by_key(|(name, _)| words(name).len())
        .map(|(name, group)| SiteMatch { name: name.to_string(), group: Some(group.to_string()), words: words(name).len() })
}

fn system(text: &str) -> Option<String> {
    ["J114342", "Jita"].iter().find(|s| s.eq_ignore_ascii_case(text.trim())).map(|s| s.to_string())
}

fn read(text: &str) -> Option<Copy> {
    parse_with(text, &site, &system)
}

fn sites(text: &str) -> (Vec<Bookmark>, u32) {
    match read(text) {
        Some(Copy::Locations { sites, others }) => (sites, others),
        other => panic!("not Locations: {other:?}"),
    }
}

const LOCATIONS: &str = "LQB-260 Barren Perimeter Reservoir\tTest Pilot Alpha / Scannables\t2026.12.23 16:20\r\n\
MHU-126 Forgotten Frontier Evacuation Center\tTest Pilot Alpha / Scannables\t2026.12.23 16:17\r\n\
MXK-964 Vast Frontier Reservoir\tTest Pilot Alpha / Scannables\t2026.12.23 16:18\r\n\
PVQ-568 Forgotten Frontier Evacuation Center\tTest Pilot Alpha / Scannables\t2026.12.23 16:17\r\n\
VVO-647 Bountiful Frontier Reservoir\tTest Pilot Alpha / Scannables\t2026.12.24 18:42\r\n";

#[test]
fn the_owners_example_is_five_sites_with_their_ids() {
    let (s, others) = sites(LOCATIONS);
    assert_eq!(others, 0);
    let got: Vec<(Option<&str>, &str, Option<&str>)> = s.iter().map(|b| (b.id.as_deref(), b.name.as_str(), b.group.as_deref())).collect();
    assert_eq!(
        got,
        [
            (Some("LQB-260"), "Barren Perimeter Reservoir", Some("Gas Site")),
            (Some("MHU-126"), "Forgotten Frontier Evacuation Center", Some("Relic Site")),
            (Some("MXK-964"), "Vast Frontier Reservoir", Some("Gas Site")),
            (Some("PVQ-568"), "Forgotten Frontier Evacuation Center", Some("Relic Site")),
            (Some("VVO-647"), "Bountiful Frontier Reservoir", Some("Gas Site")),
        ]
    );
    assert!(s.iter().all(|b| b.system.is_none()), "no solar system column");
    assert_eq!(read(LOCATIONS).unwrap().label(), "LOCATIONS");
}

#[test]
fn columns_in_another_order_extra_columns_and_spaces_for_tabs() {
    let reordered = "2026.12.23 16:20\tJ114342\t3\tTest Folder\tLQB-260 Barren Perimeter Reservoir\tsome notes\r\n\
2026.12.23 16:18\tJita\t0\tTest Folder\tMXK-964 Vast Frontier Reservoir\t\r\n";
    let (s, _) = sites(reordered);
    assert_eq!((s[0].id.as_deref(), s[0].name.as_str(), s[0].system.as_deref()), (Some("LQB-260"), "Barren Perimeter Reservoir", Some("J114342")));
    assert_eq!(s[1].system.as_deref(), Some("Jita"));
    let spaced = LOCATIONS.replace('\t', "    ");
    assert_eq!(sites(&spaced).0, sites(LOCATIONS).0, "tabs turned into four spaces");
}

#[test]
fn labels_with_only_the_name_added_words_or_another_case() {
    let (s, _) = sites("Barren Perimeter Reservoir\tTest Folder\r\nMXK-964 Vast Frontier Reservoir - done\tTest Folder\r\nbountiful frontier RESERVOIR gas 2\tTest Folder\r\n");
    assert_eq!(s.iter().map(|b| (b.id.as_deref(), b.name.as_str())).collect::<Vec<_>>(), [
        (None, "Barren Perimeter Reservoir"),
        (Some("MXK-964"), "Vast Frontier Reservoir"),
        (None, "Bountiful Frontier Reservoir"),
    ]);
    assert_eq!(sites("ABC-123 Vast Frontier Reservoir\r\n").0[0].name, "Vast Frontier Reservoir", "the longest name wins");
}

#[test]
fn bookmarks_without_a_known_site_are_only_counted() {
    let mixed = "LQB-260 Barren Perimeter Reservoir\tTest Folder\r\nHome station\tTest Folder\r\nsafe 1\tTest Folder\r\nK162 to Jita\tTest Folder\r\n";
    let (s, others) = sites(mixed);
    assert_eq!((s.len(), others), (1, 3));
}

#[test]
fn one_line_without_a_tab() {
    let (s, others) = sites("LQB-260 Barren Perimeter Reservoir");
    assert_eq!((s.len(), others, s[0].id.as_deref()), (1, 0, Some("LQB-260")));
}

#[test]
fn a_label_only_copy_is_never_read_as_local() {
    let labels = "LQB-260 Barren Perimeter Reservoir\r\nMXK-964 Vast Frontier Reservoir\r\nsafe 1\r\ngas 2\r\n";
    assert!(matches!(parse(labels), Some(Copy::Local { .. })), "plain parse would: the trap");
    let (s, others) = sites(labels);
    assert_eq!((s.len(), others), (2, 2), "an ID and a site on one line is enough");
    // Names only, no IDs: more than half the lines.
    assert!(matches!(read("Barren Perimeter Reservoir\r\nVast Frontier Reservoir\r\nsafe 1\r\n"), Some(Copy::Locations { .. })));
    // A one-word site counts only after an ID.
    assert!(matches!(read("ABC-123 Ruins\r\n"), Some(Copy::Locations { .. })));
}

#[test]
fn a_real_local_list_stays_local() {
    assert_eq!(read(LOCAL), parse(LOCAL));
    // Pilots whose names hold a site's words: a one-word site, or one two-word site among others.
    let local = "Ruins Walker\r\nTest Pilot Alpha\r\nFrontier Reservoir\r\nTest Pilot Bravo\r\n";
    assert!(matches!(read(local), Some(Copy::Local { pilots }) if pilots.len() == 4));
    assert!(matches!(read("Ruins\r\n"), Some(Copy::Local { .. })), "a pilot named like a one-word site");
    // Scanner, d-scan and fits come first.
    assert_eq!(read(PROBES), parse(PROBES));
    assert_eq!(read(DSCAN), parse(DSCAN));
    assert_eq!(read(FIT), parse(FIT));
}

#[test]
fn nothing_but_ids_site_names_groups_systems_and_counts_is_kept() {
    let text = "LQB-260 Barren Perimeter Reservoir - my words\tTest Pilot Alpha / Test Folder\t2026.12.23 16:20\tJ114342\tTest notes here\r\nHome station\tTest Pilot Alpha / Test Folder\t2026.12.23 16:21\tJita\t\r\n";
    let json = serde_json::to_string(&read(text).unwrap()).unwrap();
    for gone in ["my words", "Test Pilot Alpha", "Test Folder", "2026.12", "16:20", "notes", "Home station", "Jita"] {
        assert!(!json.contains(gone), "{gone} kept: {json}");
    }
    assert_eq!(json, r#"{"kind":"locations","sites":[{"id":"LQB-260","name":"Barren Perimeter Reservoir","group":"Gas Site","system":"J114342"}],"others":1}"#);
}
