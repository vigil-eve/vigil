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
