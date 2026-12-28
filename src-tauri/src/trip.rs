//! The trip log (milestone 5 step 1). Every 2 s the app's state is compared with what was
//! seen before, and what is new is written down as events, one JSON line each, in one file
//! per trip (`trips\YYYY-MM-DD_HH-MM.jsonl`, EVE time). Only parsed results are kept: never
//! clipboard text (CLAUDE.md rule 6), and from Local only the names of dangerous pilots.
//!
//! A trip: all characters together. A new one starts at the first jump after an hour with no
//! jump; after a restart, the last trip goes on if its last event is less than an hour old.

use crate::clip::Copied;
use crate::local::LocalView;
use crate::map::{Map, Space};
use copies::Copy;
use rules::{CombatState, Via, Visit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

type Ms = i64;
const SECOND: Ms = 1000;
/// Longer than this between two snapshots of a fight: Vigil was not running in between.
const FIGHT_GAP: Ms = 30 * SECOND;
const HOUR: Ms = 3_600_000;
/// No jump for this long: the next jump starts a new trip.
pub const TRIP_GAP: Ms = HOUR;
/// A Local copy is written once its lookup is done, or after this long without it.
const LOCAL_WAIT: Ms = 60 * SECOND;

/// One line of a trip file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// A character reached a system.
    Arrive {
        at: Ms,
        character: String,
        system: String,
        /// gate, other (wormhole, filament, bridge…), login, clone, start.
        via: String,
        /// "k" or "j".
        space: String,
        security: Option<f64>,
        class: Option<String>,
        region: Option<String>,
        effect: Option<String>,
    },
    /// The threat level of a system a character is in changed.
    Threat { at: Ms, system: String, level: String, reasons: serde_json::Value },
    /// A Local copy: counts, and the names of dangerous pilots only.
    Local { at: Ms, character: String, system: Option<String>, count: usize, blue: usize, dangerous: usize, names: Vec<String> },
    /// A d-scan copy, summed up.
    Dscan {
        at: Ms,
        character: String,
        system: Option<String>,
        ships: u32,
        roles: BTreeMap<String, u32>,
        fleet: Option<String>,
        structures: u32,
        threat: String,
    },
    /// A probe scan: signatures by type, and how many are new on this trip.
    Probes { at: Ms, character: String, system: Option<String>, total: usize, by_type: BTreeMap<String, u32>, new: usize },
    /// A Locations copy (saved bookmarks, not a scan; owner, 2026-12-23): its sites by group and
    /// the other bookmarks, counted only. No "new": bookmarks say nothing about what is there now.
    Locations { at: Ms, character: String, system: Option<String>, sites: usize, others: u32, by_type: BTreeMap<String, u32> },
    /// A fit copied.
    Fit { at: Ms, character: String, ship: String },
    /// A fight that ended: from its start, how long, damage taken, peak rates, least HP left.
    Fight {
        at: Ms,
        character: String,
        system: Option<String>,
        seconds: i64,
        taken: f64,
        peak_in: f64,
        peak_out: f64,
        /// Shield, armor and hull left at the worst moment (when the fit is known).
        lowest: Option<[f64; 3]>,
    },
    /// A kill (zKillboard) in a system while a character was there.
    Kill { at: Ms, system: String, id: u64, victim_ship: Option<String>, attackers: usize },
    /// The travel route: set, cleared, reached, shortcut taken.
    Route { at: Ms, what: String, dest: Option<String> },
    /// An intel report (milestone 6) about a character: the system reported, how far, the
    /// count and ships, or a clear. Never who said it, what was said, or the channel.
    Intel {
        at: Ms,
        character: String,
        system: String,
        jumps: u32,
        clear: bool,
        count: Option<u32>,
        ships: Vec<(String, u32)>,
    },
}

impl Event {
    pub fn at(&self) -> Ms {
        match self {
            Event::Arrive { at, .. }
            | Event::Threat { at, .. }
            | Event::Local { at, .. }
            | Event::Dscan { at, .. }
            | Event::Probes { at, .. }
            | Event::Locations { at, .. }
            | Event::Fit { at, .. }
            | Event::Fight { at, .. }
            | Event::Kill { at, .. }
            | Event::Route { at, .. }
            | Event::Intel { at, .. } => *at,
        }
    }
}

/// One character's tile, as far as the trip log cares.
#[derive(Debug, Clone, Default)]
pub struct TileNow {
    pub character: String,
    pub system: Option<String>,
    pub in_fight: bool,
    pub combat: Option<CombatState>,
}

/// What the log loop shares with the trip log after each poll.
#[derive(Debug, Default)]
pub struct Feed {
    pub paths: BTreeMap<String, Vec<Visit>>,
    pub tiles: Vec<TileNow>,
}

/// What the app knows now.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub now: Ms,
    /// Each character's path this run (live lines only).
    pub paths: BTreeMap<String, Vec<Visit>>,
    pub tiles: Vec<TileNow>,
    /// The latest copy of each kind per character.
    pub copies: Vec<Copied>,
    /// Local lookups, by the character who copied.
    pub locals: HashMap<String, LocalView>,
    pub side: threat::Side,
    /// Threat level and reasons, by system.
    pub threat: BTreeMap<String, (String, serde_json::Value)>,
    /// zKillboard kills of the systems characters are in.
    pub kills: BTreeMap<String, Vec<threat::Kill>>,
    pub dest: Option<String>,
    pub shortcut: bool,
    /// Intel reports within the danger zone (milestone 6).
    pub intel: Vec<crate::intel_board::Shown>,
}

struct Fight {
    start: Ms,
    /// The last snapshot that saw it on.
    seen: Ms,
    system: Option<String>,
    taken: f64,
    peak_in: f64,
    peak_out: f64,
    lowest: Option<[f64; 3]>,
}

