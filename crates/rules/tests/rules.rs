//! Rules tests. Events are built from invented log lines run through the real patterns file,
//! so the signals and groups are the ones the app will see.

use log_reader::{Kind, Spec, TailEvent, TailOptions, Tailer};
use rules::{Act, CalloutKind, Colour, Deduper, Output, Rules, RulesOptions, Via, Visit, Word};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const A: &str = "Test Pilot Alpha";
const B: &str = "Test Pilot Bravo";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn spec() -> Arc<Spec> {
    Arc::new(Spec::from_path(repo().join("data/patterns/vigil_log_patterns.json")).unwrap())
}

/// `hh:mm:ss` on 2026-12-01 (EVE time).
fn at(hms: &str) -> SystemTime {
    let p: Vec<u64> = hms.split(':').map(|x| x.parse().unwrap()).collect();
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_083_200 + p[0] * 3600 + p[1] * 60 + p[2])
}

struct Run {
    spec: Arc<Spec>,
    rules: Rules,
}

impl Run {
    fn new() -> Self {
        Run { spec: spec(), rules: Rules::new(RulesOptions::default()) }
    }

    fn event(&self, kind: Kind, who: &str, file: &str, row: &str, backlog: bool) -> TailEvent {
        let line = self.spec.format(kind).parse_line(row).unwrap_or_else(|| panic!("not a log line: {row}"));
        TailEvent {
            path: Arc::from(Path::new(file)),
            kind,
            character: Some(who.to_owned()),
            character_id: None,
            channel: (kind == Kind::Chat).then(|| "Local".to_owned()),
            signal: self.spec.classify_line(kind, &line),
            line,
            backlog,
        }
    }

    /// A game log line at `hms` with `tag`, fed live.
    fn game(&mut self, who: &str, hms: &str, tag: &str, msg: &str) -> Vec<Output> {
        let e = self.event(Kind::Game, who, &format!("Gamelogs/{who}.txt"), &format!("[ 2026.12.01 {hms} ] ({tag}) {msg}"), false);
        self.rules.feed(&e);
        self.rules.drain_outputs()
    }

    fn game_backlog(&mut self, who: &str, hms: &str, tag: &str, msg: &str) {
        let e = self.event(Kind::Game, who, &format!("Gamelogs/{who}.txt"), &format!("[ 2026.12.01 {hms} ] ({tag}) {msg}"), true);
        self.rules.feed(&e);
    }

    /// A Local change line, fed live, from the Local log file `session`.
    fn local(&mut self, who: &str, session: &str, hms: &str, system: &str) -> Vec<Output> {
        let row = format!("[ 2026.12.01 {hms} ] EVE System > Channel changed to Local : {system}");
        let e = self.event(Kind::Chat, who, &format!("Chatlogs/Local_{session}.txt"), &row, false);
        self.rules.feed(&e);
        self.rules.drain_outputs()
    }

    fn tick(&mut self, hms: &str) -> Vec<Output> {
        self.rules.tick(at(hms));
        self.rules.drain_outputs()
    }

    fn colour(&self, who: &str) -> Colour {
        self.rules.tile(who).unwrap().colour
    }
}

