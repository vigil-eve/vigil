//! The scripted tile timeline for the website GIF (`node tools/tiles_gif.mjs`, docs/TILES_GIF.md).
//!
//! Invented log lines go through the real patterns file and the real rules engine (crates/rules),
//! and the threat level through the real assessment (crates/threat), exactly as in the app. The
//! states are sampled once per GIF frame and written as JSON for the capture script, which plays
//! them into the real overlay page. Developer tool only: never part of the app.
//!
//!     cargo run -p tiles-demo -- <out.json> <frames per second>
//!
//! The demo's clock runs at real speed except while the fight calms down, where it runs fast so
//! the real hold times (red 10 s, lights 20 s, DANGER 30 min, intel 10 min) fit in the loop.

use log_reader::{Kind, Spec, TailEvent};
use rules::{Rules, RulesOptions};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use threat::{Attacker, Kill, Kills, Side};

const MAIN: &str = "Your main";
const HAULER: &str = "Your hauler";
const SCOUT: &str = "Your scout";
/// Invented systems: never shown in a frame (the tiles show the ship).
const SYSTEMS: [(&str, &str); 3] = [(MAIN, "Demo-Home"), (HAULER, "Demo-Haul"), (SCOUT, "Demo-Scout")];

/// GIF length: 9 beats of the front tile's 1.6 s pulse, so the loop has no jump.
const LENGTH_MS: u64 = 14_400;
/// When the intel channel says the hostiles 2 jumps away are clear (demo seconds).
const CLEAR_AT: f64 = 3.8;
/// 18:00:00 on 2026-12-01 (EVE time): the demo's second 0.
const T0: u64 = 1_796_083_200 + 18 * 3600;

/// The demo clock (seconds) at GIF time `g` (seconds).
fn sim(g: f64) -> f64 {
    // Real speed for the fight, then fast while it calms down, then real speed again.
    const KEYS: [(f64, f64); 5] = [(0.0, 0.0), (9.0, 9.0), (10.5, 30.0), (11.8, 7300.0), (14.4, 7302.6)];
    let i = KEYS.windows(2).position(|w| g <= w[1].0).unwrap_or(KEYS.len() - 2);
    let ((g0, s0), (g1, s1)) = (KEYS[i], KEYS[i + 1]);
    s0 + (g - g0) * (s1 - s0) / (g1 - g0)
}