/// Turns snapshots into events: only what is new since the last one.
#[derive(Default)]
pub struct Recorder {
    visits: HashSet<(String, String, Ms)>,
    copies: HashSet<(String, &'static str, Ms)>,
    /// Local copies waiting for their lookup: (character, copy time) → first seen.
    waiting: HashMap<(String, Ms), Ms>,
    threat: HashMap<String, String>,
    fights: HashMap<String, Fight>,
    kills: HashSet<u64>,
    /// Signature IDs seen on this trip, per system.
    sigs: HashMap<String, HashSet<String>>,
    dest: Option<String>,
    shortcut: bool,
    started: bool,
    /// Each character's last system written (also from the trip file, after a restart).
    last: HashMap<String, String>,
    /// Intel reports already looked at, and each reported system's last line (time, jumps).
    intel_seen: HashSet<u64>,
    intel_last: HashMap<String, (Ms, u32)>,
}

impl Recorder {
    pub fn observe(&mut self, s: &Snapshot) -> Vec<Event> {
        let mut out = Vec::new();
        let map = Map::get();

        // Jumps.
        for (character, path) in &s.paths {
            for (i, v) in path.iter().enumerate() {
                if !self.visits.insert((character.clone(), v.system.clone(), v.at)) {
                    continue;
                }
                // "START" is only where the run began: already written there, it is not a
                // jump. Somewhere else: at the run's start, the character moved while Vigil was
                // closed (no link, as a log-in); later, it moved with no gate line.
                let mut via = word(&v.via);
                let last = self.last.insert(character.clone(), v.system.clone());
                if v.via == Via::Start {
                    match last {
                        Some(l) if l == v.system => continue,
                        Some(_) if i == 0 => via = "login".into(),
                        Some(_) => via = "other".into(),
                        None => {}
                    }
                }
                let info = map.system(&v.system);
                out.push(Event::Arrive {
                    at: v.at,
                    character: character.clone(),
                    system: v.system.clone(),
                    via,
                    space: info.map_or("k", |i| if i.space == Space::J { "j" } else { "k" }).into(),
                    security: info.and_then(|i| i.security),
                    class: info.and_then(|i| i.class.clone()),
                    region: info.map(|i| i.region.clone()),
                    effect: info.and_then(|i| i.effect.clone()),
                });
            }
        }

        // Threat levels of the systems characters are in.
        for (system, (level, reasons)) in &s.threat {
            if level != "unknown" && self.threat.get(system) != Some(level) {
                self.threat.insert(system.clone(), level.clone());
                out.push(Event::Threat { at: s.now, system: system.clone(), level: level.clone(), reasons: reasons.clone() });
            }
        }

        // Copies.
        for c in &s.copies {
            let key = (c.character.clone(), c.copy.label(), c.at);
            if self.copies.contains(&key) {
                continue;
            }
            match &c.copy {
                Copy::Local { pilots } => {
                    let view = s.locals.get(&c.character).filter(|v| v.at == c.at);
                    let first = *self.waiting.entry((c.character.clone(), c.at)).or_insert(s.now);
                    let done = view.is_some_and(|v| !v.busy);
                    if !done && s.now - first < LOCAL_WAIT {
                        continue;
                    }
                    self.waiting.remove(&(c.character.clone(), c.at));
                    let others: Vec<_> = view.map(|v| v.pilots.iter().filter(|p| !p.own).collect()).unwrap_or_default();
                    let blue = others
                        .iter()
                        .filter(|p| s.side.has(p.id, p.corp.as_ref().map(|o| o.id), p.alliance.as_ref().map(|o| o.id)))
                        .count();
                    let dangerous: Vec<String> =
                        others.iter().filter(|p| p.stats.is_some_and(|st| st.dangerous)).map(|p| p.name.clone()).collect();
                    out.push(Event::Local {
                        at: c.at,
                        character: c.character.clone(),
                        system: c.system.clone(),
                        count: pilots.len(),
                        blue,
                        dangerous: dangerous.len(),
                        names: dangerous,
                    });
                }
                Copy::Dscan { .. } => {
                    let Some(r) = &c.dscan else { continue };
                    out.push(Event::Dscan {
                        at: c.at,
                        character: c.character.clone(),
                        system: c.system.clone(),
                        ships: r.ships,
                        roles: r.roles.iter().filter(|(_, n)| *n > 0).map(|(role, n)| (word(role), *n)).collect(),
                        fleet: r.fleet.clone(),
                        structures: r.structures,
                        threat: word(&r.threat),
                    });
                }
                Copy::Probes { sigs } => {
                    let mut by_type = BTreeMap::new();
                    for sig in sigs {
                        *by_type.entry(sig.group.clone().unwrap_or_else(|| "Unknown".into())).or_insert(0) += 1;
                    }
                    let seen = self.sigs.entry(c.system.clone().unwrap_or_default()).or_default();
                    let new = sigs.iter().filter(|sig| seen.insert(sig.id.clone())).count();
                    out.push(Event::Probes {
                        at: c.at,
                        character: c.character.clone(),
                        system: c.system.clone(),
                        total: sigs.len(),
                        by_type,
                        new,
                    });
                }
                Copy::Locations { sites, others } => {
                    let mut by_type = BTreeMap::new();
                    for site in sites {
                        *by_type.entry(site.group.clone().unwrap_or_else(|| "Unknown".into())).or_insert(0) += 1;
                    }
                    out.push(Event::Locations {
                        at: c.at,
                        character: c.character.clone(),
                        system: c.system.clone(),
                        sites: sites.len(),
                        others: *others,
                        by_type,
                    });
                }
                Copy::Fit(f) => out.push(Event::Fit { at: c.at, character: c.character.clone(), ship: f.ship.clone() }),
            }
            self.copies.insert(key);
        }

        // Fights: followed while on, written when over.
        for t in &s.tiles {
            match (t.in_fight, self.fights.get_mut(&t.character)) {
                (true, Some(f)) => {
                    f.seen = s.now;
                    if let Some(c) = &t.combat {
                        f.taken = f.taken.max(c.taken);
                        f.peak_in = f.peak_in.max(c.dps_in);
                        f.peak_out = f.peak_out.max(c.dps_out);
                        if let Some(hp) = c.hp {
                            if f.lowest.is_none_or(|l| hp.iter().sum::<f64>() < l.iter().sum::<f64>()) {
                                f.lowest = Some(hp);
                            }
                        }
                    }
                }
                (true, None) => {
                    let c = t.combat.clone().unwrap_or_default();
                    self.fights.insert(
                        t.character.clone(),
                        Fight { start: s.now, seen: s.now, system: t.system.clone(), taken: c.taken, peak_in: c.dps_in, peak_out: c.dps_out, lowest: c.hp },
                    );
                }
                (false, Some(_)) => {
                    let f = self.fights.remove(&t.character).expect("just seen");
                    // Snapshots come every 2 s: a long gap means Vigil was not running (the PC
                    // slept), so the fight is timed to the last snapshot that saw it.
                    let end = if s.now - f.seen > FIGHT_GAP { f.seen } else { s.now };
                    out.push(Event::Fight {
                        at: f.start,
                        character: t.character.clone(),
                        system: f.system,
                        seconds: (end - f.start) / SECOND,
                        taken: f.taken.round(),
                        peak_in: f.peak_in.round(),
                        peak_out: f.peak_out.round(),
                        lowest: f.lowest.map(|l| l.map(f64::round)),
                    });
                }
                (false, None) => {}
            }
        }

        // Kills in a system while a character was there (since it arrived).
        for (system, kills) in &s.kills {
            let since = s
                .paths
                .values()
                .filter_map(|p| p.last().filter(|v| &v.system == system).map(|v| v.at))
                .min();
            let Some(since) = since else { continue };
            for k in kills.iter().filter(|k| k.time >= since && !k.npc) {
                if self.kills.insert(k.id) {
                    out.push(Event::Kill {
                        at: k.time,
                        system: system.clone(),
                        id: k.id,
                        victim_ship: k.victim_ship.and_then(crate::presence::ship_name),
                        attackers: k.attackers.iter().filter(|a| a.character.is_some()).count(),
                    });
                }
            }
        }

        // Intel: each new report once, about the same character as on screen. Start-up lines are
        // left out; a system already written in the last minute only again when closer; clears
        // always (decided 2026-12-13).
        for r in s.intel.iter().rev() {
            if !self.intel_seen.insert(r.id) || r.quiet {
                continue;
            }
            let Some(p) = r.spots.iter().find(|p| p.main).or(r.spots.first()) else { continue };
            if !r.clear {
                let recent = self.intel_last.get(&p.system).is_some_and(|&(t, j)| r.at - t < crate::intel_board::REPEAT_MS && p.jumps >= j);
                if recent {
                    continue;
                }
                self.intel_last.insert(p.system.clone(), (r.at, p.jumps));
            }
            out.push(Event::Intel {
                at: r.at,
                character: p.character.clone(),
                system: p.system.clone(),
                jumps: p.jumps,
                clear: r.clear,
                count: r.count,
                ships: r.ships.clone(),
            });
        }

        // The route (the first look only notes what is set).
        if self.started && s.dest != self.dest {
            let at_dest = |d: &str| s.tiles.iter().any(|t| t.system.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(d)));
            let what = match (&self.dest, &s.dest) {
                (_, Some(_)) => "set",
                (Some(old), None) if at_dest(old) => "reached",
                _ => "cleared",
            };
            out.push(Event::Route { at: s.now, what: what.into(), dest: s.dest.clone().or(self.dest.clone()) });
        }
        if self.started && s.shortcut && !self.shortcut {
            out.push(Event::Route { at: s.now, what: "shortcut".into(), dest: s.dest.clone() });
        }
        self.dest = s.dest.clone();
        self.shortcut = s.shortcut;
        self.started = true;