fn callouts(out: &[Output]) -> Vec<CalloutKind> {
    out.iter()
        .filter_map(|o| match o {
            Output::Callout { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

fn words(out: &[Output]) -> Vec<Word> {
    out.iter()
        .filter_map(|o| match o {
            Output::Word { word, .. } => Some(*word),
            _ => None,
        })
        .collect()
}

const HIT: &str = "<color=0xffcc0000><b>87</b> from Guristas Annihilator - Smashes";
const HIT_PILOT: &str = "<color=0xffcc0000><b>250</b> from Hostile One[HOSTL](Loki) - Heavy Missile - Hits";
const SCRAM: &str = "Warp scramble attempt from Hostile One [HOSTL] Loki to you!";
const POINT: &str = "Warp disruption attempt from Hostile Two [HOSTL] Sabre to you!";
const BLOCKED: &str = "External factors are preventing your warp and/or jump drive from responding to this command.";
const JAM: &str = "You're jammed by Hostile One - Multispectral ECM II";
const NEUT_IN: &str = "<color=0xffe57f7f>120 GJ energy neutralized Hostile One - Heavy Energy Neutralizer II";
const NEUT_OUT: &str = "<color=0xff7fffff>45 GJ energy neutralized Hostile One - Medium Energy Neutralizer II";
const BUBBLE: &str = "You are within a warp disruption zone. Get 20000.0 meters from Warp Disrupt Probe to warp.";
const HOLD_FULL: &str = "Your Gas Cloud Scoop II has completed operations. Ship's cargo hold is full.";
const NO_AMMO: &str = "Heavy Missile Launcher II has run out of charges.";
const DECLOAK: &str = "Your cloak deactivates due to proximity to a nearby Mobile Observatory.";

// ---- under attack, red hold, fight end -------------------------------------------------------

#[test]
fn under_attack_once_per_fight_and_red_holds_10_s() {
    let mut r = Run::new();
    assert_eq!(callouts(&r.game(A, "18:00:00", "combat", HIT)), [CalloutKind::UnderAttack]);
    assert_eq!(r.colour(A), Colour::Red);
    assert!(callouts(&r.game(A, "18:00:05", "combat", HIT_PILOT)).is_empty(), "said once per fight");

    r.tick("18:00:14");
    assert_eq!(r.colour(A), Colour::Red, "9 s after the last hit");
    r.tick("18:00:15");
    assert_eq!(r.colour(A), Colour::Green, "10 s after the last hit");
    assert!(r.rules.tile(A).unwrap().in_fight);

    r.tick("18:01:04");
    assert!(r.rules.tile(A).unwrap().in_fight, "59 s quiet: fight goes on");
    assert!(callouts(&r.game(A, "18:01:04", "combat", HIT)).is_empty());
    r.tick("18:02:04");
    assert!(!r.rules.tile(A).unwrap().in_fight, "60 s quiet: fight over");
    assert_eq!(callouts(&r.game(A, "18:02:05", "combat", HIT)), [CalloutKind::UnderAttack], "re-armed");
}

#[test]
fn scram_point_jam_neut_keep_a_fight_going_bubble_and_blocked_do_not() {
    let mut r = Run::new();
    r.game(A, "18:00:00", "combat", HIT);
    r.game(A, "18:00:50", "combat", SCRAM);
    r.game(A, "18:01:40", "combat", POINT);
    r.game(A, "18:02:30", "combat", JAM);
    r.game(A, "18:03:20", "combat", NEUT_IN);
    assert!(callouts(&r.game(A, "18:04:10", "combat", HIT)).is_empty(), "still the same fight");

    r.game(A, "18:05:00", "notify", BUBBLE);
    r.game(A, "18:05:09", "notify", BLOCKED);
    assert_eq!(callouts(&r.game(A, "18:05:10", "combat", HIT)), [CalloutKind::UnderAttack], "60 s after the last hit");
}

#[test]
fn a_fight_that_starts_with_a_scram_still_says_under_attack_on_the_first_hit() {
    let mut r = Run::new();
    r.game(A, "18:00:00", "combat", HIT);
    r.tick("18:05:00");
    r.game(A, "18:05:00", "combat", SCRAM);
    assert_eq!(callouts(&r.game(A, "18:05:03", "combat", HIT)), [CalloutKind::UnderAttack]);
}

#[test]
fn neut_by_you_is_not_a_threat() {
    let mut r = Run::new();
    assert!(r.game(A, "18:00:00", "combat", NEUT_OUT).is_empty());
    let tile = r.rules.tile(A).unwrap();
    assert!(!tile.lights.neut && !tile.in_fight);
    assert_eq!(tile.colour, Colour::Green);
}

// ---- effect lights ---------------------------------------------------------------------------

#[test]
fn effect_lights_hold_20_s_and_speak_only_when_turning_on() {
    let mut r = Run::new();
    let out = r.game(A, "18:00:00", "combat", SCRAM);
    assert_eq!(
        out,
        [Output::Callout { character: A.into(), kind: CalloutKind::Scrambled, detail: Some("Loki".into()) }]
    );
    assert!(r.game(A, "18:00:05", "combat", SCRAM).is_empty(), "repeat cycle: no callout");
    assert!(r.game(A, "18:00:06", "notify", BLOCKED).is_empty(), "scram light already on");
    assert!(r.game(A, "18:00:07", "combat", POINT).is_empty(), "scram light already on");

    r.tick("18:00:26");
    let tile = r.rules.tile(A).unwrap();
    assert!(tile.lights.scram);
    assert_eq!(tile.colour, Colour::Orange);
    r.tick("18:00:27");
    let tile = r.rules.tile(A).unwrap();
    assert!(!tile.lights.scram, "20 s after the last line");
    assert_eq!(tile.colour, Colour::Green);

    assert_eq!(callouts(&r.game(A, "18:00:30", "combat", POINT)), [CalloutKind::Pointed]);
}

#[test]
fn each_light_has_its_own_callout() {
    let mut r = Run::new();
    assert_eq!(callouts(&r.game(A, "18:00:00", "notify", BLOCKED)), [CalloutKind::Tackled]);
    assert_eq!(callouts(&r.game(A, "18:00:01", "combat", JAM)), [CalloutKind::Jammed]);
    assert_eq!(callouts(&r.game(A, "18:00:02", "combat", NEUT_IN)), [CalloutKind::Neuted]);
    let out = r.game(A, "18:00:03", "notify", BUBBLE);
    assert_eq!(
        out,
        [Output::Callout { character: A.into(), kind: CalloutKind::Bubble, detail: Some("20000.0".into()) }]
    );
    let lights = r.rules.tile(A).unwrap().lights;
    assert!(lights.scram && lights.ecm && lights.neut && lights.bubble);
}

#[test]
fn the_scram_light_names_what_lit_it() {
    use rules::Tackle;
    let mut r = Run::new();
    r.game(A, "18:00:00", "notify", BLOCKED);
    assert_eq!(r.rules.tile(A).unwrap().tackle, Some(Tackle::Tackled));
    r.game(A, "18:00:01", "combat", POINT);
    assert_eq!(r.rules.tile(A).unwrap().tackle, Some(Tackle::Pointed));
    r.game(A, "18:00:02", "notify", BLOCKED);
    assert_eq!(r.rules.tile(A).unwrap().tackle, Some(Tackle::Pointed), "blocked keeps the name");
    r.game(A, "18:00:03", "combat", SCRAM);
    assert_eq!(r.rules.tile(A).unwrap().tackle, Some(Tackle::Scrammed));
    r.tick("18:00:23");
    assert_eq!(r.rules.tile(A).unwrap().tackle, None, "light off");
}

#[test]
fn json_for_the_overlay() {
    let mut r = Run::new();
    r.tick("18:00:00");
    let out = r.game(A, "18:00:00", "combat", SCRAM);
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!([{ "type": "callout", "character": A, "kind": "scrambled", "detail": "Loki" }])
    );
    let out = r.game(A, "18:00:01", "None", "Jumping from Jita to Perimeter");
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!([{ "type": "word", "character": A, "word": "JUMPED", "detail": "Perimeter" }])
    );
    assert_eq!(
        serde_json::to_value(r.rules.tile(A).unwrap()).unwrap(),
        serde_json::json!({
            "character": A, "character_id": null, "colour": "orange",
            "lights": { "scram": true, "ecm": false, "neut": false, "bubble": false },
            "tackle": "SCRAMMED", "in_fight": true, "system": "Perimeter",
            "word": ["JUMPED", "Perimeter"],
            "ship": null, "ship_at": null,
            "combat": { "dps_in": 0.0, "dps_out": 0.0, "reps_in": 0.0, "neut_in": 0.0, "taken": 0.0, "hp": null, "breaks_in": null, "self_rep": null, "regen": null },
            "hp": null,
            "activity": []
        })
    );
}

fn hit(n: u32) -> String {
    format!("<color=0xffcc0000><b>{n}</b> from Guristas Annihilator - Smashes")
}
fn rep(n: u32, kind: &str) -> String {
    format!("<color=0xffccff66><b>{n}</b> remote {kind} by Test Pilot Bravo [TESTC] Scimitar - Large Remote Armor Repairer II")
}
const SHOT: &str = "<color=0xff00ffff><b>350</b> to Guristas Annihilator - Hammerhead II - Hits";

#[test]
fn combat_rates_over_the_last_ten_seconds() {
    let mut r = Run::new();
    r.tick("18:00:00");
    assert_eq!(r.rules.tile(A).map(|t| t.combat), None, "no fight, no numbers");
    r.game(A, "18:00:00", "combat", &hit(100));
    r.game(A, "18:00:01", "combat", &hit(100));
    r.game(A, "18:00:01", "combat", SHOT);
    r.game(A, "18:00:01", "combat", "<color=0xffe57f7f>40 GJ energy neutralized Hostile One - Heavy Energy Neutralizer II");
    r.tick("18:00:01");
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    // Two seconds of fight so far: 200 in, 350 out, 40 GJ.
    assert_eq!((c.dps_in, c.dps_out, c.neut_in, c.taken), (100.0, 175.0, 20.0, 200.0));
    assert_eq!((c.hp, c.breaks_in), (None, None), "no fit: no HP estimate");
    r.tick("18:00:09");
    assert_eq!(r.rules.tile(A).unwrap().combat.unwrap().dps_in, 20.0, "averaged over 10 s");
    r.tick("18:00:11");
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    assert_eq!((c.dps_in, c.taken), (0.0, 200.0), "old hits leave the rate, not the total");
    r.tick("18:01:01");
    assert_eq!(r.rules.tile(A).unwrap().combat, None, "60 s quiet: the fight ended");
}

#[test]
fn damage_drains_shield_then_armor_then_hull_and_reps_refill() {
    let mut r = Run::new();
    r.tick("18:00:00");
    r.game(A, "17:59:00", "None", "Undocking from Jita IV to Jita solar system.");
    r.rules.set_hp(A, Some([500.0, 1000.0, 400.0]));
    r.game(A, "18:00:00", "combat", &hit(700));
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    assert_eq!(c.hp, Some([0.0, 800.0, 400.0]));
    r.game(A, "18:00:00", "combat", &rep(300, "armor repaired"));
    r.game(A, "18:00:00", "combat", &rep(900, "shield boosted"));
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    assert_eq!(c.hp, Some([500.0, 1000.0, 400.0]), "reps go on their layer, never above full");
    // 1 s in: 700 taken, 1200 repaired: not losing, no break time.
    assert_eq!(c.breaks_in, None);
    r.game(A, "18:00:01", "combat", &hit(1700));
    r.tick("18:00:01");
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    assert_eq!(c.hp, Some([0.0, 0.0, 200.0]));
    // (2400 - 1200) / 2 s = 600 HP/s lost; 200 left.
    assert!((c.breaks_in.unwrap() - 200.0 / 600.0).abs() < 1e-9);
    r.game(A, "18:00:02", "combat", &hit(5000));
    assert_eq!(r.rules.tile(A).unwrap().combat.unwrap().hp, Some([0.0, 0.0, 0.0]), "never below zero");
    // The fight ends; the next one starts full.
    r.tick("18:01:10");
    r.game(A, "18:01:10", "combat", &hit(100));
    assert_eq!(r.rules.tile(A).unwrap().combat.unwrap().hp, Some([400.0, 1000.0, 400.0]));
}

#[test]
fn reps_and_shots_outside_a_fight_are_not_counted() {
    let mut r = Run::new();
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", SHOT);
    r.game(A, "18:00:00", "combat", &rep(300, "armor repaired"));
    r.game(A, "18:00:05", "combat", &hit(100));
    r.tick("18:00:05");
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    assert_eq!((c.dps_out, c.reps_in, c.taken), (0.0, 0.0, 100.0));
}

#[test]
fn own_ship_only_from_a_self_destruct_and_forgotten_on_undock() {
    let mut r = Run::new();
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", SCRAM);
    assert_eq!(r.rules.tile(A).unwrap().ship, None, "\"to you!\" names no ship");
    // EVE writes "you" for the listener: a line with the pilot's name is someone else's view.
    r.game(A, "18:00:01", "combat", "Warp scramble attempt from Hostile One [HOSTL][XALLY] Loki to Test Pilot Alpha [TCORP][TALLY] Rifter");
    assert_eq!(r.rules.tile(A).unwrap().ship, None);
    r.game(A, "18:00:04", "notify", "Your Capsule will self-destruct in 2 minutes");
    let t = r.rules.tile(A).unwrap();
    assert_eq!((t.ship.as_deref(), t.ship_at), (Some("Capsule"), Some(ms("18:00:04"))));
    r.game(A, "18:06:00", "None", "Undocking from Jita IV - Moon 4 - Caldari Navy Assembly Plant to Jita solar system.");
    assert_eq!(r.rules.tile(A).unwrap().ship, None, "reshipped docked: the capsule is forgotten");
    r.game(A, "18:07:00", "notify", "Your Heron will self-destruct in 2 minutes");
    assert_eq!(r.rules.tile(A).unwrap().ship.as_deref(), Some("Heron"));
}

#[test]
fn someone_else_tackled_lights_nothing_and_starts_no_fight() {
    let mut r = Run::new();
    r.tick("18:00:00");
    let mut out = r.game(A, "18:00:01", "combat", "Warp scramble attempt from Guristas Annihilator to Test Pilot Bravo [TCORP] Hurricane");
    out.extend(r.game(A, "18:00:02", "combat", "Warp disruption attempt from Hostile One [HOSTL][XALLY] Loki to Test Pilot Bravo [TCORP][TALLY] Hurricane"));
    out.extend(r.tick("18:00:03"));
    let t = r.rules.tile(A).unwrap();
    assert!(!t.lights.scram && !t.in_fight && t.ship.is_none(), "{t:?}");
    assert!(callouts(&out).is_empty(), "{out:?}");
    // Still a scram on you when it is.
    r.game(A, "18:00:04", "combat", "Warp scramble attempt from Hostile One [HOSTL][XALLY] Loki to you!");
    assert!(r.rules.tile(A).unwrap().lights.scram);
}

/// Unix ms of `hms` on the test day.
fn ms(hms: &str) -> i64 {
    at(hms).duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as i64
}

#[test]
fn red_beats_orange_then_falls_back_to_orange() {
    let mut r = Run::new();
    r.game(A, "18:00:00", "combat", SCRAM);
    r.game(A, "18:00:01", "combat", HIT);
    assert_eq!(r.colour(A), Colour::Red);
    r.tick("18:00:12");
    assert_eq!(r.colour(A), Colour::Orange, "no hit for 10 s, scram light still on");
}

// ---- one-off events ---------------------------------------------------------------------------

#[test]
fn hold_full_and_decloak_speak_at_most_every_20_s() {
    let mut r = Run::new();
    let out = r.game(A, "18:00:00", "notify", HOLD_FULL);
    assert_eq!(words(&out), [Word::HoldFull]);
    assert_eq!(callouts(&out), [CalloutKind::HoldFull]);
    assert!(callouts(&r.game(A, "18:00:10", "notify", HOLD_FULL)).is_empty());
    assert_eq!(callouts(&r.game(A, "18:00:20", "notify", HOLD_FULL)), [CalloutKind::HoldFull]);

    let out = r.game(A, "18:00:30", "notify", DECLOAK);
    assert_eq!(
        out,
        [
            Output::Word { character: A.into(), word: Word::CloakDropped, detail: Some("Mobile Observatory".into()) },
            Output::Callout { character: A.into(), kind: CalloutKind::Decloaked, detail: Some("Mobile Observatory".into()) },
        ]
    );
    assert_eq!(r.colour(A), Colour::Orange);
}

#[test]
fn out_of_ammo_is_orange_while_its_word_shows() {
    let mut r = Run::new();
    r.tick("18:00:00");
    assert_eq!(words(&r.game(A, "18:00:00", "notify", NO_AMMO)), [Word::OutOfAmmo]);
    assert_eq!(r.colour(A), Colour::Orange);
    assert_eq!(r.rules.tile(A).unwrap().word.map(|w| w.0), Some(Word::OutOfAmmo));
    r.tick("18:00:03");
    assert_eq!(r.colour(A), Colour::Orange);
    r.tick("18:00:04");
    assert_eq!(r.colour(A), Colour::Green, "4 s later");
    assert_eq!(r.rules.tile(A).unwrap().word, None);
}

#[test]
fn movement_words() {
    let mut r = Run::new();
    let cases = [
        ("None", "Undocking from Jita IV - Moon 4 - Caldari Navy Assembly Plant to Jita solar system.", Word::Undocked),
        ("notify", "Following Test Pilot Bravo in warp", Word::InWarp),
        ("notify", "Regrouping to Test Pilot Bravo", Word::Regrouping),
        ("notify", "Ship stopping", Word::Stopped),
        ("notify", "Setting course to docking perimeter", Word::Docking),
        ("notify", "The station denies you permission to dock", Word::DockDenied),
        ("notify", "You have just been promoted to boss in your fleet", Word::FleetBoss),
        ("None", "Jumping from Jita to Perimeter", Word::Jumped),
    ];
    for (i, (tag, msg, word)) in cases.iter().enumerate() {
        let out = r.game(A, &format!("18:00:{:02}", i * 5), tag, msg);
        assert_eq!(words(&out), [*word], "{msg}");
    }
    assert_eq!(r.rules.tile(A).unwrap().system.as_deref(), Some("Perimeter"));
}

// ---- JUMPED / NEW SYSTEM ----------------------------------------------------------------------

#[test]
fn first_local_line_of_a_session_sets_the_system_quietly() {
    let mut r = Run::new();
    assert!(r.local(A, "s1", "18:00:00", "Jita").is_empty());
    assert!(r.tick("18:00:05").is_empty());
    assert_eq!(r.rules.tile(A).unwrap().system.as_deref(), Some("Jita"));
}

#[test]
fn local_change_without_a_gate_line_is_new_system_after_2_s() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.tick("18:00:30");
    assert!(r.local(A, "s1", "18:00:30", "J100001").is_empty(), "waits for a late gate line");
    assert_eq!(r.rules.tile(A).unwrap().system.as_deref(), Some("J100001"));
    assert!(r.tick("18:00:31").is_empty());
    let out = r.tick("18:00:32");
    assert_eq!(out, [Output::Word { character: A.into(), word: Word::NewSystem, detail: Some("J100001".into()) }]);
}

#[test]
fn local_change_with_a_gate_line_is_jumped_only() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.tick("18:00:30");
    // Same poll: the chat log is read before the game log.
    r.local(A, "s1", "18:00:30", "Perimeter");
    assert_eq!(words(&r.game(A, "18:00:29", "None", "Jumping from Jita to Perimeter")), [Word::Jumped]);
    assert!(r.tick("18:00:35").is_empty(), "no NEW SYSTEM");

    // Gate line first, then Local: the system is already right, nothing more.
    r.game(A, "18:01:00", "None", "Jumping from Perimeter to Urlen");
    assert!(r.local(A, "s1", "18:01:02", "Urlen").is_empty());
    assert!(r.tick("18:01:10").is_empty());
}

