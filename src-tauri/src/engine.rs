//! The log loop: tail the logs, run the rules, list the EVE clients, send tile state,
//! callouts and travel paths to the overlay.

use crate::clients::{self, Clients};
use crate::clip::Copies;
use crate::fits::Fits;
use crate::live::Live;
use crate::map::{Map, Space, SystemInfo};
use crate::presence::Presence;
use log_reader::{Spec, TailOptions, Tailer};
use rules::{Colour, Lights, Output, Rules, RulesOptions, TileState, Visit};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

/// The log patterns, built into the app.
const PATTERNS: &str = include_str!("../../data/patterns/vigil_log_patterns.json");

/// How often the logs are read (the spec says 250-500 ms).
pub const POLL: Duration = Duration::from_millis(250);

/// What the overlay receives after every poll.
#[derive(Debug, Serialize)]
pub struct Update {
    pub tiles: Vec<TileState>,
    pub outputs: Vec<Output>,
    /// The character whose client is in front (white tile).
    pub front: Option<String>,
    /// Every EVE client is minimized: the overlay turns invisible and lets all clicks through
    /// (the window itself stays, so Tauri's view of it never goes out of step).
    pub step_aside: bool,
    /// Each tile's path this run (START first), for the travel window. Tracked even while
    /// the window is closed.
    pub paths: BTreeMap<String, Vec<Visit>>,
    /// Map details of every system on those paths, by the name the logs use.
    pub systems: BTreeMap<String, SystemInfo>,
    /// The intel reports to show, when they changed (sent on their own, to the context window).
    #[serde(skip)]
    pub intel: Option<Vec<crate::intel_board::Shown>>,
    /// New intel reports for the voice (milestone 6 step 5).
    #[serde(skip)]
    pub intel_said: Vec<crate::intel_board::Say>,
}

pub struct Engine {
    tailer: Tailer,
    rules: Rules,
    /// Tiles for every character in the logs, not only running clients (demo, tests, and
    /// systems where window tracking is not built yet).
    tiles_from_logs: bool,
    /// Paths of the trip in progress, to put back after a restart (each once the character's
    /// system is known), and when that trip ends (ms).
    restore: BTreeMap<String, Vec<Visit>>,
    restore_until: i64,
    /// Step aside also while neither EVE nor Vigil is in front (settings: "Hide when EVE is
    /// not in front").
    pub hide_unless_front: bool,
    /// Settings › Intel and the main (the log loop keeps them current).
    pub intel_settings: crate::intel_board::IntelSettings,
    intel: crate::intel_board::Board,
}

/// A tile for a running client whose logs have said nothing yet.
fn blank_tile(character: &str) -> TileState {
    TileState {
        character: character.to_owned(),
        character_id: None,
        colour: Colour::Green,
        lights: Lights::default(),
        tackle: None,
        in_fight: false,
        system: None,
        word: None,
        ship: None,
        ship_at: None,
        combat: None,
        hp: None,
        activity: Vec::new(),
    }
}

impl Engine {
    pub fn new(logs_dir: &Path, tiles_from_logs: bool) -> Result<Engine, String> {
        let spec = Spec::from_json(PATTERNS).map_err(|e| e.to_string())?;
        Ok(Engine {
            tailer: Tailer::new(Arc::new(spec), logs_dir, TailOptions::default()),
            rules: Rules::new(RulesOptions::default()),
            tiles_from_logs,
            restore: BTreeMap::new(),
            restore_until: 0,
            hide_unless_front: false,
            intel_settings: Default::default(),
            intel: Default::default(),
        })
    }

    /// The trip in progress after a restart: its paths come back in the travel window.
    pub fn restore_paths(&mut self, paths: BTreeMap<String, Vec<Visit>>, until: i64) {
        self.restore = paths;
        self.restore_until = until;
    }

    /// Characters seen in the logs (the start-up screen lists them).
    pub fn log_characters(&self) -> Vec<String> {
        self.rules.tiles().into_iter().map(|t| t.character).collect()
    }

    /// One poll: read new lines, apply the rules, and return a tile per running client (or
    /// per character in the logs) with what is new.
    /// Each character's full shield, armor and hull and its own tank from its fit, for the
    /// combat estimate.
    pub fn set_fits(&mut self, fits: &Fits) {
        self.rules.set_fit_all(|name| fits.by_character.get(name).map(|f| ([f.shield, f.armor, f.hull], f.tank.as_ref())));
    }