        out.sort_by_key(Event::at);
        out
    }

    /// Each character's last system in the trip file (after a restart).
    pub fn seed(&mut self, last: HashMap<String, String>) {
        self.last = last;
    }

    /// The arrivals already in the trip file: a path put back after a restart is not new.
    pub fn seed_visits(&mut self, visits: impl IntoIterator<Item = (String, String, Ms)>) {
        self.visits.extend(visits);
    }

    /// A new trip: signatures count as new again.
    pub fn new_trip(&mut self) {
        self.sigs.clear();
    }
}

/// A serialized enum value as a word ("combat", "high").
fn word<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

// ---- files -----------------------------------------------------------------------------------------

/// The trip files: which one is open, and when the last jump and event were.
pub struct Journal {
    dir: PathBuf,
    file: Option<PathBuf>,
    last_jump: Option<Ms>,
}

impl Journal {
    /// Opens the trips folder; the newest trip goes on if its last event is under an hour old.
    pub fn open(dir: &Path, now: Ms) -> Journal {
        let mut j = Journal { dir: dir.to_path_buf(), file: None, last_jump: None };
        let Some(newest) = trip_files(dir).into_iter().last() else { return j };
        let events = read(&newest);
        let last = events.iter().map(Event::at).max();
        if last.is_some_and(|t| now - t < TRIP_GAP) {
            j.last_jump = events.iter().filter(|e| matches!(e, Event::Arrive { .. })).map(Event::at).max();
            j.file = Some(newest);
        }
        j
    }

    /// Each character's last system in the open trip.
    pub fn last_systems(&self) -> HashMap<String, String> {
        let mut last = HashMap::new();
        for e in self.file.as_deref().map(read).unwrap_or_default() {
            if let Event::Arrive { character, system, .. } = e {
                last.insert(character, system);
            }
        }
        last
    }