#[test]
fn a_gate_line_older_than_10_s_does_not_count() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.game(A, "18:00:10", "None", "Jumping from Jita to Perimeter");
    r.tick("18:00:30");
    r.local(A, "s1", "18:00:30", "J100001");
    assert_eq!(words(&r.tick("18:00:33")), [Word::NewSystem]);
}

#[test]
fn a_new_local_session_does_not_say_new_system() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.tick("19:00:00");
    assert!(r.local(A, "s2", "19:00:00", "Amarr").is_empty());
    assert!(r.tick("19:00:05").is_empty(), "first line of a new session (relog)");
}

// ---- paths (travel window) ------------------------------------------------------------------

/// The path as (system, via) pairs.
fn path(r: &Run, who: &str) -> Vec<(String, Via)> {
    r.rules.path(who).into_iter().map(|v: Visit| (v.system, v.via)).collect()
}

fn p(steps: &[(&str, Via)]) -> Vec<(String, Via)> {
    steps.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

#[test]
fn before_the_first_move_the_path_is_the_current_system() {
    let mut r = Run::new();
    assert!(r.rules.path(A).is_empty(), "unknown character");
    r.game(A, "18:00:00", "combat", HIT);
    assert!(r.rules.path(A).is_empty(), "system not known yet");
    r.local(A, "s1", "18:00:01", "Jita");
    assert_eq!(path(&r, A), p(&[("Jita", Via::Start)]));
}

#[test]
fn gate_jumps_and_other_links_build_the_path() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.tick("18:00:30");
    // Local first, gate line in the same poll.
    r.local(A, "s1", "18:00:30", "Perimeter");
    r.game(A, "18:00:29", "None", "Jumping from Jita to Perimeter");
    r.tick("18:00:35");
    // Gate line first, then Local.
    r.game(A, "18:01:00", "None", "Jumping from Perimeter to Urlen");
    r.local(A, "s1", "18:01:02", "Urlen");
    r.tick("18:01:10");
    // No gate line: a wormhole (or filament) link, decided after 2 s.
    r.local(A, "s1", "18:02:00", "J100001");
    assert_eq!(path(&r, A).len(), 3, "not decided yet");
    r.tick("18:02:03");
    assert_eq!(
        path(&r, A),
        p(&[("Jita", Via::Start), ("Perimeter", Via::Gate), ("Urlen", Via::Gate), ("J100001", Via::Other)])
    );
    let visits = r.rules.path(A);
    assert_eq!(visits[3].at, visits[2].at + 60_000, "times come from the log lines (gate line, then Local)");
}