    pub fn step(&mut self, now: SystemTime, clients: &Clients) -> Update {
        // Chat lines from people (intel candidates) wait until the characters' places are known.
        let mut chat = Vec::new();
        for event in self.tailer.poll(now) {
            self.rules.feed(&event);
            if event.kind == log_reader::Kind::Chat && event.line.sender.as_deref() != Some("EVE System") {
                chat.push(event);
            }
        }
        self.rules.tick(now);
        if !self.restore.is_empty() {
            let ms = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            if ms >= self.restore_until {
                self.restore.clear();
            } else {
                let rules = &mut self.rules;
                self.restore.retain(|character, path| !rules.restore_path(character, path));
            }
        }
        let tiles = if self.tiles_from_logs {
            self.rules.tiles()
        } else {
            clients.characters().iter().map(|c| self.rules.tile(c).unwrap_or_else(|| blank_tile(c))).collect()
        };
        let paths: BTreeMap<String, Vec<Visit>> =
            tiles.iter().map(|t| (t.character.clone(), self.rules.path(&t.character))).collect();
        let now_ms = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let positions: Vec<(String, String)> = tiles.iter().filter_map(|t| Some((t.character.clone(), t.system.clone()?))).collect();
        let s = &self.intel_settings;
        let mut changed = self.intel.refresh(&positions, s, now_ms);
        if !chat.is_empty() && !s.channels.is_empty() {
            for e in &chat {
                self.intel.feed(e, s, now_ms);
            }
            changed |= self.intel.refresh(&positions, s, now_ms);
        }
        let intel = changed.then(|| self.intel.shown().to_vec());
        let intel_said = self.intel.take_said();
        let map = Map::get();
        let systems = paths
            .values()
            .flatten()
            .filter_map(|v| map.system(&v.system).map(|info| (v.system.clone(), info.clone())))
            .collect();
        Update {
            paths,
            systems,
            tiles,
            outputs: self.rules.drain_outputs(),
            front: clients.front.clone(),
            step_aside: !self.tiles_from_logs && (clients.all_minimized() || (self.hide_unless_front && clients.eve_in_back())),
            intel,
            intel_said,
        }
    }
}

/// How far back the intel channel picker looks for chat logs.
const CHANNELS_SINCE: Duration = Duration::from_secs(30 * 24 * 3600);

/// The chat channels in EVE's Chatlogs folder (settings › Intel), from the file names only
/// (never their contents): channels with a log written in the last 30 days, Local left out
/// (it is not an intel channel). Sorted, each once.
pub fn chat_channels(logs_dir: &Path, now: SystemTime) -> Vec<String> {
    let Ok(spec) = Spec::from_json(PATTERNS) else { return Vec::new() };
    let format = spec.format(log_reader::Kind::Chat);
    let Ok(entries) = std::fs::read_dir(logs_dir.join(&format.folder)) else { return Vec::new() };
    let mut names = std::collections::BTreeSet::new();
    for entry in entries.flatten() {
        let recent = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).map_or(true, |age| age <= CHANNELS_SINCE));
        let Some(name) = entry.file_name().to_str().and_then(|f| format.parse_file_name(f)) else { continue };
        if let Some(channel) = name.channel.filter(|c| recent && !c.eq_ignore_ascii_case("local")) {
            names.insert(channel);
        }
    }
    names.into_iter().collect()
}

/// The ships the logs name, with when, for the fit check: not for characters whose ship ESI
/// knows (signed in; ESI decides their fit).
fn log_ships<'a>(tiles: &'a [TileState], esi: &BTreeSet<u64>) -> Vec<(&'a str, &'a str, i64)> {
    tiles
        .iter()
        .filter(|t| !t.character_id.as_deref().and_then(|id| id.parse::<u64>().ok()).is_some_and(|id| esi.contains(&id)))
        .filter_map(|t| Some((t.character.as_str(), t.ship.as_deref()?, t.ship_at?)))
        .collect()
}