fn hms(s: i64) -> String {
    let t = 18 * 3600 + s;
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// A line of the script: when (demo seconds), whose log, and the line.
struct Line {
    at: i64,
    kind: Kind,
    who: &'static str,
    row: String,
}

fn game(at: i64, who: &'static str, tag: &str, msg: &str) -> Line {
    Line { at, kind: Kind::Game, who, row: format!("[ 2026.12.01 {} ] ({tag}) {msg}", hms(at)) }
}

fn script() -> Vec<Line> {
    let mut lines = Vec::new();
    // Where everyone is (five minutes before the GIF starts, so NEW SYSTEM is long gone).
    for (who, system) in SYSTEMS {
        lines.push(Line {
            at: -300,
            kind: Kind::Chat,
            who,
            row: format!("[ 2026.12.01 {} ] EVE System > Channel changed to Local : {system}", hms(-300)),
        });
    }
    // 4-7 s: the hauler is shot, scrammed and neuted; the shield drains to about a third.
    for at in 4..=7 {
        lines.push(game(at, HAULER, "combat", "<color=0xffcc0000><b>290</b> from Hostile One[HOSTL](Loki) - Heavy Missile - Hits"));
    }
    lines.push(game(5, HAULER, "combat", "Warp scramble attempt from Hostile One [HOSTL] Loki to you!"));
    for at in 5..=7 {
        lines.push(game(at, HAULER, "combat", "<color=0xffe57f7f>120 GJ energy neutralized Hostile One - Heavy Energy Neutralizer II"));
    }
    // 6 s: the scout's cloak drops.
    lines.push(game(6, SCOUT, "notify", "Your cloak deactivates due to proximity to a nearby Mobile Observatory."));
    lines.sort_by_key(|l| l.at);
    lines
}

/// The copied fits' full HP (shield, armor, hull) and what the tiles show of them.
fn fits() -> Value {
    let fit = |ship: &str, id: u32, hp: [f64; 3], cap: f64| {
        json!({ "ship": ship, "ship_en": ship, "ship_type_id": id, "shield": hp[0], "armor": hp[1], "hull": hp[2],
                "shield_ehp": hp[0] * 1.5, "armor_ehp": hp[1] * 1.5, "hull_ehp": hp[2] * 1.5, "ehp": (hp[0] + hp[1] + hp[2]) * 1.5,
                "capacitor": cap, "cap_recharge": 180.0, "skills": 5, "at": 1_796_000_000_000u64 })
    };
    json!({
        MAIN: fit("Astero", 33468, [950.0, 1600.0, 900.0], 450.0),
        HAULER: fit("Epithal", 655, [1700.0, 1100.0, 2400.0], 300.0),
        SCOUT: fit("Heron", 605, [650.0, 450.0, 500.0], 250.0),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).expect("usage: tiles-demo <out.json> <fps>");
    let fps: u64 = args.get(2).and_then(|f| f.parse().ok()).expect("usage: tiles-demo <out.json> <fps>");

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spec = Arc::new(Spec::from_path(repo.join("data/patterns/vigil_log_patterns.json")).expect("patterns file"));
    let mut rules = Rules::new(RulesOptions::default());
    let fits = fits();

    let event = |l: &Line| {
        let line = spec.format(l.kind).parse_line(&l.row).unwrap_or_else(|| panic!("not a log line: {}", l.row));
        let signal = spec.classify_line(l.kind, &line);
        assert!(signal.is_some(), "no pattern matches: {}", l.row);
        let file = match l.kind {
            Kind::Game => format!("Gamelogs/{}.txt", l.who),
            _ => format!("Chatlogs/Local_{}.txt", l.who),
        };
        TailEvent {
            path: Arc::from(Path::new(&file)),
            kind: l.kind,
            character: Some(l.who.to_owned()),
            character_id: None,
            channel: (l.kind == Kind::Chat).then(|| "Local".to_owned()),
            signal,
            line,
            backlog: false,
        }
    };
    let clock = |s: f64| SystemTime::UNIX_EPOCH + Duration::from_millis((T0 as f64 * 1000.0 + s * 1000.0) as u64);

    // A kill near the hauler at 5 s (zKillboard's list): DANGER for 30 min, then ACTIVE, then
    // QUIET after 2 hours.
    let kill = Kill {
        id: 1,
        time: (T0 as i64 + 5) * 1000,
        victim_ship: Some(655),
        attackers: vec![Attacker { character: Some(1), corp: Some(2), alliance: None }],
        npc: false,
        location: None,
    };

    let lines = script();
    let mut next = 0;
    // Settle the start: the Local changes and their NEW SYSTEM words, long before second 0.
    while next < lines.len() && lines[next].at < 0 {
        rules.feed(&event(&lines[next]));
        next += 1;
    }
    rules.tick(clock(-1.0));
    rules.drain_outputs();
    // Each character's copied fit (the app does this when a fit is copied).
    for who in [MAIN, HAULER, SCOUT] {
        let f = &fits[who];
        rules.set_hp(who, Some([f["shield"].as_f64().unwrap(), f["armor"].as_f64().unwrap(), f["hull"].as_f64().unwrap()]));
    }

    let frames = LENGTH_MS * fps / 1000;
    let mut out_frames = Vec::new();
    for i in 0..frames {
        let g = i as f64 / fps as f64;
        let s = sim(g);
        while next < lines.len() && (lines[next].at as f64) <= s {
            rules.feed(&event(&lines[next]));
            next += 1;
        }
        rules.tick(clock(s));
        rules.drain_outputs();
        let now = (T0 as f64 * 1000.0 + s * 1000.0) as i64;
        let side = Side::default();
        let kills: Vec<Kill> = if s >= 5.0 { vec![kill.clone()] } else { vec![] };
        let mut systems = serde_json::Map::new();
        for (who, system) in SYSTEMS {
            let list: &[Kill] = if who == HAULER { &kills } else { &[] };
            systems.insert(system.into(), serde_json::to_value(threat::assess(Kills::List(list), None, &side, now)).unwrap());
        }
        // An intel channel report 2 jumps from the hauler at 2 s, then "clr" for that system just
        // before the attack: as on the app's intel board, the clear ends the hostile report and the
        // tile drops its tag (clear reports show none). Reports last 10 minutes.
        // (The app works out the jumps from the map; the systems here are invented.)
        let report = |at_ms: u64, text: &str, clear: bool| {
            json!({ "id": if clear { 2 } else { 1 }, "at": at_ms, "channel": "Intel", "reporter": "Demo Scout", "text": text,
                    "clear": clear, "count": if clear { Value::Null } else { json!(2) }, "ships": [], "tags": [],
                    "spots": [{ "system": "Demo-Next", "jumps": 2, "character": HAULER, "main": false }], "quiet": false })
        };
        let intel = if (2.0..CLEAR_AT).contains(&s) {
            json!([report((T0 + 2) * 1000, "Demo-Next +2", false)])
        } else if (CLEAR_AT..CLEAR_AT + 600.0).contains(&s) {
            json!([report(T0 * 1000 + (CLEAR_AT * 1000.0) as u64, "Demo-Next clr", true)])
        } else {
            json!([])
        };
        out_frames.push(json!({
            "g": g,
            "s": s,
            "now": now,
            "tiles": rules.tiles(),
            "threat": { "systems": systems, "groups": {}, "ships": {} },
            "intel": intel,
        }));
    }
    let doc = json!({ "fps": fps, "length_ms": LENGTH_MS, "front": MAIN, "fits": fits, "frames": out_frames });
    std::fs::write(out, serde_json::to_string(&doc).unwrap()).expect("write the timeline");
    println!("{frames} frames at {fps} fps written to {out}");
}