#[test]
fn clone_jumps_and_new_sessions_elsewhere_have_no_link() {
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.game(A, "18:05:00", "notify", "Starting clone jumping");
    r.local(A, "s1", "18:05:20", "Amarr");
    r.tick("18:05:25");
    r.tick("19:00:00");
    r.local(A, "s2", "19:00:00", "Dodixie");
    r.local(A, "s3", "19:30:00", "Dodixie");
    r.tick("19:30:05");
    assert_eq!(path(&r, A), p(&[("Jita", Via::Start), ("Amarr", Via::Clone), ("Dodixie", Via::Login)]));
}

#[test]
fn moves_in_the_backlog_are_not_on_the_path() {
    let mut r = Run::new();
    r.game_backlog(A, "18:00:00", "None", "Jumping from Jita to Perimeter");
    r.game_backlog(A, "18:01:00", "None", "Jumping from Perimeter to Urlen");
    assert_eq!(path(&r, A), p(&[("Urlen", Via::Start)]), "START is where the character is now");
    r.game(A, "18:10:00", "None", "Jumping from Urlen to Sirppala");
    assert_eq!(path(&r, A), p(&[("Urlen", Via::Start), ("Sirppala", Via::Gate)]));
}

#[test]
fn paths_keep_the_newest_visits() {
    let mut r = Run { spec: spec(), rules: Rules::new(RulesOptions { path_limit: 3, ..RulesOptions::default() }) };
    let systems = ["Jita", "Perimeter", "Urlen", "Sirppala", "Inaro"];
    for (i, w) in systems.windows(2).enumerate() {
        r.game(A, &format!("18:0{i}:00"), "None", &format!("Jumping from {} to {}", w[0], w[1]));
    }
    let names: Vec<String> = r.rules.path(A).into_iter().map(|v| v.system).collect();
    assert_eq!(names, ["Urlen", "Sirppala", "Inaro"]);
}

#[test]
fn a_path_from_before_a_restart_comes_back() {
    let v = |system: &str, at: i64, via: Via| Visit { system: system.into(), at, via };
    let before = [v("Jita", 1, Via::Start), v("Perimeter", 2, Via::Gate)];
    let mut r = Run::new();
    assert!(!r.rules.restore_path(A, &before), "character not known yet: ask again");
    // Still where the path ends: the path as it was.
    r.game_backlog(A, "18:00:00", "None", "Jumping from Jita to Perimeter");
    assert!(r.rules.restore_path(A, &before));
    assert_eq!(path(&r, A), p(&[("Jita", Via::Start), ("Perimeter", Via::Gate)]));
    r.game(A, "18:10:00", "None", "Jumping from Perimeter to Urlen");
    assert_eq!(path(&r, A), p(&[("Jita", Via::Start), ("Perimeter", Via::Gate), ("Urlen", Via::Gate)]));

    // Moved while Vigil was closed: where it is now follows, with no link.
    let mut r = Run::new();
    r.game_backlog(B, "18:00:00", "None", "Jumping from Ashab to Amarr");
    assert!(r.rules.restore_path(B, &before));
    assert_eq!(path(&r, B), p(&[("Jita", Via::Start), ("Perimeter", Via::Gate), ("Amarr", Via::Login)]));

    // A live move came first: the run's own path stays.
    let mut r = Run::new();
    r.local(A, "s1", "18:00:00", "Jita");
    r.game(A, "18:01:00", "None", "Jumping from Jita to Perimeter");
    assert!(r.rules.restore_path(A, &[v("Amarr", 1, Via::Start)]));
    assert_eq!(path(&r, A), p(&[("Jita", Via::Start), ("Perimeter", Via::Gate)]));
}

// ---- backlog ---------------------------------------------------------------------------------

#[test]
fn backlog_lines_change_state_but_say_nothing() {
    let mut r = Run::new();
    r.game_backlog(A, "18:00:00", "combat", HIT);
    r.game_backlog(A, "18:00:01", "combat", SCRAM);
    r.game_backlog(A, "18:00:02", "notify", HOLD_FULL);
    r.game_backlog(A, "18:00:03", "None", "Jumping from Jita to Perimeter");
    assert!(r.rules.drain_outputs().is_empty());
    let tile = r.rules.tile(A).unwrap();
    assert_eq!(tile.colour, Colour::Red);
    assert!(tile.lights.scram && tile.in_fight);
    assert_eq!(tile.system.as_deref(), Some("Perimeter"));
    assert_eq!(tile.word, None);

    // The fight was already announced (before the restart): no new "Under attack" in it.
    assert!(callouts(&r.game(A, "18:00:10", "combat", HIT)).is_empty());
}