    /// Every arrival in the open trip: (character, system, time).
    pub fn arrivals(&self) -> Vec<(String, String, Ms)> {
        self.file
            .as_deref()
            .map(read)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| match e {
                Event::Arrive { at, character, system, .. } => Some((character, system, at)),
                _ => None,
            })
            .collect()
    }

    /// Writes events; returns true when a new trip started.
    pub fn write(&mut self, events: &[Event]) -> std::io::Result<bool> {
        let mut new_trip = false;
        for e in events {
            if let Event::Arrive { at, .. } = e {
                if self.last_jump.is_some_and(|t| at - t >= TRIP_GAP) {
                    self.file = None;
                }
                self.last_jump = Some(self.last_jump.map_or(*at, |t| t.max(*at)));
            }
            if self.file.is_none() {
                std::fs::create_dir_all(&self.dir)?;
                let mut path = self.dir.join(format!("{}.jsonl", file_stamp(e.at())));
                let mut n = 2;
                while path.exists() {
                    path = self.dir.join(format!("{}_{n}.jsonl", file_stamp(e.at())));
                    n += 1;
                }
                self.file = Some(path);
                new_trip = true;
            }
            let path = self.file.as_ref().expect("set above");
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
            writeln!(f, "{}", serde_json::to_string(e).map_err(std::io::Error::other)?)?;
        }
        Ok(new_trip)
    }
}

/// The trip files, oldest first.
pub fn trip_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    files
}

/// A trip file's events (lines that do not read are skipped).
pub fn read(path: &Path) -> Vec<Event> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

// ---- reading trips back (the trip report window) --------------------------------------------------

/// One trip in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// The file's name without ".jsonl".
    pub id: String,
    pub start: Ms,
    pub end: Ms,
    /// Moves between systems (by gate, wormhole or other).
    pub jumps: usize,
    pub systems: usize,
    pub characters: Vec<String>,
    pub kills: usize,
    pub fights: usize,
    /// Still being written (the newest trip, its last event under an hour old).
    pub current: bool,
}

/// A character's stay in a system, with what happened there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stay {
    /// The arrival (an `arrive` event).
    pub arrive: Event,
    /// When the character moved on (none: still there, or the trip ended).
    pub until: Option<Ms>,
    /// Threat changes, copies, fights and kills during the stay, oldest first.
    pub events: Vec<Event>,
}

/// One row of the report's timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "row", rename_all = "snake_case")]
pub enum Row {
    Stay(Stay),
    /// A route event, between the stays.
    Route(Event),
}

/// One move of a character, for the report's map.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub system: String,
    pub at: Ms,
    pub via: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub summary: Summary,
    pub rows: Vec<Row>,
    /// Each character's moves, oldest first (the map's trails).
    pub paths: BTreeMap<String, Vec<Step>>,
    /// The static data of every system visited (filled when read from disk).
    pub systems: BTreeMap<String, crate::map::SystemInfo>,
}

fn summary(id: String, events: &[Event], current: bool) -> Summary {
    let mut systems = HashSet::new();
    let mut characters: Vec<String> = Vec::new();
    let mut jumps = 0;
    for e in events {
        if let Event::Arrive { character, system, via, .. } = e {
            systems.insert(system.clone());
            if !characters.contains(character) {
                characters.push(character.clone());
            }
            if via == "gate" || via == "other" {
                jumps += 1;
            }
        }
    }
    Summary {
        id,
        start: events.iter().map(Event::at).min().unwrap_or(0),
        end: events.iter().map(Event::at).max().unwrap_or(0),
        jumps,
        systems: systems.len(),
        characters,
        kills: events.iter().filter(|e| matches!(e, Event::Kill { .. })).count(),
        fights: events.iter().filter(|e| matches!(e, Event::Fight { .. })).count(),
        current,
    }
}

/// Puts each event in the stay it belongs to: a copy or fight in the character's stay at that
/// time; a threat change or kill in the latest stay in that system by then.
pub fn report(id: String, events: &[Event], current: bool) -> Report {
    let mut events = events.to_vec();
    events.sort_by_key(Event::at);
    let mut stays: Vec<Stay> = Vec::new();
    let mut routes = Vec::new();
    let mut rest = Vec::new();
    for e in &events {
        match e {
            Event::Arrive { at, character, .. } => {
                if let Some(prev) = stays.iter_mut().rev().find(|s| matches!(&s.arrive, Event::Arrive { character: c, .. } if c == character)) {
                    prev.until = Some(*at);
                }
                stays.push(Stay { arrive: e.clone(), until: None, events: Vec::new() });
            }
            Event::Route { .. } => routes.push(e.clone()),
            _ => rest.push(e.clone()),
        }
    }
    let of = |s: &Stay| match &s.arrive {
        Event::Arrive { at, character, system, .. } => (*at, character.clone(), system.clone()),
        _ => unreachable!("stays start with an arrival"),
    };
    for e in rest {
        let at = e.at();
        let pick = |want: &dyn Fn(&str, &str) -> bool| {
            let matching: Vec<usize> = (0..stays.len()).filter(|&i| { let (_, c, s) = of(&stays[i]); want(&c, &s) }).collect();
            matching.iter().rev().copied().find(|&i| of(&stays[i]).0 <= at).or(matching.first().copied())
        };
        let i = match &e {
            Event::Threat { system, .. } | Event::Kill { system, .. } => pick(&|_, s| s == system),
            Event::Local { character, .. }
            | Event::Dscan { character, .. }
            | Event::Probes { character, .. }
            | Event::Locations { character, .. }
            | Event::Fit { character, .. }
            | Event::Fight { character, .. }
            | Event::Intel { character, .. } => pick(&|c, _| c == character),
            _ => None,
        };
        if let Some(i) = i {
            stays[i].events.push(e);
        }
    }
    let mut paths: BTreeMap<String, Vec<Step>> = BTreeMap::new();
    for s in &stays {
        if let Event::Arrive { at, character, system, via, .. } = &s.arrive {
            paths.entry(character.clone()).or_default().push(Step { system: system.clone(), at: *at, via: via.clone() });
        }
    }
    let mut rows: Vec<(Ms, Row)> = stays.into_iter().map(|s| (s.arrive.at(), Row::Stay(s))).collect();
    rows.extend(routes.into_iter().map(|r| (r.at(), Row::Route(r))));
    rows.sort_by_key(|(at, _)| *at);
    Report { summary: summary(id, &events, current), rows: rows.into_iter().map(|(_, r)| r).collect(), paths, systems: BTreeMap::new() }
}

