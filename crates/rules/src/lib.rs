//! Vigil's timing rules: turns log events into per-character tile state, callouts and
//! movement words (the `rules` block of vigil_log_patterns.json, plus the owner's decisions
//! of 2026-12-09 on what the design left open).
//!
//! Use:
//! ```ignore
//! let mut rules = Rules::new(RulesOptions::default());
//! for event in tailer.poll(now) { rules.feed(&event); }
//! rules.tick(now);                      // after every poll: timers and NEW SYSTEM decisions
//! for output in rules.drain_outputs() { /* speak callouts, show words */ }
//! let tiles = rules.tiles();            // colour, lights, fight, system, word
//! let path = rules.path("Pilot");       // systems visited this run, from START
//! ```
//!
//! Time: game facts (last hit, effect lights, fights, gate jumps) use the time written on the
//! log line. How long things are *shown* (movement words, one-off orange) and the wait before
//! deciding NEW SYSTEM use the time the line arrived. Lines marked `backlog` (already in the
//! files when Vigil started) update the state but never give callouts or words.

mod activity;
mod combat;
mod dedupe;
mod selfrep;

pub use activity::{Act, ActivityState};
pub use combat::{CombatState, Regen, SelfRepState};
pub use selfrep::{CapBooster, Charges, ChargesLeft, LocalRep, LocalTank};
pub use dedupe::Deduper;
use activity::Activity;
use combat::{Combat, Flow, Layer};

use log_reader::{Match, TailEvent};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Milliseconds since 1970-01-01 UTC.
type Ms = i64;

fn ms(d: Duration) -> Ms {
    Ms::try_from(d.as_millis()).unwrap_or(Ms::MAX)
}

fn system_ms(t: SystemTime) -> Ms {
    t.duration_since(UNIX_EPOCH).map_or(0, ms)
}

/// Rule timings. The defaults are the decided values.
#[derive(Debug, Clone)]
pub struct RulesOptions {
    /// A fight ends after this long with no incoming damage, scram, point, jam or neut (60 s).
    pub fight_end: Duration,
    /// The tile stays red this long after the last incoming hit (10 s).
    pub red_hold: Duration,
    /// An effect light stays on this long after its last line (20 s).
    pub effect_hold: Duration,
    /// A Local change with a gate jump this long before it is JUMPED, not NEW SYSTEM (10 s).
    pub gate_window: Duration,
    /// Wait after a Local change arrives before deciding NEW SYSTEM, so a late gate line
    /// still counts (2 s).
    pub local_grace: Duration,
    /// How long a movement word (and a one-off orange) shows (4 s).
    pub word_time: Duration,
    /// Hold full and decloak callouts: at most once per this long per character (20 s).
    pub repeat_gap: Duration,
    /// A Local change this long after "Starting clone jumping" is a clone jump (60 s).
    pub clone_window: Duration,
    /// Most visits kept per character path; the oldest go first (500).
    pub path_limit: usize,
}

impl Default for RulesOptions {
    fn default() -> Self {
        let s = Duration::from_secs;
        RulesOptions {
            fight_end: s(60),
            red_hold: s(10),
            effect_hold: s(20),
            gate_window: s(10),
            local_grace: s(2),
            word_time: s(4),
            repeat_gap: s(20),
            clone_window: s(60),
            path_limit: 500,
        }
    }
}

/// Tile colour. White (client in front) is the overlay's business; DIMMED (docked) waits
/// until the docked rule is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Colour {
    Green,
    Orange,
    Red,
}

/// The four effect lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Lights {
    pub scram: bool,
    pub ecm: bool,
    pub neut: bool,
    pub bubble: bool,
}

impl Lights {
    pub fn any(&self) -> bool {
        self.scram || self.ecm || self.neut || self.bubble
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Light {
    Scram = 0,
    Ecm = 1,
    Neut = 2,
    Bubble = 3,
}

/// What lit the scram light most recently (the status line names it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Tackle {
    #[serde(rename = "SCRAMMED")]
    Scrammed,
    #[serde(rename = "POINTED")]
    Pointed,
    /// "Warp drive blocked" with no scram or point line.
    #[serde(rename = "TACKLED")]
    Tackled,
}

/// Spoken callouts (pre-recorded clips).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CalloutKind {
    /// "Under attack": once per fight.
    UnderAttack,
    /// "Scrambled by a <ship>"
    Scrambled,
    /// "Pointed by a <ship>"
    Pointed,
    /// "You are tackled"
    Tackled,
    /// "Bubble, burn N metres"
    Bubble,
    /// "Jammed"
    Jammed,
    /// "Neuted"
    Neuted,
    /// "Hold full"
    HoldFull,
    /// "Decloaked near a <object>"
    Decloaked,
}