#[test]
fn characters_are_kept_apart() {
    let mut r = Run::new();
    assert_eq!(callouts(&r.game(A, "18:00:00", "combat", HIT)), [CalloutKind::UnderAttack]);
    let out = r.game(B, "18:00:01", "combat", HIT);
    assert_eq!(out, [Output::Callout { character: B.into(), kind: CalloutKind::UnderAttack, detail: None }]);
    r.tick("18:00:10");
    assert_eq!(r.colour(A), Colour::Green);
    assert_eq!(r.colour(B), Colour::Red);
}

// ---- fixtures end to end ---------------------------------------------------------------------

#[test]
fn fixture_logs_as_backlog_give_state_and_no_outputs() {
    let dir = std::env::temp_dir().join(format!("vigil-rules-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["Gamelogs", "Chatlogs"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
        for entry in std::fs::read_dir(repo().join("data/fixtures").join(sub)).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), dir.join(sub).join(entry.file_name())).unwrap();
        }
    }
    let mut tailer = Tailer::new(spec(), &dir, TailOptions::default());
    let mut rules = Rules::new(RulesOptions::default());
    let now = at("19:00:00");
    let events = tailer.poll(now);
    assert_eq!(events.len(), 84);
    for e in &events {
        rules.feed(e);
    }
    rules.tick(now);
    drop(tailer);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(rules.drain_outputs().is_empty());
    let tiles = rules.tiles();
    let names: Vec<&str> = tiles.iter().map(|t| t.character.as_str()).collect();
    assert_eq!(names, [A, B]);
    // Newest line by time wins across files: the gate jump (18:00:12) is after the last
    // Local change (18:00:06), even though the game log is read after the chat log.
    assert_eq!(tiles[0].system.as_deref(), Some("Perimeter"));
    assert_eq!(tiles[0].character_id.as_deref(), Some("90000001"));
    assert_eq!(tiles[1].system.as_deref(), Some("Jita"), "last gate jump");
    for t in &tiles {
        assert_eq!(t.colour, Colour::Green, "{}: an hour later everything has expired", t.character);
        assert!(!t.in_fight && !t.lights.any() && t.word.is_none());
    }
}

// ---- activity -------------------------------------------------------------------------------

impl Run {
    fn acts(&self, who: &str) -> Vec<(Act, Option<f64>)> {
        self.rules.tile(who).unwrap().activity.iter().map(|a| (a.kind, a.value)).collect()
    }
}

#[test]
fn mining_shows_until_90_s_after_the_last_yield() {
    let mut r = Run::new();
    r.game(A, "12:00:00", "mining", "You mined 1,200 units of Veldspar");
    assert_eq!(r.acts(A), [(Act::Mining, None)]);
    r.game(A, "12:01:00", "mining", "You mined 1,180 units of Veldspar");
    r.tick("12:02:29");
    assert_eq!(r.acts(A), [(Act::Mining, None)]);
    r.tick("12:02:30");
    assert!(r.acts(A).is_empty());
}

#[test]
fn gas_is_huffing() {
    let mut r = Run::new();
    r.game(A, "12:00:00", "mining", "You mined 20 units of Fullerite-C50");
    assert_eq!(r.acts(A), [(Act::Huffing, None)]);
    r.game(B, "12:00:00", "mining", "Additional 4 units depleted from Harvestable Cloud as residue");
    assert_eq!(r.acts(B), [(Act::Huffing, None)]);
}

#[test]
fn a_gate_jump_ends_mining_but_not_the_autopilot() {
    let mut r = Run::new();
    r.game(A, "12:00:00", "notify", "Autopilot jumping to Perimeter");
    r.game(A, "12:00:01", "mining", "You mined 1,200 units of Veldspar");
    r.game(A, "12:00:05", "None", "Jumping from Jita to Perimeter");
    assert_eq!(r.acts(A), [(Act::Autopilot, None)]);
    r.game(A, "12:00:30", "notify", "Autopilot disabled");
    assert!(r.acts(A).is_empty());
}

#[test]
fn shooting_gives_dps_out_and_activities_come_in_order() {
    let mut r = Run::new();
    r.game(A, "12:00:00", "combat", "300 to Guristas Pithi - Light Missile - Hits");
    r.game(A, "12:00:01", "combat", "300 to Guristas Pithi - Light Missile - Hits");
    r.game(A, "12:00:01", "notify", "Loading the Scourge Light Missile into the Light Missile Launcher II; this will take approximately 10 seconds.");
    // Two seconds of fighting so far: 600 damage over 2 s.
    assert_eq!(r.acts(A), [(Act::Shooting, Some(300.0)), (Act::Reloading, Some(10.0))]);
    r.tick("12:00:07");
    assert_eq!(r.acts(A)[1], (Act::Reloading, Some(4.0)));
    r.tick("12:00:16");
    assert!(r.acts(A).is_empty(), "15 s after the last shot, reload done");
}

#[test]
fn reps_given_and_received() {
    let mut r = Run::new();
    r.game(A, "12:00:00", "combat", "500 remote armor repaired to Test Pilot Bravo [TST] Guardian - Large Remote Armor Repairer II");
    r.game(B, "12:00:00", "combat", "500 remote armor repaired by Test Pilot Alpha [TST] Guardian - Large Remote Armor Repairer II");
    assert_eq!(r.acts(A), [(Act::Repping, Some(500.0))]);
    assert_eq!(r.acts(B), [(Act::Repped, None)]);
}

// ---- dedupe ----------------------------------------------------------------------------------

#[test]
fn same_intel_from_two_characters_within_5_s_counts_once() {
    let r = Run::new();
    let intel = |who: &str, hms: &str, text: &str| {
        let row = format!("[ 2026.12.01 {hms} ] Scout Person > {text}");
        let mut e = r.event(Kind::Chat, who, &format!("Chatlogs/Int_{who}.txt"), &row, false);
        e.channel = Some("Int".into());
        e
    };
    let mut d = Deduper::default();
    assert!(d.is_new(&intel(A, "18:00:00", "Hostile One  Jita")));
    assert!(!d.is_new(&intel(B, "18:00:03", "Hostile One Jita")), "copy through the other client");
    assert!(d.is_new(&intel(B, "18:00:06", "Hostile One Jita")), "more than 5 s later");
    assert!(d.is_new(&intel(A, "18:00:06", "something else")));
    assert!(d.is_new(&intel(A, "18:00:07", "something else")), "the same client repeating is a new report");
}

// ---- self repair (crates/rules/src/selfrep.rs, owner 2026-12-21) ----------------------------------

use rules::{CapBooster, Charges, LocalRep, LocalTank};

/// A rep with no charges: `hp` per `cycle` s on `layer` (0 shield, 1 armor), `cap` GJ a cycle.
fn local(module: &str, layer: usize, hp: f64, cycle: f64, cap: f64) -> LocalRep {
    LocalRep { module: module.into(), layer, amount: hp, amount_dry: hp, cap, cap_dry: cap, cycle, charges: None }
}

/// A tank with plenty of capacitor and no shield regen, unless a test says otherwise.
fn tank(reps: Vec<LocalRep>) -> LocalTank {
    LocalTank { reps, capacitor: 10_000.0, cap_recharge: 100.0, shield_recharge: 0.0, ..LocalTank::default() }
}

fn fitted(r: &mut Run, max: [f64; 3], t: &LocalTank) {
    r.game(A, "17:59:00", "None", "Undocking from Jita IV to Jita solar system.");
    r.rules.set_fit(A, Some(max), Some(t));
}

fn hp(r: &Run) -> [f64; 3] {
    r.rules.tile(A).unwrap().hp.expect("HP shown")
}