/// Runs the loop on its own thread for the life of the app. Tells `live` which J-space
/// systems are on a path (their zKillboard kills are asked for), and `copies` where each
/// character is (a copy records its system).
/// A character's fit is dropped when the logs name another ship after the fit was copied; for a
/// signed-in character whose ship ESI knows, ESI decides instead (main.rs).
pub fn run(
    mut engine: Engine,
    app: AppHandle,
    live: Arc<Mutex<Live>>,
    copies: Arc<Mutex<Copies>>,
    fits: Arc<Mutex<Fits>>,
    presence: Arc<Mutex<Presence>>,
    trip: Arc<Mutex<crate::trip::Feed>>,
) {
    std::thread::Builder::new()
        .name("vigil-logs".into())
        .spawn(move || loop {
            if let Ok(s) = app.state::<crate::AppState>().settings.lock() {
                engine.hide_unless_front = s.hide_unless_front;
                engine.intel_settings = crate::intel_board::IntelSettings::of(&s);
            }
            if let Ok(fits) = fits.lock() {
                engine.set_fits(&fits);
            }
            let update = engine.step(SystemTime::now(), &clients::snapshot());
            if let Ok(mut live) = live.lock() {
                live.want(update.systems.values().filter(|s| s.space == Space::J).map(|s| s.id));
                // Where the characters are now: their threat level.
                let map = Map::get();
                live.want_here(update.tiles.iter().filter_map(|t| map.system(t.system.as_deref()?).map(|s| s.id)));
            }
            if let Ok(mut feed) = trip.lock() {
                feed.paths = update.paths.clone();
                feed.tiles = update
                    .tiles
                    .iter()
                    .map(|t| crate::trip::TileNow {
                        character: t.character.clone(),
                        system: t.system.clone(),
                        in_fight: t.in_fight,
                        combat: t.combat.clone(),
                    })
                    .collect();
            }
            // Signed-in characters whose ship ESI knows: ESI decides their fit (main.rs).
            let mut esi_ships = BTreeSet::new();
            if let Ok(mut presence) = presence.lock() {
                presence.set_tiles(update.tiles.iter().filter_map(|t| t.character_id.as_deref()?.parse().ok()));
                esi_ships.extend(presence.ships().into_iter().map(|(id, _)| id));
            }
            if let Ok(mut copies) = copies.lock() {
                copies.set_positions(update.tiles.iter().filter_map(|t| Some((t.character.clone(), t.system.clone()?))));
            }
            if let Ok(mut fits) = fits.lock() {
                if fits.check_ships(log_ships(&update.tiles, &esi_ships)) {
                    let _ = app.emit_to("overlay", "vigil-fits", &fits.by_character);
                }
            }
            // The External Mapper, zKillboard and website windows step aside with the overlay (they are not
            // drawn by Vigil's pages, so the Rust side hides them).
            {
                let state = app.state::<crate::AppState>();
                if state.aside.swap(update.step_aside, std::sync::atomic::Ordering::SeqCst) != update.step_aside {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        crate::mapper::sync(&handle);
                        crate::zkill::sync(&handle);
                        crate::websites::sync(&handle);
                    });
                }
            }
            // Intel for the voice; quiet while the overlay steps aside, like every callout.
            if !update.step_aside && !update.intel_said.is_empty() {
                if let Ok(asks) = app.state::<crate::AppState>().voice.lock() {
                    for s in &update.intel_said {
                        let _ = asks.send(crate::voice::Ask::Intel { clear: s.clear, jumps: s.jumps, main: s.main });
                    }
                }
            }
            if let Some(intel) = &update.intel {
                if let Ok(mut now) = app.state::<crate::AppState>().intel.lock() {
                    *now = intel.clone();
                }
                for window in ["context", "travel", "overlay"] {
                    let _ = app.emit_to(window, "vigil-intel", intel);
                }
            }
            let _ = app.emit_to("overlay", "vigil-update", &update);
            let _ = app.emit_to("travel", "vigil-update", &update);
            let _ = app.emit_to("context", "vigil-update", &update);
            std::thread::sleep(POLL);
        })
        .expect("start the log thread");
}
#[cfg(test)]
mod tests {
    #[test]
    fn the_logs_ship_counts_only_when_esi_does_not_know_it() {
        let tile = |name: &str, id: &str, ship: Option<&str>| super::TileState {
            character_id: Some(id.to_owned()),
            ship: ship.map(str::to_owned),
            ship_at: ship.map(|_| 5),
            ..super::blank_tile(name)
        };
        let tiles = [
            tile("Test Pilot Alpha", "90000001", Some("Capsule")),
            tile("Test Pilot Bravo", "90000002", Some("Capsule")),
            tile("Test Pilot Charlie", "90000003", None),
        ];
        let signed_in = std::collections::BTreeSet::from([90000002u64]);
        assert_eq!(super::log_ships(&tiles, &signed_in), [("Test Pilot Alpha", "Capsule", 5)], "Bravo: ESI decides");
    }