/// Movement words: shown big on the tile for a few seconds. Serialized as the shown text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Word {
    #[serde(rename = "JUMPED")]
    Jumped,
    #[serde(rename = "NEW SYSTEM")]
    NewSystem,
    #[serde(rename = "UNDOCKED")]
    Undocked,
    #[serde(rename = "DOCKING")]
    Docking,
    #[serde(rename = "DOCK DENIED")]
    DockDenied,
    #[serde(rename = "IN WARP")]
    InWarp,
    #[serde(rename = "REGROUPING")]
    Regrouping,
    #[serde(rename = "STOPPED")]
    Stopped,
    #[serde(rename = "CLOAK DROPPED")]
    CloakDropped,
    #[serde(rename = "HOLD FULL")]
    HoldFull,
    #[serde(rename = "OUT OF AMMO")]
    OutOfAmmo,
    #[serde(rename = "FLEET BOSS")]
    FleetBoss,
}

impl Word {
    /// The word as shown on the tile.
    pub fn text(self) -> &'static str {
        match self {
            Word::Jumped => "JUMPED",
            Word::NewSystem => "NEW SYSTEM",
            Word::Undocked => "UNDOCKED",
            Word::Docking => "DOCKING",
            Word::DockDenied => "DOCK DENIED",
            Word::InWarp => "IN WARP",
            Word::Regrouping => "REGROUPING",
            Word::Stopped => "STOPPED",
            Word::CloakDropped => "CLOAK DROPPED",
            Word::HoldFull => "HOLD FULL",
            Word::OutOfAmmo => "OUT OF AMMO",
            Word::FleetBoss => "FLEET BOSS",
        }
    }
}

/// Something new to say or show, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Output {
    Callout { character: String, kind: CalloutKind, detail: Option<String> },
    Word { character: String, word: Word, detail: Option<String> },
}

/// What a character's tile shows right now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TileState {
    pub character: String,
    pub character_id: Option<String>,
    pub colour: Colour,
    pub lights: Lights,
    /// While the scram light is on: what lit it last.
    pub tackle: Option<Tackle>,
    pub in_fight: bool,
    pub system: Option<String>,
    /// Movement word being shown, with its detail line.
    pub word: Option<(Word, Option<String>)>,
    /// The ship the character flies, when the logs named it (a self-destruct names the pilot's
    /// own) and it has not undocked since. As the client writes it.
    pub ship: Option<String>,
    /// When the logs named that ship (ms): a fit copied later is newer than it.
    pub ship_at: Option<i64>,
    /// Damage, reps and neut rates during a fight, and the HP left when the fit is known.
    pub combat: Option<CombatState>,
    /// Shield, armor and hull left when the fit is known: in a fight, and after one while the
    /// ship's own reps and shield regen refill it (none: full).
    pub hp: Option<[f64; 3]>,
    /// What the ship is doing (mining, shooting, ...), in status line order.
    pub activity: Vec<ActivityState>,
}

/// How a character arrived in a system on its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    /// The first system seen this run (START). No link before it.
    Start,
    /// Through a stargate (a gate-jump line came with the Local change).
    Gate,
    /// No gate line: drawn as a wormhole link (it could also be a filament, bridge or cyno).
    Other,
    /// A new log-in session in another system. No link.
    Login,
    /// A clone jump. No link.
    Clone,
}

/// One system on a character's path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Visit {
    pub system: String,
    /// When the character got there (time on the log line, ms since 1970 UTC).
    pub at: i64,
    pub via: Via,
}

struct PendingLocal {
    system: String,
    /// The system before this change (START if the path is still empty).
    from: Option<String>,
    /// Time on the Local line.
    at: Ms,
    /// Clock time at which to decide.
    decide_at: Ms,
}