/// A hit at every second from `from` to `to` (inclusive, both in seconds after 18:00:00).
fn hits(r: &mut Run, from: u32, to: u32, n: u32) {
    for s in from..=to {
        let hms = format!("18:{:02}:{:02}", s / 60, s % 60);
        r.tick(&hms);
        r.game(A, &hms, "combat", &hit(n));
    }
}

#[test]
fn steady_damage_below_the_rep_rate_holds_and_the_same_ship_without_reps_breaks() {
    // 50 HP every 2 s on shield (25 HP/s), 20 HP/s coming in.
    let booster = tank(vec![local("Small Shield Booster II", 0, 50.0, 2.0, 10.0)]);
    let mut r = Run::new();
    fitted(&mut r, [500.0, 500.0, 500.0], &booster);
    hits(&mut r, 0, 59, 20);
    let left = hp(&r);
    assert!(left[0] >= 450.0 && left[1] == 500.0, "holds: {left:?}");
    let c = r.rules.tile(A).unwrap().combat.unwrap();
    let own = c.self_rep.unwrap();
    assert_eq!(own.reps, [25.0, 0.0]);
    assert_eq!(c.breaks_in, None, "not losing HP");

    let mut r = Run::new();
    fitted(&mut r, [500.0, 500.0, 500.0], &tank(vec![]));
    hits(&mut r, 0, 59, 20);
    assert_eq!(hp(&r), [0.0, 0.0, 300.0], "no local reps: exactly today's worst case");
    assert_eq!(r.rules.tile(A).unwrap().combat.unwrap().self_rep, None);
}

#[test]
fn damage_above_the_rep_rate_breaks_the_layer_when_expected() {
    // 75 HP/s in, 50 HP every 2 s back at the start of each cycle: -50 HP/s on average, with
    // the shield capped at full on the first boost. Worked out by hand: shield 500 -> 0 at 10 s.
    let booster = tank(vec![local("Small Shield Booster II", 0, 50.0, 2.0, 10.0)]);
    let mut r = Run::new();
    fitted(&mut r, [500.0, 500.0, 500.0], &booster);
    hits(&mut r, 0, 9, 75);
    assert_eq!(hp(&r)[1], 500.0, "armor untouched at 9 s: {:?}", hp(&r));
    hits(&mut r, 10, 11, 75);
    let left = hp(&r);
    assert!(left[0] < 75.0 && left[1] < 500.0, "shield broke by 11 s: {left:?}");
    assert!(r.rules.tile(A).unwrap().combat.unwrap().breaks_in.is_some());
}

#[test]
fn an_armor_rep_lands_at_the_end_of_its_cycle() {
    let rep = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 10.0)]);
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 500.0], &rep);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(300));
    assert_eq!(hp(&r)[1], 700.0, "nothing yet at the first hit");
    r.tick("18:00:03");
    assert_eq!(hp(&r)[1], 700.0, "still nothing at 3 s");
    r.tick("18:00:04");
    assert_eq!(hp(&r)[1], 800.0, "the first cycle lands at 4 s");
    r.tick("18:00:08");
    assert_eq!(hp(&r)[1], 900.0);
}

#[test]
fn neuts_cap_the_ship_out_and_the_reps_stop() {
    // 100 GJ, 40 a cycle, recharge so slow it hardly counts.
    let mut t = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 40.0)]);
    t.capacitor = 100.0;
    t.cap_recharge = 100_000.0;
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 500.0], &t);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(500));
    r.game(A, "18:00:01", "combat", "<color=0xffe57f7f>60 GJ energy neutralized Hostile One - Heavy Energy Neutralizer II");
    r.tick("18:00:04");
    // The first cycle (paid at 0 s) lands; the second can't be paid.
    assert_eq!(hp(&r)[1], 600.0);
    let own = r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap();
    assert_eq!(own.reps, [0.0, 0.0], "waiting for capacitor");
    assert!(own.cap < 0.01, "capped out: {}", own.cap);
    r.tick("18:00:20");
    r.game(A, "18:00:20", "combat", &hit(100));
    assert_eq!(hp(&r)[1], 500.0, "no more reps: the layer falls");
}

#[test]
fn the_logs_correct_the_capacitor() {
    let t = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 40.0)]);
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 500.0], &t);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(500));
    r.game(A, "18:00:01", "notify", "Medium Armor Repairer II requires 40 units of charge. The capacitor has only 12 units.");
    let own = r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap();
    assert!((own.cap - 0.0012).abs() < 0.0001, "12 GJ of 10,000: {}", own.cap);
}

/// An ASB: 100 HP every 3 s from charges (no capacitor), 3 charges a load, 3 more in cargo,
/// 60 s reload; empty, it would need more capacitor than the ship has.
fn asb() -> LocalTank {
    let mut t = tank(vec![LocalRep {
        cap: 0.0,
        cap_dry: 1e9,
        charges: Some(Charges {
            charge_type: 1,
            charge: "Navy Cap Booster 50".into(),
            per_load: 3,
            per_cycle: 1,
            reload: 60.0,
            assumed: false,
        }),
        ..local("Medium Ancillary Shield Booster", 0, 100.0, 3.0, 0.0)
    }]);
    t.cargo.insert(1, 3);
    t
}

#[test]
fn an_asb_runs_out_reloads_for_60_seconds_and_carries_on() {
    let mut r = Run::new();
    fitted(&mut r, [1000.0, 1000.0, 1000.0], &asb());
    hits(&mut r, 0, 8, 100);
    // Cycles at 0, 3 and 6 s: 900 taken, 300 back.
    assert_eq!(hp(&r)[0], 400.0);
    hits(&mut r, 9, 10, 10);
    let own = r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap();
    assert_eq!(own.reps, [0.0, 0.0], "reloading");
    let c = &own.charges[0];
    assert_eq!((c.loaded, c.cargo), (0, 3));
    assert!(c.reloading.is_some_and(|s| s > 55.0), "{c:?}");
    hits(&mut r, 11, 68, 1);
    assert_eq!(hp(&r)[0], 400.0 - 20.0 - 58.0, "nothing back during the reload");
    hits(&mut r, 69, 69, 1);
    assert_eq!(hp(&r)[0], 400.0 - 20.0 - 59.0 + 100.0, "the reload ends at 69 s: a cycle");
    let c = &r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap().charges[0];
    assert_eq!((c.loaded, c.cargo), (2, 0));
}

#[test]
fn a_reload_line_in_the_log_starts_the_reload() {
    let mut r = Run::new();
    fitted(&mut r, [1000.0, 1000.0, 1000.0], &asb());
    hits(&mut r, 0, 1, 100);
    r.game(A, "18:00:01", "notify", "Loading the Navy Cap Booster 50 into the Medium Ancillary Shield Booster; this will take approximately 60 seconds.");
    let own = r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap();
    assert!(own.charges[0].reloading.is_some(), "the log says it reloads");
    assert_eq!(own.reps, [0.0, 0.0]);
}