/// The trip being written: the newest, if its last event is under an hour old.
fn current_id(dir: &Path, now: Ms) -> Option<String> {
    let newest = trip_files(dir).into_iter().last()?;
    let last = read(&newest).iter().map(Event::at).max()?;
    (now - last < TRIP_GAP).then(|| stem(&newest))
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Every trip, newest first.
pub fn list(dir: &Path, now: Ms) -> Vec<Summary> {
    let current = current_id(dir, now);
    let mut out: Vec<Summary> = trip_files(dir)
        .iter()
        .map(|p| {
            let id = stem(p);
            summary(id.clone(), &read(p), current.as_deref() == Some(&id))
        })
        .collect();
    out.reverse();
    out
}

/// The file of a trip in the list (none for any other name).
fn file_of(dir: &Path, id: &str) -> Option<PathBuf> {
    trip_files(dir).into_iter().find(|p| stem(p) == id)
}

/// The trip in progress, for the travel window after a restart: each character's moves as a
/// path, and when the trip ends if nothing new comes (its last event + 1 h).
pub fn paths_to_restore(dir: &Path, now: Ms) -> (BTreeMap<String, Vec<Visit>>, Ms) {
    let mut paths: BTreeMap<String, Vec<Visit>> = BTreeMap::new();
    let Some(id) = current_id(dir, now) else { return (paths, now) };
    let Some(file) = file_of(dir, &id) else { return (paths, now) };
    let mut events = read(&file);
    events.sort_by_key(Event::at);
    let until = events.iter().map(Event::at).max().unwrap_or(now) + TRIP_GAP;
    for e in events {
        if let Event::Arrive { at, character, system, via, .. } = e {
            let path = paths.entry(character).or_default();
            if path.last().is_some_and(|v| v.system == system) {
                continue;
            }
            let via = match via.as_str() {
                _ if path.is_empty() => Via::Start,
                "gate" => Via::Gate,
                "other" => Via::Other,
                "clone" => Via::Clone,
                _ => Via::Login,
            };
            path.push(Visit { system, at, via });
        }
    }
    (paths, until)
}

/// Whether a trip of that name is in the list (an export is named after it).
pub fn exists(dir: &Path, id: &str) -> bool {
    file_of(dir, id).is_some()
}

pub fn open_report(dir: &Path, id: &str, now: Ms) -> Option<Report> {
    let path = file_of(dir, id)?;
    let mut r = report(id.to_owned(), &read(&path), current_id(dir, now).as_deref() == Some(id));
    let map = Map::get();
    for step in r.paths.values().flatten() {
        if !r.systems.contains_key(&step.system) {
            if let Some(info) = map.system(&step.system) {
                r.systems.insert(step.system.clone(), info.clone());
            }
        }
    }
    Some(r)
}

/// Deletes every trip that has ended (settings: CLEAR TRIP LOG); returns how many.
pub fn clear_ended(dir: &Path, now: Ms) -> usize {
    let current = current_id(dir, now);
    trip_files(dir).into_iter().filter(|p| Some(stem(p)) != current).filter(|p| std::fs::remove_file(p).is_ok()).count()
}

/// Deletes a trip that has ended.
pub fn delete(dir: &Path, id: &str, now: Ms) -> Result<(), String> {
    let path = file_of(dir, id).ok_or("No such trip.")?;
    if current_id(dir, now).as_deref() == Some(id) {
        return Err("This trip is still going.".into());
    }
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// "2026-12-12_21-05" (UTC, EVE time).
fn file_stamp(ms: Ms) -> String {
    let mins = ms.div_euclid(60_000);
    let (days, rem) = (mins.div_euclid(1440), mins.rem_euclid(1440));
    // Days since 1970 to a date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}", rem / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use copies::{Fit, Sig, SigKind};

    const T0: Ms = 1_900_000_000_000;

    fn visit(system: &str, at: Ms, via: Via) -> Visit {
        Visit { system: system.into(), at, via }
    }
    fn copied(character: &str, system: &str, at: Ms, copy: Copy) -> Copied {
        Copied { character: character.into(), system: Some(system.into()), at, copy, dscan: None, new_ids: None, fit: None }
    }
    fn sig(id: &str, group: Option<&str>) -> Sig {
        Sig { id: id.into(), kind: SigKind::Signature, group: group.map(Into::into), name: None, signal: 100.0, au: None }
    }

    #[test]
    fn writes_only_what_is_new() {
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        s.paths.insert("Test Pilot Alpha".into(), vec![visit("Jita", T0 - 5000, Via::Start)]);
        s.dest = Some("Amarr".into());
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Arrive { system, via, space, .. }] if system == "Jita" && via == "start" && space == "k"));
        assert!(r.observe(&s).is_empty(), "nothing new, and a route already set is not an event");

        // A gate jump, a fit and a probe scan.
        s.now = T0 + 60_000;
        s.paths.get_mut("Test Pilot Alpha").unwrap().push(visit("Perimeter", T0 + 50_000, Via::Gate));
        s.copies.push(copied("Test Pilot Alpha", "Perimeter", T0 + 55_000, Copy::Fit(Fit { ship: "Heron".into(), items: vec![] })));
        s.copies.push(copied("Test Pilot Alpha", "Perimeter", T0 + 56_000, Copy::Probes { sigs: vec![sig("ABC-123", Some("Wormhole")), sig("DEF-456", None)] }));
        let e = r.observe(&s);
        assert_eq!(e.len(), 3);
        assert!(matches!(&e[0], Event::Arrive { system, via, .. } if system == "Perimeter" && via == "gate"));
        assert!(matches!(&e[1], Event::Fit { ship, .. } if ship == "Heron"));
        let Event::Probes { total, by_type, new, .. } = &e[2] else { panic!() };
        assert_eq!((*total, by_type.get("Wormhole"), by_type.get("Unknown"), *new), (2, Some(&1), Some(&1), 2));

        // The same signatures again later: none new.
        s.copies[1] = copied("Test Pilot Alpha", "Perimeter", T0 + 70_000, Copy::Probes { sigs: vec![sig("ABC-123", Some("Wormhole"))] });
        s.now = T0 + 80_000;
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Probes { new: 0, .. }]));

        // A Locations copy: its own event, counts only, and it is not a scan.
        let mark = |id: Option<&str>, group: &str| copies::Bookmark { id: id.map(Into::into), name: "Test Site".into(), group: Some(group.into()), system: None };
        let sites = vec![mark(Some("GHI-789"), "Gas Site"), mark(None, "Gas Site"), mark(Some("JKL-012"), "Relic Site")];
        s.copies.push(copied("Test Pilot Alpha", "Perimeter", T0 + 90_000, Copy::Locations { sites, others: 2 }));
        s.now = T0 + 95_000;
        let e = r.observe(&s);
        let [Event::Locations { sites, others, by_type, .. }] = &e[..] else { panic!("{e:?}") };
        assert_eq!((*sites, *others, by_type.get("Gas Site"), by_type.get("Relic Site")), (3, 2, Some(&2), Some(&1)));
        // Its IDs are still new to the next scan.
        s.copies[1] = copied("Test Pilot Alpha", "Perimeter", T0 + 100_000, Copy::Probes { sigs: vec![sig("GHI-789", None)] });
        s.now = T0 + 105_000;
        assert!(matches!(&r.observe(&s)[..], [Event::Probes { new: 1, .. }]));
    }

    #[test]
    fn start_is_written_once_and_a_move_from_it_is_not_a_start() {
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        let pilot = "Test Pilot Alpha".to_string();
        s.paths.insert(pilot.clone(), vec![visit("J104624", T0 - 9000, Via::Start)]);
        assert_eq!(r.observe(&s).len(), 1);
        // The first move: the engine writes the start again (another time), then the new system,
        // also as a start when no jump line came.
        s.paths.insert(pilot.clone(), vec![visit("J104624", T0 + 1000, Via::Start), visit("Dudreda", T0 + 1000, Via::Start)]);
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Arrive { system, via, .. }] if system == "Dudreda" && via == "other"), "{e:?}");

        // After a restart, the trip file says where each character was.
        let mut r = Recorder::default();
        r.seed(HashMap::from([(pilot.clone(), "Dudreda".to_string())]));
        s.paths.insert(pilot.clone(), vec![visit("Dudreda", T0 + 5000, Via::Start)]);
        assert!(r.observe(&s).iter().all(|e| !matches!(e, Event::Arrive { .. })));

        // After a restart somewhere else: it moved while Vigil was closed (no link).
        s.paths.insert(pilot.clone(), vec![visit("Amarr", T0 + 9000, Via::Start)]);
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Arrive { system, via, .. }] if system == "Amarr" && via == "login"), "{e:?}");
    }

    #[test]
    fn local_waits_for_its_lookup_and_keeps_only_dangerous_names() {
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        let local = Copy::Local { pilots: vec!["Test Pilot Alpha".into(), "Test Pilot Beta".into(), "Test Pilot Gamma".into()] };
        s.copies.push(copied("Test Pilot Alpha", "Jita", T0, local));
        r.observe(&s);
        s.now = T0 + 10_000;
        assert!(r.observe(&s).is_empty(), "lookup not done yet");
        // Gone a minute without a lookup: written with the count only.
        s.now = T0 + 61_000;
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Local { count: 3, dangerous: 0, names, .. }] if names.is_empty()));
    }

    #[test]
    fn a_fight_is_written_when_it_ends() {
        let mut r = Recorder::default();
        let tile = |in_fight: bool, taken: f64, hp: Option<[f64; 3]>| TileNow {
            character: "Test Pilot Alpha".into(),
            system: Some("Jita".into()),
            in_fight,
            combat: Some(CombatState { dps_in: taken / 10.0, taken, hp, ..Default::default() }),
        };
        let mut s = Snapshot { now: T0, tiles: vec![tile(true, 100.0, Some([500.0, 800.0, 900.0]))], ..Default::default() };
        assert!(r.observe(&s).is_empty());
        s.now = T0 + 20_000;
        s.tiles = vec![tile(true, 900.0, Some([0.0, 400.0, 900.0]))];
        assert!(r.observe(&s).is_empty());
        s.now = T0 + 60_000;
        assert!(r.observe(&s).is_empty());
        s.now = T0 + 90_000;
        s.tiles = vec![tile(false, 0.0, None)];
        let e = r.observe(&s);
        let Event::Fight { at, seconds, taken, peak_in, lowest, .. } = &e[0] else { panic!("{e:?}") };
        assert_eq!((*at, *seconds, *taken, *peak_in, *lowest), (T0, 90, 900.0, 90.0, Some([0.0, 400.0, 900.0])));
        // The PC slept mid-fight: the fight is timed to the last snapshot that saw it.
        s.now = T0 + 100_000;
        s.tiles = vec![tile(true, 300.0, None)];
        assert!(r.observe(&s).is_empty());
        s.now = T0 + 140_000;
        assert!(r.observe(&s).is_empty());
        s.now = T0 + 11 * 3_600_000;
        s.tiles = vec![tile(false, 0.0, None)];
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Fight { seconds: 40, .. }]), "{e:?}");
    }

    #[test]
    fn route_events_and_kills_seen_while_there() {
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        s.paths.insert("Test Pilot Alpha".into(), vec![visit("Jita", T0 - 600_000, Via::Gate)]);
        s.tiles = vec![TileNow { character: "Test Pilot Alpha".into(), system: Some("Jita".into()), ..Default::default() }];
        let kill = |id: u64, at: Ms, npc: bool| threat::Kill {
            id,
            time: at,
            victim_ship: Some(587),
            attackers: vec![threat::Attacker { character: Some(91000001), corp: None, alliance: None }],
            npc,
            location: None,
        };
        // Before arriving, an NPC kill, a player kill while there.
        s.kills.insert("Jita".into(), vec![kill(1, T0 - 900_000, false), kill(2, T0 - 60_000, true), kill(3, T0 - 30_000, false)]);
        r.observe(&s);
        s.now = T0 + 2000;
        s.dest = Some("Amarr".into());
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Route { what, .. }] if what == "set"));
        s.dest = None;
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Route { what, dest: Some(d), .. }] if what == "cleared" && d == "Amarr"));

        let mut r = Recorder::default();
        s.dest = None;
        let e = r.observe(&s);
        let kills: Vec<u64> = e.iter().filter_map(|e| if let Event::Kill { id, .. } = e { Some(*id) } else { None }).collect();
        assert_eq!(kills, [3]);
        assert!(e.iter().any(|e| matches!(e, Event::Kill { victim_ship: Some(s), attackers: 1, .. } if s == "Rifter")));
    }

    #[test]
    fn trips_split_after_an_hour_without_a_jump_and_go_on_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("vigil-trips-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let arrive = |at: Ms, system: &str| Event::Arrive {
            at,
            character: "Test Pilot Alpha".into(),
            system: system.into(),
            via: "gate".into(),
            space: "k".into(),
            security: None,
            class: None,
            region: None,
            effect: None,
        };
        let mut j = Journal::open(&dir, T0);
        assert!(j.write(&[arrive(T0, "Jita"), arrive(T0 + 60_000, "Perimeter")]).unwrap());
        assert!(!j.write(&[arrive(T0 + 30 * 60_000, "Urlen")]).unwrap(), "same trip");
        // A restart 20 minutes later: the same trip goes on.
        let mut j = Journal::open(&dir, T0 + 50 * 60_000);
        assert!(!j.write(&[arrive(T0 + 51 * 60_000, "Sirppala")]).unwrap());
        assert_eq!(trip_files(&dir).len(), 1);
        assert_eq!(read(&trip_files(&dir)[0]).len(), 4);
        // An hour after the last jump: a new trip.
        assert!(j.write(&[arrive(T0 + 120 * 60_000, "Jita")]).unwrap());
        assert_eq!(trip_files(&dir).len(), 2);
        // A restart long after: the next event starts a new trip.
        let mut j = Journal::open(&dir, T0 + 300 * 60_000);
        assert!(j.write(&[Event::Route { at: T0 + 300 * 60_000, what: "set".into(), dest: None }]).unwrap());
        assert_eq!(trip_files(&dir).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_names_are_eve_time() {
        assert_eq!(file_stamp(0), "1970-01-01_00-00");
        assert_eq!(file_stamp(threat::iso_time("2026-12-12T21:05:30Z").unwrap()), "2026-12-12_21-05");
        assert_eq!(file_stamp(threat::iso_time("2024-02-29T23:59:00Z").unwrap()), "2024-02-29_23-59");
    }

    #[test]
    fn the_report_puts_each_event_in_its_stay() {
        let arrive = |at: Ms, character: &str, system: &str, via: &str| Event::Arrive {
            at,
            character: character.into(),
            system: system.into(),
            via: via.into(),
            space: "k".into(),
            security: None,
            class: None,
            region: None,
            effect: None,
        };
        let (a, b) = ("Test Pilot Alpha", "Test Pilot Beta");
        let fit = |at: Ms, c: &str| Event::Fit { at, character: c.into(), ship: "Heron".into() };
        let threat = |at: Ms, s: &str| Event::Threat { at, system: s.into(), level: "active".into(), reasons: serde_json::Value::Null };
        let events = vec![
            arrive(T0, a, "Jita", "start"),
            arrive(T0 + 1000, b, "Amarr", "start"),
            fit(T0 + 2000, a),
            threat(T0 + 3000, "Amarr"),
            Event::Route { at: T0 + 4000, what: "set".into(), dest: Some("Perimeter".into()) },
            arrive(T0 + 5000, a, "Perimeter", "gate"),
            fit(T0 + 6000, a),
            fit(T0 + 7000, b),
            threat(T0 + 8000, "Jita"),
        ];
        let r = report("t".into(), &events, false);
        assert_eq!((r.summary.jumps, r.summary.systems, r.summary.characters.len()), (1, 3, 2));
        let stays: Vec<(&str, Option<Ms>, usize)> = r
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Stay(s) => match &s.arrive {
                    Event::Arrive { system, .. } => Some((system.as_str(), s.until, s.events.len())),
                    _ => None,
                },
                Row::Route(_) => None,
            })
            .collect();
        // Jita: Alpha's first fit and the later Jita threat (latest stay there); Amarr: its threat
        // and Beta's fit; Perimeter: Alpha's second fit.
        assert_eq!(stays, [("Jita", Some(T0 + 5000), 2), ("Amarr", None, 2), ("Perimeter", None, 1)]);
        assert!(matches!(&r.rows[2], Row::Route(Event::Route { what, .. }) if what == "set"));
        // The map's paths: each character's moves in order.
        let path = |c: &str| r.paths[c].iter().map(|s| (s.system.as_str(), s.via.as_str())).collect::<Vec<_>>();
        assert_eq!(path(a), [("Jita", "start"), ("Perimeter", "gate")]);
        assert_eq!(path(b), [("Amarr", "start")]);
    }

    #[test]
    fn intel_reports_are_written_once_without_names() {
        use crate::intel_board::{Shown, Spot};
        let shown = |id: u64, at: Ms, system: &str, jumps: u32, clear: bool, quiet: bool| Shown {
            id,
            at,
            channel: "Test Intel North".into(),
            reporter: "Test Scout One".into(),
            text: format!("{system} +3 Test Hostile Red"),
            clear,
            count: (!clear).then_some(3),
            ships: vec![("Loki".into(), 2)],
            tags: vec![],
            spots: vec![Spot { system: system.into(), jumps, character: "Test Pilot Beta".into(), main: false }],
            quiet,
        };
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        // Newest first, as the board sends them; a start-up line is never written.
        s.intel = vec![shown(2, T0 - 1000, "Tama", 2, false, false), shown(1, T0 - 120_000, "Tama", 2, false, true)];
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Intel { character, system, jumps: 2, clear: false, count: Some(3), .. }] if character == "Test Pilot Beta" && system == "Tama"));
        assert!(r.observe(&s).is_empty(), "each report once");
        // Within a minute, not closer: not written; closer: written; a clear: always.
        s.intel.insert(0, shown(3, T0 + 20_000, "Tama", 2, false, false));
        assert!(r.observe(&s).is_empty());
        s.intel.insert(0, shown(4, T0 + 30_000, "Tama", 1, false, false));
        s.intel.insert(0, shown(5, T0 + 40_000, "Tama", 1, true, false));
        let e = r.observe(&s);
        assert!(matches!(&e[..], [Event::Intel { jumps: 1, clear: false, .. }, Event::Intel { clear: true, .. }]));
        // Nothing that could hold a name: no reporter, no text, no channel.
        let line = serde_json::to_string(&e[0]).unwrap();
        assert!(!line.contains("Test Scout") && !line.contains("Hostile Red") && !line.contains("Intel North"), "{line}");
        // On the stay card of the character it was about.
        let arrive = Event::Arrive {
            at: T0 - 60_000,
            character: "Test Pilot Beta".into(),
            system: "Nourvukaiken".into(),
            via: "start".into(),
            space: "k".into(),
            security: None,
            class: None,
            region: None,
            effect: None,
        };
        let report = report("t".into(), &[arrive, e[0].clone()], false);
        assert!(matches!(&report.rows[0], Row::Stay(st) if st.events.len() == 1));
    }

    #[test]
    fn the_trip_in_progress_comes_back_as_paths() {
        let dir = std::env::temp_dir().join(format!("vigil-trip-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pilot = "Test Pilot Alpha".to_string();
        let mut j = Journal::open(&dir, T0);
        let mut r = Recorder::default();
        let mut s = Snapshot { now: T0, ..Default::default() };
        s.paths.insert(pilot.clone(), vec![visit("Jita", T0, Via::Start), visit("Perimeter", T0 + 60_000, Via::Gate), visit("J100001", T0 + 120_000, Via::Other)]);
        j.write(&r.observe(&s)).unwrap();

        let (paths, until) = paths_to_restore(&dir, T0 + 30 * 60_000);
        let got: Vec<(&str, Via)> = paths[&pilot].iter().map(|v| (v.system.as_str(), v.via)).collect();
        assert_eq!(got, [("Jita", Via::Start), ("Perimeter", Via::Gate), ("J100001", Via::Other)]);
        assert_eq!(until, T0 + 120_000 + TRIP_GAP);

        // The restored path is not written again; a move after it is.
        let j2 = Journal::open(&dir, T0 + 30 * 60_000);
        let mut r2 = Recorder::default();
        r2.seed(j2.last_systems());
        r2.seed_visits(j2.arrivals());
        let mut path = paths[&pilot].clone();
        path.push(visit("Amarr", T0 + 30 * 60_000, Via::Login));
        s.paths.insert(pilot.clone(), path);
        let e = r2.observe(&s);
        assert!(matches!(&e[..], [Event::Arrive { system, via, .. }] if system == "Amarr" && via == "login"), "{e:?}");

        // Over an hour later the trip has ended: nothing comes back.
        assert!(paths_to_restore(&dir, T0 + 120_000 + TRIP_GAP).0.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn listing_and_deleting_trips() {
        let dir = std::env::temp_dir().join(format!("vigil-trip-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut j = Journal::open(&dir, T0);
        let route = |at: Ms| Event::Route { at, what: "set".into(), dest: None };
        j.write(&[route(T0)]).unwrap();
        let old = trip_files(&dir)[0].clone();
        // A later trip, still going.
        let mut j = Journal::open(&dir, T0 + 5 * HOUR);
        j.write(&[route(T0 + 5 * HOUR)]).unwrap();
        let now = T0 + 5 * HOUR + 60_000;
        let l = list(&dir, now);
        assert_eq!(l.len(), 2);
        assert!(l[0].current && !l[1].current, "newest first");
        assert!(delete(&dir, &l[0].id, now).is_err(), "not the trip in progress");
        assert!(delete(&dir, "../settings", now).is_err(), "only trips in the folder");
        assert!(open_report(&dir, &l[1].id, now).is_some());
        delete(&dir, &l[1].id, now).unwrap();
        assert!(!old.exists());
        // CLEAR TRIP LOG: every ended trip goes, the one in progress stays.
        let line = serde_json::to_string(&route(T0 - 5 * HOUR)).unwrap();
        std::fs::write(dir.join(format!("{}.jsonl", file_stamp(T0 - 5 * HOUR))), line + "\n").unwrap();
        assert_eq!(list(&dir, now).len(), 2);
        assert_eq!(clear_ended(&dir, now), 1);
        let l = list(&dir, now);
        assert!(l.len() == 1 && l[0].current);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