#[derive(Default)]
struct Character {
    character_id: Option<String>,
    last_hit: Option<Ms>,
    last_threat: Option<Ms>,
    fight_start: Option<Ms>,
    said_under_attack_for: Option<Ms>,
    light_last: [Option<Ms>; 4],
    /// What lit the scram light last, and the time on that line.
    tackle: Option<(Tackle, Ms)>,
    orange_until: Option<Ms>,
    word: Option<(Word, Option<String>, Ms)>,
    system: Option<String>,
    /// Time on the line that set `system` (the newest line wins, whatever file it came from).
    system_at: Option<Ms>,
    last_gate_jump: Option<Ms>,
    local_files: HashSet<Arc<Path>>,
    pending_local: Option<PendingLocal>,
    last_said: HashMap<CalloutKind, Ms>,
    last_clone: Option<Ms>,
    /// Systems visited this run (live lines only), oldest first; empty until the first move.
    path: Vec<Visit>,
    /// The own ship the logs named last, and the time on that line.
    ship: Option<(String, Ms)>,
    combat: Combat,
    activity: Activity,
}

/// The rules engine. Feed it every [`TailEvent`] in order, and call [`Rules::tick`] after
/// each poll.
pub struct Rules {
    fight_end: Ms,
    red_hold: Ms,
    effect_hold: Ms,
    gate_window: Ms,
    local_grace: Ms,
    word_time: Ms,
    repeat_gap: Ms,
    clone_window: Ms,
    path_limit: usize,
    chars: BTreeMap<String, Character>,
    /// The latest time seen (from `tick` or from a line).
    clock: Ms,
    out: Vec<Output>,
}

impl Character {
    /// Sets the current system unless a newer line already set it.
    fn set_system(&mut self, t: Ms, system: String) {
        if self.system_at.is_none_or(|s| t >= s) {
            self.system = Some(system);
            self.system_at = Some(t);
        }
    }

    /// Adds a live move to the path. The first move also records where it started (START).
    fn visit(&mut self, from: Option<String>, t: Ms, system: &str, via: Via, limit: usize) {
        if self.path.is_empty() {
            if let Some(from) = from.filter(|f| f != system) {
                let at = self.system_at.filter(|&s| s <= t).unwrap_or(t);
                self.path.push(Visit { system: from, at, via: Via::Start });
            }
        }
        if self.path.last().is_some_and(|v| v.system == system) {
            return;
        }
        let via = if self.path.is_empty() { Via::Start } else { via };
        self.path.push(Visit { system: system.to_owned(), at: t, via });
        if self.path.len() > limit {
            let cut = self.path.len() - limit;
            self.path.drain(..cut);
        }
    }
}

/// The pilot's own ship, when a line names it: only "Your Ship will self-destruct in ...". (A
/// scram or point on the pilot says "to you", never the pilot's name or ship: checked on the
/// owner's logs, 2026-12-28.)
fn own_ship(m: &Match) -> Option<String> {
    let ship = match m.signal.as_str() {
        "selfd" => m.groups.get("ship")?.trim().to_owned(),
        _ => return None,
    };
    (!ship.is_empty() && !ship.starts_with('-')).then_some(ship)
}

fn group(m: &Match, names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| m.groups.get(*n)).cloned()
}

fn later(a: Option<Ms>, b: Ms) -> Option<Ms> {
    Some(a.map_or(b, |a| a.max(b)))
}

impl Rules {
    pub fn new(o: RulesOptions) -> Self {
        Rules {
            fight_end: ms(o.fight_end),
            red_hold: ms(o.red_hold),
            effect_hold: ms(o.effect_hold),
            gate_window: ms(o.gate_window),
            local_grace: ms(o.local_grace),
            word_time: ms(o.word_time),
            repeat_gap: ms(o.repeat_gap),
            clone_window: ms(o.clone_window),
            path_limit: o.path_limit,
            chars: BTreeMap::new(),
            clock: 0,
            out: Vec::new(),
        }
    }