#[test]
fn a_cap_booster_keeps_a_rep_going() {
    // 40 GJ a 4 s cycle on a 100 GJ capacitor that barely recharges: without the booster the
    // rep stops at the third cycle (8 s); 3 charges of 100 GJ, injected below half, keep it
    // going well past 30 s.
    let mut t = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 40.0)]);
    t.capacitor = 100.0;
    t.cap_recharge = 100_000.0;
    t.cap_boosters = vec![CapBooster {
        module: "Medium Capacitor Booster II".into(),
        gj: 100.0,
        cycle: 12.0,
        charges: Charges { charge_type: 2, charge: "Navy Cap Booster 100".into(), per_load: 3, per_cycle: 1, reload: 10.0, assumed: false },
    }];
    let mut r = Run::new();
    fitted(&mut r, [0.0, 5000.0, 500.0], &t);
    hits(&mut r, 0, 30, 10);
    // 10 HP/s in, 25 HP/s back while it runs (it waits a few seconds for the booster's next
    // 12 s cycle now and then): armor stays near full.
    assert!(hp(&r)[1] >= 4900.0, "{:?}", hp(&r));
    let own = r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap();
    assert_eq!(own.charges[0].module, "Medium Capacitor Booster II");

    t.cap_boosters.clear();
    let mut r = Run::new();
    fitted(&mut r, [0.0, 5000.0, 500.0], &t);
    hits(&mut r, 0, 30, 10);
    // Two cycles (paid at 0 and 4 s, landing at 4 and 8 s) top armor up to full; the 23 hits
    // from 8 s on come off with nothing back.
    assert_eq!(hp(&r)[1], 5000.0 - 230.0);
    assert_eq!(r.rules.tile(A).unwrap().combat.unwrap().self_rep.unwrap().reps, [0.0, 0.0]);
}

#[test]
fn remote_and_local_reps_add_up() {
    let rep = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 10.0)]);
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 500.0], &rep);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(600));
    r.game(A, "18:00:02", "combat", &rep_line(200));
    r.tick("18:00:04");
    assert_eq!(hp(&r)[1], 400.0 + 200.0 + 100.0);
}

fn rep_line(n: u32) -> String {
    rep(n, "armor repaired")
}

#[test]
fn after_the_fight_the_reps_refill_then_the_tile_rests_full() {
    // 10 HP every 4 s: 15 cycles land by the fight's end at 60 s, the rest after it.
    let rep = tank(vec![local("Medium Armor Repairer II", 1, 10.0, 4.0, 10.0)]);
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 1000.0], &rep);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(1200));
    assert_eq!(hp(&r), [0.0, 0.0, 800.0]);
    r.tick("18:01:01");
    let t = r.rules.tile(A).unwrap();
    assert!(!t.in_fight && t.combat.is_none(), "the fight ended at 60 s");
    assert_eq!(t.hp, Some([0.0, 150.0, 800.0]), "armor refills, hull waits");
    r.tick("18:05:00");
    assert_eq!(r.rules.tile(A).unwrap().hp, Some([0.0, 750.0, 800.0]));
    // Armor full at 400 s: nothing else refills, so every layer is full again.
    r.tick("18:06:40");
    assert_eq!(r.rules.tile(A).unwrap().hp, None);
}

#[test]
fn a_new_fight_during_the_refill_starts_from_what_is_left() {
    let mut t = tank(vec![local("Medium Armor Repairer II", 1, 100.0, 4.0, 10.0)]);
    t.reps[0].amount = 10.0;
    t.reps[0].amount_dry = 10.0;
    let mut r = Run::new();
    fitted(&mut r, [0.0, 1000.0, 500.0], &t);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(900));
    r.tick("18:01:05");
    let refill = r.rules.tile(A).unwrap().hp.expect("still refilling");
    assert!(refill[1] < 1000.0 && refill[1] > 100.0, "{refill:?}");
    r.game(A, "18:01:05", "combat", &hit(50));
    let now = hp(&r);
    assert!((now[1] - (refill[1] - 50.0)).abs() < 1e-9, "not back to full: {now:?} after {refill:?}");
}

#[test]
fn an_aar_uses_its_paste_reloads_then_runs_without_it() {
    // 300 HP a 4 s cycle with paste (100 without), 4 paste a cycle, 8 loaded, 4 in cargo.
    let mut t = tank(vec![LocalRep {
        amount: 300.0,
        amount_dry: 100.0,
        charges: Some(Charges {
            charge_type: 3,
            charge: "Nanite Repair Paste".into(),
            per_load: 8,
            per_cycle: 4,
            reload: 60.0,
            assumed: false,
        }),
        ..local("Medium Ancillary Armor Repairer", 1, 300.0, 4.0, 10.0)
    }]);
    t.cargo.insert(3, 4);
    let mut r = Run::new();
    fitted(&mut r, [0.0, 5000.0, 500.0], &t);
    r.tick("18:00:00");
    r.game(A, "18:00:00", "combat", &hit(3000));
    r.tick("18:00:08");
    assert_eq!(hp(&r)[1], 2600.0, "two pasted cycles land at 4 and 8 s");
    r.tick("18:00:40");
    assert_eq!(hp(&r)[1], 2600.0, "reloading from 8 to 68 s");
    r.tick("18:01:12");
    assert_eq!(hp(&r)[1], 2900.0, "the cargo's paste: one more pasted cycle (68 to 72 s)");
    r.tick("18:01:20");
    assert_eq!(hp(&r)[1], 3100.0, "no paste left: 100 a cycle");
}

// ---- passive shield regen for every fit (owner, 2026-12-23) ---------------------------------------

/// A passive Gila: pyfa's numbers for tests/selfrep/fits/12-gila-passive-shield.txt.
const GILA: [f64; 3] = [17750.0, 2750.0, 3112.5];
fn gila() -> LocalTank {
    LocalTank { capacitor: 1750.0, cap_recharge: 669.76875, shield_recharge: 222.47314453125, ..LocalTank::default() }
}
const GILA_PEAK: f64 = 199.4622770919067;

/// "18:MM:SS" or later, `s` seconds after 18:00:00.
fn hms(s: u32) -> String {
    format!("{:02}:{:02}:{:02}", 18 + s / 3600, s / 60 % 60, s % 60)
}

/// The tile's combat numbers now.
fn combat(r: &Run) -> rules::CombatState {
    r.rules.tile(A).unwrap().combat.expect("in a fight")
}

#[test]
fn a_passive_shield_holds_against_damage_below_its_regen() {
    let mut r = Run::new();
    fitted(&mut r, GILA, &gila());
    let mut low = f64::MAX;
    for s in 0..600 {
        r.tick(&hms(s));
        r.game(A, &hms(s), "combat", &hit(70));
        low = low.min(hp(&r)[0]);
        if s >= 10 {
            assert_eq!(combat(&r).breaks_in, None, "70 DPS against a peak of ~199: it holds ({s} s)");
        }
    }
    let left = hp(&r);
    assert!(low > 0.8 * GILA[0] && left[1] == GILA[1] && left[2] == GILA[2], "shield dips, armor untouched: {low} {left:?}");
    let regen = combat(&r).regen.expect("regen shown");
    assert!((regen.peak - GILA_PEAK).abs() < 1e-6);
    assert!((regen.now - 70.0).abs() < 2.0, "it settles where regen meets the damage: {regen:?}");
    assert_eq!(combat(&r).self_rep, None, "no reps: no capacitor or charges to show");
}

#[test]
fn a_passive_shield_dips_under_volleys_and_comes_back() {
    // Invented, shaped like a Sleeper site: 25 HP every second and a 1,300 volley every 28 s,
    // about 71 DPS over 7 minutes, no reps.
    let mut r = Run::new();
    fitted(&mut r, GILA, &gila());
    let (mut low, mut taken) = (f64::MAX, 0.0);
    for s in 0..420 {
        r.tick(&hms(s));
        let n = if s % 28 == 0 { 1300 } else { 25 };
        r.game(A, &hms(s), "combat", &hit(n));
        taken += f64::from(n);
        low = low.min(hp(&r)[0]);
        // From 10 s, once the rates cover a whole window (the first volley alone reads as
        // 1,300 DPS, as before).
        let c = combat(&r);
        assert!(s < 10 || c.breaks_in.is_none(), "no BREAKS at {s} s: {:?}", c.breaks_in);
    }
    assert!(taken > GILA[0], "more than the whole shield taken: {taken}");
    let left = hp(&r);
    assert!(low < 0.95 * GILA[0] && low > 0.5 * GILA[0], "it dips: {low}");
    assert_eq!((left[1], left[2]), (GILA[1], GILA[2]), "armor and hull untouched");
    // The fight ends 60 s after the last hit; the shield regens to full, then the tile rests.
    r.tick(&hms(481));
    assert!(r.rules.tile(A).unwrap().hp.expect("refilling")[0] > left[0]);
    r.tick(&hms(2000));
    assert_eq!(r.rules.tile(A).unwrap().hp, None, "full again");
}