    #[test]
    fn chat_channels_come_from_recent_file_names() {
        let dir = std::env::temp_dir().join(format!("vigil-channels-{}", std::process::id()));
        let chat = dir.join("Chatlogs");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&chat).unwrap();
        // Invented channels; the files are empty: only names are read.
        for f in [
            "Test Intel North_20261201_120000_90000001.txt",
            "Test Intel North_20261202_120000_90000002.txt",
            "Test Fleet Chat_20261201_120000.txt",
            "Local_20261201_120000_90000001.txt",
            "not a chat log.txt",
            "Test Old Channel_20261001_120000_90000001.txt",
        ] {
            std::fs::write(chat.join(f), b"").unwrap();
        }
        let old = std::fs::File::options().write(true).open(chat.join("Test Old Channel_20261001_120000_90000001.txt")).unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(40 * 24 * 3600)).unwrap();
        drop(old);
        assert_eq!(super::chat_channels(&dir, SystemTime::now()), ["Test Fleet Chat", "Test Intel North"]);
        assert!(super::chat_channels(&dir.join("missing"), SystemTime::now()).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    use std::path::PathBuf;

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    #[test]
    fn built_in_patterns_are_the_repo_file() {
        let file = std::fs::read_to_string(repo().join("data/patterns/vigil_log_patterns.json")).unwrap();
        assert_eq!(PATTERNS, file);
        assert!(Spec::from_json(PATTERNS).is_ok());
    }

    #[test]
    fn first_step_reads_the_fixture_logs_as_backlog() {
        let dir = std::env::temp_dir().join(format!("vigil-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["Gamelogs", "Chatlogs"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            for entry in std::fs::read_dir(repo().join("data/fixtures").join(sub)).unwrap() {
                let entry = entry.unwrap();
                std::fs::copy(entry.path(), dir.join(sub).join(entry.file_name())).unwrap();
            }
        }
        // 2026-12-01 19:00 UTC: an hour after the fixture sessions start.
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_151_600);
        let mut engine = Engine::new(&dir, true).unwrap();
        let update = engine.step(now, &Clients::default());
        let names: Vec<&str> = update.tiles.iter().map(|t| t.character.as_str()).collect();
        assert_eq!(names, ["Test Pilot Alpha", "Test Pilot Bravo"]);
        assert!(update.outputs.is_empty(), "backlog says nothing");
        assert!(engine.step(now + POLL, &Clients::default()).outputs.is_empty());
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tiles_follow_running_clients() {
        use crate::clients::{Client, WindowMode};
        let dir = std::env::temp_dir().join(format!("vigil-engine-clients-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["Gamelogs", "Chatlogs"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            for entry in std::fs::read_dir(repo().join("data/fixtures").join(sub)).unwrap() {
                let entry = entry.unwrap();
                std::fs::copy(entry.path(), dir.join(sub).join(entry.file_name())).unwrap();
            }
        }
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_151_600);
        let client = |name: Option<&str>| Client { character: name.map(Into::into), mode: WindowMode::Windowed, hwnd: 0 };
        let clients = Clients {
            // Alpha has logs; Charlie is logged in but has no logs yet; one client is at
            // character selection. Bravo has logs but no client: no tile.
            list: vec![client(Some("Test Pilot Charlie")), client(None), client(Some("Test Pilot Alpha"))],
            front: Some("Test Pilot Alpha".into()),
            ours_in_front: true,
        };
        let mut engine = Engine::new(&dir, false).unwrap();
        let update = engine.step(now, &clients);
        let names: Vec<&str> = update.tiles.iter().map(|t| t.character.as_str()).collect();
        assert_eq!(names, ["Test Pilot Alpha", "Test Pilot Charlie"]);
        assert_eq!(update.tiles[0].system.as_deref(), Some("Perimeter"));
        // The backlog gives where Alpha is now: START. Charlie's system is not known yet.
        let alpha: Vec<(&str, rules::Via)> = update.paths["Test Pilot Alpha"].iter().map(|v| (v.system.as_str(), v.via)).collect();
        assert_eq!(alpha, [("Perimeter", rules::Via::Start)]);
        assert!(update.paths["Test Pilot Charlie"].is_empty());
        assert_eq!(update.systems["Perimeter"].region, "The Forge");
        assert_eq!(update.tiles[1], blank_tile("Test Pilot Charlie"));
        assert_eq!(update.front.as_deref(), Some("Test Pilot Alpha"));
        assert!(!update.step_aside);
        let minimized = Clients {
            list: clients.list.iter().map(|c| Client { mode: WindowMode::Minimized, ..c.clone() }).collect(),
            front: None,
            ours_in_front: false,
        };
        assert!(engine.step(now, &minimized).step_aside, "every client minimized");
        // "Hide when EVE is not in front": another program in front.
        let behind = Clients { ours_in_front: false, ..clients.clone() };
        assert!(!engine.step(now, &behind).step_aside, "off: stays");
        engine.hide_unless_front = true;
        assert!(engine.step(now, &behind).step_aside, "on: steps aside");
        assert!(!engine.step(now, &clients).step_aside, "EVE in front again");
        assert_eq!(engine.log_characters(), ["Test Pilot Alpha", "Test Pilot Bravo"]);
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_logs_folder_gives_no_tiles() {
        let mut engine = Engine::new(Path::new("Z:/no/such/folder"), true).unwrap();
        assert!(engine.step(SystemTime::now(), &Clients::default()).tiles.is_empty());
    }
}