    /// Callouts and words produced since the last call, oldest first.
    pub fn drain_outputs(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.out)
    }

    /// Moves the clock to `now` and settles what waited for time to pass (NEW SYSTEM).
    pub fn tick(&mut self, now: SystemTime) {
        self.clock = self.clock.max(system_ms(now));
        let clock = self.clock;
        let fight_end = self.fight_end;
        for c in self.chars.values_mut() {
            let in_fight = c.last_threat.is_some_and(|t| clock - t < fight_end);
            c.combat.tick(clock, in_fight);
        }
        let names: Vec<String> = self.chars.keys().cloned().collect();
        for name in names {
            let due = self.chars[&name].pending_local.as_ref().is_some_and(|p| clock >= p.decide_at);
            if due {
                self.settle_local(&name);
            }
        }
    }

    /// Takes one log line into account.
    pub fn feed(&mut self, e: &TailEvent) {
        let Some(name) = e.character.clone() else { return };
        let t = e.line.time.unix_seconds() * 1000;
        self.clock = self.clock.max(t);
        let live = !e.backlog;
        let c = self.chars.entry(name.clone()).or_default();
        if c.character_id.is_none() {
            c.character_id = e.character_id.clone();
        }
        let Some(m) = &e.signal else { return };
        let ship = || group(m, &["ship", "attackerShip"]);
        if let Some(own) = own_ship(m) {
            let c = self.chars.get_mut(&name).unwrap();
            if c.ship.as_ref().is_none_or(|(_, at)| t >= *at) {
                c.ship = Some((own, t));
            }
        }

        self.activity(&name, t, m);

        match m.signal.as_str() {
            "dmg_pilot" | "dmg_npc" => {
                self.threat(&name, t);
                self.flow(&name, t, m, Flow::DamageIn, None);
                let c = self.chars.get_mut(&name).unwrap();
                c.last_hit = later(c.last_hit, t);
                if c.said_under_attack_for != c.fight_start {
                    c.said_under_attack_for = c.fight_start;
                    self.say(&name, live, CalloutKind::UnderAttack, None);
                }
            }
            "scram" => {
                self.threat(&name, t);
                self.set_tackle(&name, t, Tackle::Scrammed);
                self.light(&name, t, live, Light::Scram, CalloutKind::Scrambled, ship());
            }
            "disrupt" => {
                self.threat(&name, t);
                self.set_tackle(&name, t, Tackle::Pointed);
                self.light(&name, t, live, Light::Scram, CalloutKind::Pointed, ship());
            }
            "blocked" => {
                // A blocked warp says nothing new about who tackles: keep a scram/point name.
                let c = self.chars.get_mut(&name).unwrap();
                let hold = self.effect_hold;
                let named = c.tackle.is_some_and(|(k, at)| k != Tackle::Tackled && t - at < hold);
                if !named {
                    self.set_tackle(&name, t, Tackle::Tackled);
                }
                self.light(&name, t, live, Light::Scram, CalloutKind::Tackled, None)
            }
            "jam" => {
                self.threat(&name, t);
                self.light(&name, t, live, Light::Ecm, CalloutKind::Jammed, None);
            }
            "neut" => {
                self.threat(&name, t);
                self.flow(&name, t, m, Flow::NeutIn, None);
                self.light(&name, t, live, Light::Neut, CalloutKind::Neuted, None);
            }
            "dmg_out" => self.flow(&name, t, m, Flow::DamageOut, None),
            // Capacitor drained from the ship by a nosferatu counts as neut pressure.
            "nos" if m.groups.get("dir").is_some_and(|d| d == "to") => self.flow(&name, t, m, Flow::NeutIn, None),
            "reps" if m.groups.get("dir").is_some_and(|d| d == "by") => {
                let layer = match m.groups.get("kind").map(String::as_str) {
                    Some("armor repaired") => Layer::Armor,
                    Some("hull repaired") => Layer::Hull,
                    _ => Layer::Shield,
                };
                self.flow(&name, t, m, Flow::RepsIn, Some(layer));
            }
            "bubble" => {
                let metres = group(m, &["metres"]);
                self.light(&name, t, live, Light::Bubble, CalloutKind::Bubble, metres);
            }
            "hold_full" => {
                self.word(&name, live, Word::HoldFull, group(m, &["module"]), false);
                self.say_spaced(&name, t, live, CalloutKind::HoldFull, None);
            }
            "decloak" => {
                let object = group(m, &["object"]);
                self.word(&name, live, Word::CloakDropped, object.clone(), true);
                self.say_spaced(&name, t, live, CalloutKind::Decloaked, object);
            }
            "no_ammo" => {
                if let Some(module) = m.groups.get("module") {
                    self.chars.get_mut(&name).unwrap().combat.out_of_charges(module);
                }
                self.word(&name, live, Word::OutOfAmmo, group(m, &["module"]), true)
            }
            "dock_denied" => self.word(&name, live, Word::DockDenied, None, true),
            "docking" => self.word(&name, live, Word::Docking, None, false),
            "undock" => {
                let c = self.chars.get_mut(&name).unwrap();
                // A new ship is boarded docked: the ship a line named before may be gone.
                if c.ship.as_ref().is_some_and(|(_, at)| t >= *at) {
                    c.ship = None;
                }
                if let Some(system) = group(m, &["system"]) {
                    c.set_system(t, system);
                }
                self.word(&name, live, Word::Undocked, group(m, &["station"]), false);
            }
            "gate_jump" => {
                let to = group(m, &["to"]);
                let limit = self.path_limit;
                let c = self.chars.get_mut(&name).unwrap();
                c.last_gate_jump = later(c.last_gate_jump, t);
                if let Some(to) = &to {
                    if live {
                        let from = group(m, &["from"]).or_else(|| c.system.clone());
                        c.visit(from, t, to, Via::Gate, limit);
                    }
                    c.set_system(t, to.clone());
                }
                self.word(&name, live, Word::Jumped, to, false);
            }
            "local" => {
                if let Some(system) = group(m, &["system"]) {
                    self.local(&name, &e.path, t, live, system);
                }
            }
            "fleet_warp" => self.word(&name, live, Word::InWarp, group(m, &["pilot"]), false),
            "regroup" => self.word(&name, live, Word::Regrouping, group(m, &["pilot"]), false),
            "stop" => self.word(&name, live, Word::Stopped, None, false),
            "clone" => {
                let c = self.chars.get_mut(&name).unwrap();
                c.last_clone = later(c.last_clone, t);
            }
            "fleet_boss" => self.word(&name, live, Word::FleetBoss, None, false),
            // Remote capacitor received, and the lines that correct the self repair model.
            "cap_chain" if m.groups.get("dir").is_some_and(|d| d == "by") => self.flow(&name, t, m, Flow::CapIn, None),
            "cap_low" => {
                if let Some(have) = m.groups.get("have").and_then(|x| combat::amount(x)) {
                    self.chars.get_mut(&name).unwrap().combat.cap_seen(t, have);
                }
            }
            _ => {}
        }
    }

    /// A character's full shield, armor and hull, from its copied fit (none: no fit).
    pub fn set_hp(&mut self, character: &str, max: Option<[f64; 3]>) {
        if let Some(c) = self.chars.get_mut(character) {
            c.combat.set_max(max);
        }
    }

    /// Every character's full shield, armor and hull (none: no fit).
    pub fn set_hp_all(&mut self, max: impl Fn(&str) -> Option<[f64; 3]>) {
        for (name, c) in &mut self.chars {
            c.combat.set_max(max(name));
        }
    }

    /// A character's full shield, armor and hull and its fit's own tank: shield regen, and reps
    /// when it has them (none: no fit; no tank: a fit copied before Vigil kept it).
    pub fn set_fit(&mut self, character: &str, max: Option<[f64; 3]>, tank: Option<&LocalTank>) {
        if let Some(c) = self.chars.get_mut(character) {
            c.combat.set_fit(max, tank);
        }
    }

    /// [`Rules::set_fit`] for every character.
    pub fn set_fit_all<'a>(&mut self, fit: impl Fn(&str) -> Option<([f64; 3], Option<&'a LocalTank>)>) {
        for (name, c) in &mut self.chars {
            let f = fit(name);
            c.combat.set_fit(f.map(|f| f.0), f.and_then(|f| f.1));
        }
    }

    /// Every character's tile, by name.
    pub fn tiles(&self) -> Vec<TileState> {
        self.chars.keys().filter_map(|n| self.tile(n)).collect()
    }

    /// The systems a character visited this run, oldest first. Before the first move it is
    /// just the current system (START); empty if the system is not known yet.
    pub fn path(&self, character: &str) -> Vec<Visit> {
        let Some(c) = self.chars.get(character) else { return Vec::new() };
        if !c.path.is_empty() {
            return c.path.clone();
        }
        c.system.iter().map(|s| Visit { system: s.clone(), at: c.system_at.unwrap_or(0), via: Via::Start }).collect()
    }

    /// Puts back a character's path from before a restart (the trip in progress), once its
    /// current system is known and only before its first live move. Where it is now, if not
    /// where the path ends, follows with no link (it moved while Vigil was closed). Returns
    /// false while the character or its system is not known yet (ask again later).
    pub fn restore_path(&mut self, character: &str, visits: &[Visit]) -> bool {
        let limit = self.path_limit;
        let Some(c) = self.chars.get_mut(character) else { return false };
        let Some(now) = c.system.clone() else { return false };
        if !c.path.is_empty() || visits.is_empty() {
            return true;
        }
        let mut path = visits.to_vec();
        let last = path.last().expect("not empty");
        if last.system != now {
            let at = c.system_at.unwrap_or(last.at).max(last.at);
            path.push(Visit { system: now, at, via: Via::Login });
        }
        if path.len() > limit {
            path.drain(..path.len() - limit);
        }
        c.path = path;
        true
    }

    /// One character's tile.
    pub fn tile(&self, character: &str) -> Option<TileState> {
        let c = self.chars.get(character)?;
        let now = self.clock;
        let on = |l: Light| c.light_last[l as usize].is_some_and(|t| now - t < self.effect_hold);
        let lights = Lights { scram: on(Light::Scram), ecm: on(Light::Ecm), neut: on(Light::Neut), bubble: on(Light::Bubble) };
        let red = c.last_hit.is_some_and(|t| now - t < self.red_hold);
        let orange = lights.any() || c.orange_until.is_some_and(|t| now < t);
        let in_fight = c.last_threat.is_some_and(|t| now - t < self.fight_end);
        let combat = if in_fight { c.combat.state(c.fight_start, now) } else { None };
        Some(TileState {
            character: character.to_owned(),
            character_id: c.character_id.clone(),
            colour: if red {
                Colour::Red
            } else if orange {
                Colour::Orange
            } else {
                Colour::Green
            },
            lights,
            tackle: if lights.scram { c.tackle.map(|(k, _)| k) } else { None },
            in_fight,
            system: c.system.clone(),
            word: c.word.as_ref().filter(|w| now < w.2).map(|w| (w.0, w.1.clone())),
            ship: c.ship.as_ref().map(|(s, _)| s.clone()),
            ship_at: c.ship.as_ref().map(|(_, at)| *at),
            combat: combat.clone(),
            hp: combat.and_then(|x| x.hp).or_else(|| c.combat.refill()),
            activity: c.activity.state(now),
        })
    }

    // ---- helpers ----------------------------------------------------------------------------

    fn set_tackle(&mut self, name: &str, t: Ms, kind: Tackle) {
        let c = self.chars.get_mut(name).unwrap();
        if c.tackle.is_none_or(|(_, at)| t >= at) {
            c.tackle = Some((kind, t));
        }
    }

    /// Incoming damage, scram, point, jam or neut at `t`: starts or extends a fight.
    fn threat(&mut self, name: &str, t: Ms) {
        let fight_end = self.fight_end;
        let c = self.chars.get_mut(name).unwrap();
        let ongoing = c.last_threat.is_some_and(|l| t - l < fight_end);
        if !ongoing {
            c.fight_start = Some(t);
        }
        c.last_threat = later(c.last_threat, t);
    }

    /// The activity a line shows (mining, shooting, ...). Backlog lines count too: their
    /// times are old, so they have expired by the time Vigil shows anything.
    fn activity(&mut self, name: &str, t: Ms, m: &Match) {
        let c = self.chars.get_mut(name).unwrap();
        let a = &mut c.activity;
        let amount = || m.groups.get("amount").and_then(|x| combat::amount(x));
        let dir = m.groups.get("dir").map(String::as_str);
        match m.signal.as_str() {
            "dmg_out" => a.add(Act::Shooting, t, Some(amount().unwrap_or(0.0))),
            "reps" if dir == Some("to") => a.add(Act::Repping, t, amount()),
            "reps" if dir == Some("by") => a.add(Act::Repped, t, None),
            "cap_chain" if dir == Some("to") => a.add(Act::CapChain, t, amount()),
            "boosts" => a.add_count(Act::Boosting, t, m.groups.get("count").and_then(|x| combat::amount(x))),
            "drones" => a.add(Act::Drones, t, None),
            "mining" => {
                let gas = m.kind.as_deref() == Some("residue") || m.groups.get("ore").is_some_and(|o| activity::is_gas(o));
                a.add(if gas { Act::Huffing } else { Act::Mining }, t, None);
            }
            "depleted" => a.add(Act::Depleted, t, None),
            "reload" => {
                if let Some(s) = m.groups.get("seconds").and_then(|x| combat::amount(x)) {
                    a.reload(t, s);
                    if let Some(module) = m.groups.get("module") {
                        c.combat.reloading(t, module, s);
                    }
                }
            }
            "autopilot" if m.groups.get("action").is_some_and(|x| x == "disabled") => a.stop(Act::Autopilot),
            "autopilot" => a.add(Act::Autopilot, t, None),
            "gate_jump" | "docking" | "undock" => a.moved(),
            _ => {}
        }
    }

    /// A line's amount for the combat numbers. Only counted during a fight.
    fn flow(&mut self, name: &str, t: Ms, m: &Match, flow: Flow, layer: Option<Layer>) {
        let fight_end = self.fight_end;
        let c = self.chars.get_mut(name).unwrap();
        let fight = c.fight_start.filter(|_| c.last_threat.is_some_and(|l| t - l < fight_end));
        let amount = m.groups.get("amount").and_then(|a| combat::amount(a)).unwrap_or(0.0);
        c.combat.add(fight, t, flow, amount, layer);
    }

    /// An effect light line: the callout is said only when the light turns on.
    fn light(&mut self, name: &str, t: Ms, live: bool, light: Light, kind: CalloutKind, detail: Option<String>) {
        let hold = self.effect_hold;
        let c = self.chars.get_mut(name).unwrap();
        let slot = &mut c.light_last[light as usize];
        let was_on = slot.is_some_and(|l| t - l < hold);
        *slot = later(*slot, t);
        if !was_on {
            self.say(name, live, kind, detail);
        }
    }

    fn say(&mut self, name: &str, live: bool, kind: CalloutKind, detail: Option<String>) {
        if live {
            self.out.push(Output::Callout { character: name.to_owned(), kind, detail });
        }
    }

    /// A callout said at most once per `repeat_gap` per character.
    fn say_spaced(&mut self, name: &str, t: Ms, live: bool, kind: CalloutKind, detail: Option<String>) {
        let gap = self.repeat_gap;
        let c = self.chars.get_mut(name).unwrap();
        if c.last_said.get(&kind).is_some_and(|&l| t - l < gap) {
            return;
        }
        if live {
            c.last_said.insert(kind, t);
        }
        self.say(name, live, kind, detail);
    }

    /// Shows a movement word (live lines only); `orange` also turns the tile orange meanwhile.
    fn word(&mut self, name: &str, live: bool, word: Word, detail: Option<String>, orange: bool) {
        if !live {
            return;
        }
        let until = self.clock + self.word_time;
        let c = self.chars.get_mut(name).unwrap();
        c.word = Some((word, detail.clone(), until));
        if orange {
            c.orange_until = later(c.orange_until, until);
        }
        self.out.push(Output::Word { character: name.to_owned(), word, detail });
    }

    /// A Local change. JUMPED or NEW SYSTEM is decided `local_grace` after it arrives.
    fn local(&mut self, name: &str, path: &Arc<Path>, t: Ms, live: bool, system: String) {
        let grace = self.local_grace;
        let clock = self.clock;
        let c = self.chars.get_mut(name).unwrap();
        let first_of_session = c.local_files.insert(path.clone());
        let unknown_before = c.system.is_none();
        let same = c.system.as_deref() == Some(system.as_str());
        let had_pending = c.pending_local.is_some();
        if had_pending {
            self.settle_local(name);
        }
        let limit = self.path_limit;
        let c = self.chars.get_mut(name).unwrap();
        let from = c.system.clone();
        c.set_system(t, system.clone());
        if live && !unknown_before && !same {
            if first_of_session {
                // Logged in somewhere else: a new place on the path, with no link to it.
                c.visit(from, t, &system, Via::Login, limit);
            } else {
                c.pending_local = Some(PendingLocal { system, from, at: t, decide_at: clock + grace });
            }
        }
    }

    /// Decides a waiting Local change: NEW SYSTEM unless a gate jump came with it.
    fn settle_local(&mut self, name: &str) {
        let (window, grace, clone_window, limit) = (self.gate_window, self.local_grace, self.clone_window, self.path_limit);
        let c = self.chars.get_mut(name).unwrap();
        let Some(p) = c.pending_local.take() else { return };
        let gated = c.last_gate_jump.is_some_and(|g| g >= p.at - window && g <= p.at + grace);
        if !gated {
            let cloned = c.last_clone.is_some_and(|k| k >= p.at - clone_window && k <= p.at + grace);
            let via = if cloned { Via::Clone } else { Via::Other };
            c.visit(p.from, p.at, &p.system, via, limit);
            self.word(name, true, Word::NewSystem, Some(p.system), false);
        }
    }
}