/// When a shield of `full` HP with a `time` s recharge empties under `dps`, worked out on EVE's
/// curve in 10 ms steps (independent of the model's own stepping).
fn shield_gone_at(full: f64, time: f64, dps: f64) -> f64 {
    let (mut s, mut t) = (full, 0.0);
    while s > 0.0 && t < 3600.0 {
        let x = (s / full).sqrt();
        s += (10.0 * full * x * (1.0 - x) / time - dps) * 0.01;
        t += 0.01;
    }
    t
}

#[test]
fn above_its_peak_regen_a_passive_shield_breaks_when_the_curve_says() {
    let dps = 300.0;
    let expect = shield_gone_at(GILA[0], gila().shield_recharge, dps);
    assert!(expect > GILA[0] / dps + 10.0, "regen buys time: {expect} s");
    let mut r = Run::new();
    fitted(&mut r, GILA, &gila());
    let mut broke = None;
    let mut predicted = None;
    for s in 0..200 {
        r.tick(&hms(s));
        r.game(A, &hms(s), "combat", &hit(dps as u32));
        if s == 20 {
            predicted = combat(&r).breaks_in.map(|b| b + 20.0);
        }
        if broke.is_none() && hp(&r)[0] <= 0.0 {
            broke = Some(f64::from(s));
        }
    }
    let broke = broke.expect("the shield breaks");
    assert!((broke - expect).abs() <= 2.0, "shield gone at {broke} s, the curve says {expect} s");
    // "Breaks in" counts the shield on its curve, then armor and hull with no regen.
    let whole = expect + (GILA[1] + GILA[2]) / dps;
    let predicted = predicted.expect("BREAKS known at 20 s");
    assert!((predicted - whole).abs() <= 3.0, "predicted {predicted} s, expected {whole} s");
}

#[test]
fn an_armor_fit_gets_its_small_shield_regen() {
    // A small shield (500 HP, 500 s recharge: a peak of 2.5 HP/s) and no reps.
    let t = LocalTank { shield_recharge: 500.0, capacitor: 500.0, cap_recharge: 200.0, ..LocalTank::default() };
    let mut r = Run::new();
    fitted(&mut r, [500.0, 2000.0, 1000.0], &t);
    hits(&mut r, 0, 59, 50);
    let left = hp(&r);
    // 3,000 taken: without regen, the hull would be at 500. The small regen buys a little.
    assert!(left[0] < 1.0 && left[1] == 0.0 && left[2] > 500.0 && left[2] < 600.0, "{left:?}");
    assert_eq!(combat(&r).regen.unwrap().peak, 2.5);
}

#[test]
fn a_rifter_with_no_reps_now_regens_its_shield() {
    // pyfa's numbers for tests/selfrep/fits/11-rifter-no-reps.txt: peak regen 3 HP/s.
    let t = LocalTank { shield_recharge: 468.75, capacitor: 312.5, cap_recharge: 93.75, ..LocalTank::default() };
    let mut r = Run::new();
    fitted(&mut r, [562.5, 1509.375, 437.5], &t);
    hits(&mut r, 0, 299, 2);
    // 600 taken over 5 minutes, more than the shield: it settles near 62%, where regen meets
    // the damage.
    assert!(hp(&r)[0] > 330.0 && hp(&r)[1] == 1509.375, "{:?}", hp(&r));
    assert_eq!(combat(&r).breaks_in, None);
}

#[test]
fn neuts_do_not_stop_passive_regen() {
    let mut r = Run::new();
    fitted(&mut r, GILA, &gila());
    for s in 0..120 {
        r.tick(&hms(s));
        r.game(A, &hms(s), "combat", &hit(100));
        r.game(A, &hms(s), "combat", NEUT_IN);
    }
    assert!(hp(&r)[0] > 0.7 * GILA[0], "{:?}", hp(&r));
    assert_eq!(combat(&r).breaks_in, None);
}

#[test]
fn a_fit_saved_before_the_tank_was_kept_stays_the_worst_case() {
    let mut r = Run::new();
    r.game(A, "17:59:00", "None", "Undocking from Jita IV to Jita solar system.");
    r.rules.set_fit(A, Some([500.0, 500.0, 500.0]), None);
    hits(&mut r, 0, 59, 20);
    assert_eq!(hp(&r), [0.0, 0.0, 300.0]);
    assert_eq!(combat(&r).regen, None);
}

#[test]
fn regen_counts_in_breaks_for_a_fit_with_reps() {
    // 25 HP/s of shield boost, 40 HP/s in: the booster alone loses, booster plus regen (peak 25)
    // holds. Before regen counted, BREAKS showed here.
    let mut t = tank(vec![local("Small Shield Booster II", 0, 50.0, 2.0, 10.0)]);
    t.shield_recharge = 200.0;
    let mut r = Run::new();
    fitted(&mut r, [2000.0, 500.0, 500.0], &t);
    hits(&mut r, 0, 299, 40);
    assert!(hp(&r)[0] > 1000.0, "{:?}", hp(&r));
    assert_eq!(combat(&r).breaks_in, None);
}

// ---- a ship loss, a reship and the new fit (owner, 2026-12-28) ----------------------------------

const HURRICANE: [f64; 3] = [5625.0, 11406.5625, 4375.0];

fn hurricane() -> LocalTank {
    LocalTank { capacitor: 2300.0, cap_recharge: 431.25, shield_recharge: 1050.0, ..LocalTank::default() }
}

#[test]
fn after_a_loss_a_capsule_and_a_reship_the_next_fight_starts_full_and_drains() {
    let mut r = Run::new();
    r.tick("18:00:00");
    r.game(A, "18:00:00", "None", "Undocking from Jita IV - Moon 4 - Caldari Navy Assembly Plant to Jita solar system.");
    r.rules.set_fit(A, Some(HURRICANE), Some(&hurricane()));
    // The ship is lost: far more damage than it has.
    for s in 1..=30 {
        r.game(A, &hms(s), "combat", &hit(1000));
        r.tick(&hms(s));
    }
    assert_eq!(r.rules.tile(A).unwrap().hp, Some([0.0, 0.0, 0.0]), "lost");
    r.game(A, &hms(40), "notify", "Your Capsule will self-destruct in 2 minutes");
    assert_eq!(r.rules.tile(A).unwrap().ship.as_deref(), Some("Capsule"));
    // Back in a station, a new Hurricane, out again.
    r.game(A, &hms(400), "None", "Undocking from Jita IV - Moon 4 - Caldari Navy Assembly Plant to Jita solar system.");
    r.tick(&hms(400));
    let t = r.rules.tile(A).unwrap();
    assert_eq!(t.ship, None, "the capsule is forgotten");
    assert_eq!(t.hp, None, "a new ship is full");
    for s in 500..=510 {
        r.game(A, &hms(s), "combat", &hit(300));
        r.tick(&hms(s));
    }
    let hp = combat(&r).hp.unwrap();
    assert!(hp[0] < HURRICANE[0] - 3000.0 && hp[1] == HURRICANE[1] && hp[2] == HURRICANE[2], "{hp:?}");
}
