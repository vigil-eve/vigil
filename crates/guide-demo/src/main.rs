//! Invented copies (a d-scan and probe results) run through Vigil's real parsers and d-scan
//! analysis, written as JSON for the setup guide's pictures (tools/guide_shots.mjs,
//! docs/GUIDE.md).
//!
//!     cargo run -p guide-demo -- out.json
//!
//! Everything here is made up: item names are "Guide Item N", the sites are real site types
//! from the shipped site data, signature IDs are invented. Never shipped.

use serde_json::json;

/// A d-scan copy as EVE writes it: type ID, item name, type name, distance (km).
fn dscan_text(lines: &[(u32, &str, u32, u32)]) -> String {
    let mut n = 0;
    let mut out = String::new();
    for &(id, ty, count, km) in lines {
        for i in 0..count {
            n += 1;
            out.push_str(&format!(
                "{id}\tGuide Item {n}\t{ty}\t{} km\r\n",
                km + i * 37
            ));
        }
    }
    out
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: guide-demo OUT.json");
    let dict = copies::dscan::Dictionary::from_json(
        include_str!("../../../data/sde/vigil_dscan_dictionary.json"),
        include_str!("../../../data/sde/vigil_npc_names.json"),
    )
    .expect("d-scan dictionary");

    // A small strategic cruiser gang in a wormhole, with logi, a dictor and combat probes out.
    let scan = dscan_text(&[
        (29990, "Loki", 2, 2_400),
        (29986, "Legion", 3, 3_100),
        (11987, "Guardian", 2, 3_400),
        (22456, "Sabre", 1, 1_900),
        (33470, "Stratios", 1, 8_800),
        (2185, "Hammerhead II", 5, 3_000),
        (30028, "Combat Scanner Probe I", 4, 150_000),
        (35832, "Astrahus", 1, 420_000),
    ]);
    let Some(copies::Copy::Dscan { rows }) = copies::parse(&scan) else {
        panic!("not a d-scan")
    };
    let report = copies::dscan::analyse(&rows, &dict, true);

    // Probe results in a C3: EVE's six columns (ID, kind, group, name, signal, distance).
    let probes = [
        "QRV-482\tCosmic Signature\tRelic Site\tForgotten Frontier Quarantine Outpost\t100.0%\t4.12 AU",
        "KTZ-115\tCosmic Signature\tGas Site\tBarren Perimeter Reservoir\t100.0%\t7.80 AU",
        "MNB-903\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t2.35 AU",
        "XHD-260\tCosmic Signature\tData Site\tUnsecured Frontier Receiver\t100.0%\t11.4 AU",
        "PLO-731\tCosmic Signature\t\t\t18.4%\t21.0 AU",
        "WDE-054\tCosmic Signature\t\t\t0.0%\t",
        "AZC-318\tCosmic Anomaly\tCombat Site\tFortification Frontier Stronghold\t100.0%\t6.02 AU",
        "BRF-647\tCosmic Anomaly\tCombat Site\tSolar Cell\t100.0%\t9.33 AU",
    ]
    .join("\r\n");
    let Some(probe_copy) = copies::parse(&probes) else {
        panic!("not probe results")
    };

    let json = json!({
        "dscan": { "copy": copies::Copy::Dscan { rows }, "report": report },
        "probes": { "copy": probe_copy },
    });
    std::fs::write(&out, serde_json::to_string_pretty(&json).unwrap()).expect("write");
}
