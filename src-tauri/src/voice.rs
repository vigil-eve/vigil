//! Voice: the recorded voice pack and the speech queue (docs/design/VOICE.md).
//!
//! Vigil only plays recordings (CLAUDE.md rule 8). The pack is a folder with one folder per
//! voice, each holding a `manifest.json` and the clips it lists (data/voice, AGPL-3.0 like the
//! code). Events come from the signals the overlay already gets (callouts, tile words,
//! fit words): the main character's event plays its clip alone, an alt's plays "Alt" + the
//! clip, if that clip's switch is on for that side. The same clip from several alts within
//! 2 s plays once. Urgent clips cut off a clip that is not urgent; the others wait their turn.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

/// The voices Vigil ships: folder name and the name shown in settings.
pub const VOICES: [(&str, &str); 2] = [("artaius", "ARTAIUS"), ("odette", "ODETTE")];
/// The clip said before an alt's alert ("Alt").
pub const PREFIX: &str = "alt";
/// Alts saying the same clip within this long of the first one: said once.
pub const MERGE_MS: u64 = 2000;
/// The clip the ▶ next to a voice plays.
pub const SAMPLE: &str = "under_attack";
/// Clips that cut off a clip that is not urgent (combat). The others wait in the queue.
pub const URGENT: [&str; 8] =
    ["under_attack", "warp_scramble", "warp_disruption", "tackled", "ecm_jam", "neuted", "warp_bubble", "decloak"];

/// Each clip's switches by default: MAIN, ALTS (SETTINGS.md section 3; the intel clips:
/// owner 2026-12-13, Hostiles on for alts too, Clear not).
pub const DEFAULTS: [(&str, bool, bool); 23] = [
    ("under_attack", true, true),
    ("warp_scramble", true, true),
    ("warp_disruption", true, true),
    ("tackled", true, true),
    ("ecm_jam", true, true),
    ("neuted", true, true),
    ("warp_bubble", true, true),
    ("decloak", true, true),
    ("hold_full", false, false),
    ("jumped", true, false),
    ("new_system", true, false),
    ("undocked", true, false),
    ("docking", true, false),
    ("dock_denied", true, true),
    ("in_warp", true, false),
    ("regrouping", true, false),
    ("stopped", true, false),
    ("out_of_ammo", true, true),
    ("fleet_boss", true, false),
    ("update_fit", true, true),
    ("fit_updated", true, false),
    ("intel_hostiles", true, true),
    ("intel_clear", true, false),
];

/// Intel clips (milestone 6): the alert, then where ("In your system", "Two jumps").
pub const INTEL_HOSTILES: &str = "intel_hostiles";
pub const INTEL_CLEAR: &str = "intel_clear";

/// The part clip for a distance: "here" (0 jumps) or "jumps_N".
pub fn distance_clip(jumps: u32) -> String {
    if jumps == 0 { "here".to_owned() } else { format!("jumps_{jumps}") }
}

/// A clip's switch for the main or the alts when the pilot has not set it. A clip added to
/// the pack later: on for the main, off for alts.
pub fn default_switch(clip: &str, alts: bool) -> bool {
    match DEFAULTS.iter().find(|(id, ..)| *id == clip) {
        Some((_, main, alt)) => if alts { *alt } else { *main },
        None => !alts,
    }
}

/// The settings' switch for a clip, or its default.
pub fn switch(s: &Settings, clip: &str, alts: bool) -> bool {
    let map = if alts { &s.voice_alts } else { &s.voice_main };
    map.get(clip).copied().unwrap_or_else(|| default_switch(clip, alts))
}

// ---- the pack ------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    clips: Vec<ManifestClip>,
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestClip {
    id: String,
    file: String,
    text: String,
    /// "alert"; "prefix" ("Alt") or "part" (pieces that follow an alert: "In your system",
    /// "Two jumps"), which get no row in settings.
    #[serde(default)]
    kind: String,
}

/// An alert clip as the settings window lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClipView {
    pub id: String,
    pub text: String,
}

#[derive(Debug)]
pub struct Voice {
    dir: PathBuf,
    clips: Vec<ManifestClip>,
}

impl Voice {
    fn file(&self, id: &str) -> Option<PathBuf> {
        self.clips.iter().find(|c| c.id == id).map(|c| self.dir.join(&c.file))
    }

    /// The alert clips, in manifest order (the prefix and the parts are not alerts).
    pub fn alerts(&self) -> Vec<ClipView> {
        self.clips
            .iter()
            .filter(|c| c.kind != "prefix" && c.kind != "part")
            .map(|c| ClipView { id: c.id.clone(), text: c.text.clone() })
            .collect()
    }
}

/// The voices found, and what is missing (empty = the pack is complete).
#[derive(Debug, Default)]
pub struct Pack {
    pub voices: BTreeMap<String, Voice>,
    pub missing: Vec<String>,
}

impl Pack {
    /// Reads every voice's manifest from `dir` and checks that each file it lists is there.
    /// A voice with a problem is left out and named in `missing`.
    pub fn load(dir: Option<&Path>) -> Pack {
        let mut pack = Pack::default();
        let Some(dir) = dir else {
            pack.missing.push("no voice folder set".into());
            return pack;
        };
        if !dir.is_dir() {
            pack.missing.push(format!("{} not found", dir.display()));
            return pack;
        }
        for (id, name) in VOICES {
            let folder = dir.join(id);
            let manifest = std::fs::read_to_string(folder.join("manifest.json")).ok().and_then(|s| serde_json::from_str::<Manifest>(&s).ok());
            let Some(manifest) = manifest else {
                pack.missing.push(if folder.is_dir() { format!("{name}: no readable manifest.json") } else { format!("{name}: folder missing") });
                continue;
            };
            let absent: Vec<&str> = manifest.clips.iter().filter(|c| !folder.join(&c.file).is_file()).map(|c| c.id.as_str()).collect();
            if !absent.is_empty() {
                pack.missing.push(format!("{name}: missing {}", absent.join(", ")));
                continue;
            }
            if !manifest.clips.iter().any(|c| c.id == PREFIX) {
                pack.missing.push(format!("{name}: no \"{PREFIX}\" clip"));
                continue;
            }
            pack.voices.insert(id.to_owned(), Voice { dir: folder, clips: manifest.clips });
        }
        pack
    }
}

/// The clips in the repository.
fn repo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("data").join("voice")
}

/// Where the pack is. Installed: the `voice` folder bundled with the app (its resources). A
/// debug build reads the repository's `data/voice`, or the folder in `VIGIL_VOICE_DIR` (the
/// environment, else the repository's `.env`), to hear new recordings before they go in.
pub fn pack_dir(resources: Option<PathBuf>) -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return resources.map(|r| r.join("voice"));
    }
    let from_env = std::env::var_os("VIGIL_VOICE_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    let from_file = || {
        let env = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".env");
        std::fs::read_to_string(env).ok().and_then(|t| env_value(&t, "VIGIL_VOICE_DIR")).map(PathBuf::from)
    };
    Some(from_env.or_else(from_file).unwrap_or_else(repo_dir))
}

/// `KEY=value` from a `.env` file's text (quotes around the value are dropped).
fn env_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        let v = v.trim().trim_matches('"').trim_matches('\'');
        (k.trim() == key && !v.is_empty()).then(|| v.to_owned())
    })
}

// ---- the queue -----------------------------------------------------------------------------

/// How a clip sounds: volume (0-1), ear ("left", "both", "right"), output (`None` = the
/// system default).
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub volume: f64,
    pub ear: String,
    pub device: Option<String>,
}

impl Sound {
    pub fn of(s: &Settings) -> Sound {
        Sound { volume: s.volume.clamp(0.0, 1.0), ear: s.ear.clone(), device: s.audio_device.clone() }
    }
}

/// Plays one queue item: its files back to back.
pub trait Player {
    fn start(&mut self, files: &[PathBuf], sound: &Sound);
    /// Cuts off what is playing.
    fn stop(&mut self);
    fn busy(&self) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    files: Vec<PathBuf>,
    urgent: bool,
    /// The callout it says ("jumped"), for merging; `None` for a ▶ preview.
    key: Option<String>,
}

pub struct Speaker<P: Player> {
    pub player: P,
    queue: VecDeque<Item>,
    /// What plays now is urgent (only kept while the player is busy).
    playing_urgent: bool,
    /// Each callout's last trigger that was said: when (ms) and whether by the main. Later
    /// triggers of the same callout within `MERGE_MS` merge into it.
    said: HashMap<String, (u64, bool)>,
}

impl<P: Player> Speaker<P> {
    pub fn new(player: P) -> Self {
        Speaker { player, queue: VecDeque::new(), playing_urgent: false, said: HashMap::new() }
    }

    /// An event's clip for the main (`main`) or an alt, at `now` (ms). Says nothing while
    /// sound is muted, the clip's switch for that side is off, the chosen voice is missing, or
    /// the same clip was said less than 2 s ago, by the main or an alt (a fleet moving together
    /// is said once; owner, 2026-12-20). When the main joins an alt's clip that is still
    /// waiting in the queue, it is said the main's way ("Jumped", not "Alt, jumped"). True if
    /// queued (or the waiting one became the main's).
    pub fn say(&mut self, pack: &Pack, s: &Settings, now: u64, clip: &str, main: bool) -> bool {
        self.say_parts(pack, s, now, &[clip], main, URGENT.contains(&clip), true)
    }

    /// An intel report (milestone 6): "Hostiles" or "Clear", then where ("In your system",
    /// "Two jumps"); "Alt" first for an alt. Urgent only for hostiles at 0-1 jump.
    pub fn say_intel(&mut self, pack: &Pack, s: &Settings, now: u64, clear: bool, jumps: u32, main: bool) -> bool {
        let clip = if clear { INTEL_CLEAR } else { INTEL_HOSTILES };
        let place = distance_clip(jumps);
        self.say_parts(pack, s, now, &[clip, &place], main, !clear && jumps <= 1, false)
    }

    /// Clips back to back as one queue item; the first one's switch decides. An alt's item
    /// starts with "Alt", and the same item from several alts within 2 s is said once. With
    /// `merge_main`, the main merges too: within 2 s of the same item, by the main or an alt,
    /// it is said once. (Intel reports don't: the board already says each report once.)
    #[allow(clippy::too_many_arguments)]
    fn say_parts(&mut self, pack: &Pack, s: &Settings, now: u64, clips: &[&str], main: bool, urgent: bool, merge_main: bool) -> bool {
        let Some(&clip) = clips.first() else { return false };
        if !s.voice || !switch(s, clip, !main) {
            return false;
        }
        let Some(voice) = pack.voices.get(&s.voice_name) else { return false };
        let Some(mut files) = clips.iter().map(|c| voice.file(c)).collect::<Option<Vec<_>>>() else { return false };
        let key = clips.join("+");
        if merge_main || !main {
            let recent = self.said.get(&key).copied().filter(|&(at, _)| now >= at && now - at < MERGE_MS);
            if let Some((at, said_by_main)) = recent {
                if !main || said_by_main {
                    return false;
                }
                // The main joins an alt's: if that one still waits, it becomes the main's.
                let Some(waiting) = self.queue.iter_mut().find(|i| i.key.as_deref() == Some(key.as_str())) else { return false };
                waiting.files = files;
                self.said.insert(key, (at, true));
                return true;
            }
            self.said.insert(key.clone(), (now, main));
        }
        if !main {
            let Some(prefix) = voice.file(PREFIX) else { return false };
            files.insert(0, prefix);
        }
        self.push(Item { files, urgent, key: Some(key) }, &Sound::of(s));
        true
    }

    /// A ▶ button: the clip in `voice` at once, cutting off what plays. Muted = nothing.
    pub fn preview(&mut self, pack: &Pack, s: &Settings, voice: &str, clip: &str) -> bool {
        if !s.voice {
            return false;
        }
        let Some(file) = pack.voices.get(voice).and_then(|v| v.file(clip)) else { return false };
        self.player.stop();
        self.queue.push_front(Item { files: vec![file], urgent: true, key: None });
        self.next(&Sound::of(s));
        true
    }

    fn push(&mut self, item: Item, sound: &Sound) {
        if item.urgent {
            if self.player.busy() && !self.playing_urgent {
                self.player.stop();
            }
            // After the urgent ones already waiting, before the rest.
            let at = self.queue.iter().position(|i| !i.urgent).unwrap_or(self.queue.len());
            self.queue.insert(at, item);
        } else {
            self.queue.push_back(item);
        }
        self.next(sound);
    }

    /// Starts the next item once the player is free (called often).
    pub fn next(&mut self, sound: &Sound) {
        if self.player.busy() {
            return;
        }
        self.playing_urgent = false;
        if let Some(item) = self.queue.pop_front() {
            self.playing_urgent = item.urgent;
            self.player.start(&item.files, sound);
        }
    }

    /// Drops what waits and cuts off what plays (muted).
    pub fn hush(&mut self) {
        self.queue.clear();
        self.player.stop();
    }
}

// ---- playing through the speakers (rodio) --------------------------------------------------

/// The audio outputs' names, for the settings window.
pub fn devices() -> Vec<String> {
    use rodio::cpal::traits::HostTrait;
    use rodio::DeviceTrait;
    let Ok(list) = rodio::cpal::default_host().output_devices() else { return Vec::new() };
    let mut names: Vec<String> = list.filter_map(|d| d.description().ok().map(|x| x.name().to_owned())).collect();
    names.sort();
    names.dedup();
    names
}

#[derive(Default)]
struct Speakers {
    /// The output open now, and the device asked for when it was opened.
    sink: Option<(Option<String>, rodio::MixerDeviceSink)>,
    player: Option<rodio::Player>,
}

impl Speakers {
    fn open(device: Option<&str>) -> Option<rodio::MixerDeviceSink> {
        use rodio::cpal::traits::HostTrait;
        use rodio::DeviceTrait;
        let named = device.and_then(|name| {
            rodio::cpal::default_host().output_devices().ok()?.find(|d| d.description().is_ok_and(|x| x.name() == name))
        });
        let sink = match named {
            Some(d) => rodio::DeviceSinkBuilder::from_device(d).and_then(|b| b.open_stream()),
            None => rodio::DeviceSinkBuilder::open_default_sink(),
        };
        match sink {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                Some(sink)
            }
            Err(_e) => {
                #[cfg(debug_assertions)]
                eprintln!("vigil: no sound output: {_e}");
                None
            }
        }
    }
}

impl Player for Speakers {
    fn start(&mut self, files: &[PathBuf], sound: &Sound) {
        if self.sink.as_ref().is_none_or(|(d, _)| *d != sound.device) {
            self.player = None;
            self.sink = Self::open(sound.device.as_deref()).map(|s| (sound.device.clone(), s));
        }
        let Some((_, sink)) = &self.sink else { return };
        let channels = sink.config().channel_count().get() as usize;
        let (left, right) = match sound.ear.as_str() {
            "left" => (1.0, 0.0),
            "right" => (0.0, 1.0),
            _ => (1.0, 1.0),
        };
        // Channel 0 is left, 1 right; any others (surround) get the clip as "both" would.
        let volumes: Vec<rodio::Float> =
            (0..channels.max(1)).map(|c| if channels < 2 { 1.0 } else if c == 0 { left } else if c == 1 { right } else { 0.0 }).collect();
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_volume(sound.volume as rodio::Float);
        for file in files {
            match std::fs::File::open(file).map_err(|e| e.to_string()).and_then(|f| rodio::Decoder::try_from(f).map_err(|e| e.to_string())) {
                Ok(clip) => player.append(rodio::source::ChannelVolume::new(clip, volumes.clone())),
                Err(_e) => {
                    #[cfg(debug_assertions)]
                    eprintln!("vigil: cannot play {}: {_e}", file.display());
                }
            }
        }
        self.player = Some(player);
    }

    fn stop(&mut self) {
        if let Some(p) = self.player.take() {
            p.stop();
        }
    }

    fn busy(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.empty())
    }
}

/// What the voice thread is asked to do.
pub enum Ask {
    Say { clip: String, main: bool },
    /// An intel report: hostile or clear, how far, about the main or an alt.
    Intel { clear: bool, jumps: u32, main: bool },
    Preview { voice: String, clip: String },
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Runs the speech queue on its own thread (the sound output is opened at the first clip).
pub fn run(app: AppHandle, pack: Arc<Pack>, asks: Receiver<Ask>) {
    std::thread::Builder::new()
        .name("vigil-voice".into())
        .spawn(move || {
            let mut speaker = Speaker::new(Speakers::default());
            loop {
                let mut batch = match asks.recv_timeout(Duration::from_millis(40)) {
                    Ok(ask) => vec![ask],
                    Err(RecvTimeoutError::Timeout) => Vec::new(),
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // Everything that arrived together (one poll of the logs), the main's first, so
                // a fleet moving together is said the main's way.
                batch.extend(asks.try_iter());
                main_first(&mut batch);
                let Some(s) = app.state::<crate::AppState>().settings.lock().ok().map(|s| s.clone()) else { continue };
                if !s.voice {
                    speaker.hush();
                    continue;
                }
                for ask in batch {
                    match ask {
                        Ask::Say { clip, main } => {
                            speaker.say(&pack, &s, now_ms(), &clip, main);
                        }
                        Ask::Intel { clear, jumps, main } => {
                            speaker.say_intel(&pack, &s, now_ms(), clear, jumps, main);
                        }
                        Ask::Preview { voice, clip } => {
                            speaker.preview(&pack, &s, &voice, &clip);
                        }
                    }
                }
                speaker.next(&Sound::of(&s));
            }
        })
        .expect("start the voice thread");
}

/// The main's callouts first; the rest keep their order.
fn main_first(batch: &mut [Ask]) {
    batch.sort_by_key(|a| !matches!(a, Ask::Say { main: true, .. }));
}

pub type Asks = Sender<Ask>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Records what it was asked to play; busy until `free()`.
    #[derive(Default)]
    struct Fake {
        played: Vec<Vec<String>>,
        cut: usize,
        busy: bool,
    }

    impl Player for Fake {
        fn start(&mut self, files: &[PathBuf], _: &Sound) {
            self.played.push(files.iter().map(|f| f.file_stem().unwrap().to_string_lossy().into_owned()).collect());
            self.busy = true;
        }
        fn stop(&mut self) {
            if self.busy {
                self.cut += 1;
            }
            self.busy = false;
        }
        fn busy(&self) -> bool {
            self.busy
        }
    }

    impl Speaker<Fake> {
        /// The clip playing ends.
        fn free(&mut self, s: &Settings) {
            self.player.busy = false;
            self.next(&Sound::of(s));
        }
        fn played(&self) -> Vec<String> {
            self.player.played.iter().map(|p| p.join("+")).collect()
        }
    }

    /// An invented pack in a temporary folder (dummy bytes, not audio).
    fn pack(name: &str, voices: &[&str]) -> (PathBuf, Pack) {
        let dir = std::env::temp_dir().join(format!("vigil-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut clips = vec![serde_json::json!({ "id": PREFIX, "file": "alt.mp3", "text": "Alt", "kind": "prefix" })];
        for (id, ..) in DEFAULTS {
            clips.push(serde_json::json!({ "id": id, "file": format!("{id}.mp3"), "text": id, "kind": "alert" }));
        }
        clips.push(serde_json::json!({ "id": "here", "file": "here.mp3", "text": "In your system", "kind": "part" }));
        for n in 1..=10 {
            clips.push(serde_json::json!({ "id": format!("jumps_{n}"), "file": format!("jumps_{n}.mp3"), "text": format!("{n} jumps"), "kind": "part" }));
        }
        for v in voices {
            let folder = dir.join(v);
            std::fs::create_dir_all(&folder).unwrap();
            for c in &clips {
                std::fs::write(folder.join(c["file"].as_str().unwrap()), b"not audio").unwrap();
            }
            std::fs::write(folder.join("manifest.json"), serde_json::json!({ "voice": v, "clips": clips }).to_string()).unwrap();
        }
        let pack = Pack::load(Some(&dir));
        (dir, pack)
    }

    #[test]
    fn main_plays_the_clip_alone_and_an_alt_says_alt_first() {
        let (dir, pack) = pack("sides", &["artaius", "odette"]);
        assert!(pack.missing.is_empty(), "{:?}", pack.missing);
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        assert!(sp.say(&pack, &s, 0, "jumped", true));
        sp.free(&s);
        assert!(sp.say(&pack, &s, 10_000, "warp_scramble", false));
        assert_eq!(sp.played(), ["jumped", "alt+warp_scramble"]);
        assert_eq!(sp.player.cut, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_switch_turned_off_says_nothing_for_that_side() {
        let (dir, pack) = pack("switch", &["artaius", "odette"]);
        let mut s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        // Defaults: Jumped on for the main, off for alts; Hold full off for both.
        assert!(!sp.say(&pack, &s, 0, "jumped", false));
        assert!(!sp.say(&pack, &s, 0, "hold_full", true));
        s.voice_main.insert("neuted".into(), false);
        assert!(!sp.say(&pack, &s, 0, "neuted", true), "main off");
        assert!(sp.say(&pack, &s, 0, "neuted", false), "alts still on");
        assert_eq!(sp.played(), ["alt+neuted"]);
        // Muted: nothing at all, ▶ included.
        s.voice = false;
        assert!(!sp.say(&pack, &s, 9_000, "under_attack", true));
        assert!(!sp.preview(&pack, &s, "odette", SAMPLE));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_same_clip_within_2_s_is_said_once_main_or_alt() {
        let (dir, pack) = pack("merge", &["artaius", "odette"]);
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        // Three alts scrammed within 2 s of the first: once.
        assert!(sp.say(&pack, &s, 1_000, "warp_scramble", false));
        assert!(!sp.say(&pack, &s, 1_400, "warp_scramble", false));
        assert!(!sp.say(&pack, &s, 2_900, "warp_scramble", false));
        sp.free(&s);
        assert_eq!(sp.played(), ["alt+warp_scramble"]);
        // 2.5 s apart: twice.
        assert!(sp.say(&pack, &s, 10_000, "ecm_jam", false));
        sp.free(&s);
        assert!(sp.say(&pack, &s, 12_500, "ecm_jam", false));
        sp.free(&s);
        assert_eq!(&sp.played()[1..], ["alt+ecm_jam", "alt+ecm_jam"]);
        // The main and two alts neuted together (the main's first, as the voice thread sorts
        // them): once, the main's way.
        assert!(sp.say(&pack, &s, 20_000, "neuted", true));
        assert!(!sp.say(&pack, &s, 20_000, "neuted", false));
        assert!(!sp.say(&pack, &s, 21_500, "neuted", false));
        sp.free(&s);
        assert_eq!(&sp.played()[3..], ["neuted"]);
        // The main again within 2 s: still once.
        assert!(!sp.say(&pack, &s, 21_000, "neuted", true));
        // After 2 s: said again.
        assert!(sp.say(&pack, &s, 22_500, "neuted", false));
        sp.free(&s);
        assert_eq!(&sp.played()[4..], ["alt+neuted"]);
        assert_eq!(sp.player.cut, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_main_joining_an_alt_turns_a_waiting_clip_into_the_mains() {
        let (dir, pack) = pack("join", &["artaius", "odette"]);
        let mut s = Settings::default();
        s.voice_alts.insert("jumped".into(), true);
        let mut sp = Speaker::new(Fake::default());
        sp.say(&pack, &s, 0, "docking", true); // playing: the next ones wait
        // A fleet jumps: an alt's log is read first, then the main's.
        assert!(sp.say(&pack, &s, 100, "jumped", false));
        assert!(sp.say(&pack, &s, 400, "jumped", true), "the waiting one becomes the main's");
        assert!(!sp.say(&pack, &s, 600, "jumped", false));
        sp.free(&s);
        sp.free(&s);
        assert_eq!(sp.played(), ["docking", "jumped"]);
        // Already playing: the main's is merged into it, not said again.
        assert!(sp.say(&pack, &s, 10_000, "jumped", false));
        assert!(!sp.say(&pack, &s, 10_300, "jumped", true));
        sp.free(&s);
        assert_eq!(&sp.played()[2..], ["alt+jumped"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn intel_still_says_the_main_and_an_alt_apart() {
        let (dir, pack) = pack("intel-apart", &["artaius", "odette"]);
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        assert!(sp.say_intel(&pack, &s, 0, false, 2, true));
        assert!(sp.say_intel(&pack, &s, 100, false, 2, false), "another report, about an alt");
        assert!(!sp.say_intel(&pack, &s, 200, false, 2, false), "alts still merge");
        sp.free(&s);
        sp.free(&s);
        assert_eq!(sp.played(), ["intel_hostiles+jumps_2", "alt+intel_hostiles+jumps_2"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_voice_thread_takes_the_mains_callouts_first() {
        let mut batch = vec![
            Ask::Say { clip: "jumped".into(), main: false },
            Ask::Intel { clear: false, jumps: 1, main: true },
            Ask::Say { clip: "jumped".into(), main: true },
            Ask::Say { clip: "docking".into(), main: false },
        ];
        main_first(&mut batch);
        let order: Vec<String> = batch
            .iter()
            .map(|a| match a {
                Ask::Say { clip, main } => format!("{clip}:{main}"),
                Ask::Intel { main, .. } => format!("intel:{main}"),
                Ask::Preview { clip, .. } => clip.clone(),
            })
            .collect();
        assert_eq!(order, ["jumped:true", "jumped:false", "intel:true", "docking:false"]);
    }

    #[test]
    fn urgent_clips_cut_in_and_the_others_wait() {
        let (dir, pack) = pack("queue", &["artaius", "odette"]);
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        sp.say(&pack, &s, 0, "jumped", true);
        sp.say(&pack, &s, 0, "docking", true);
        assert_eq!(sp.played(), ["jumped"], "Docking waits");
        sp.say(&pack, &s, 0, "under_attack", true);
        assert_eq!(sp.played(), ["jumped", "under_attack"], "cuts Jumped off");
        assert_eq!(sp.player.cut, 1);
        sp.say(&pack, &s, 0, "warp_scramble", true);
        sp.say(&pack, &s, 0, "new_system", true);
        assert_eq!(sp.player.cut, 1, "an urgent clip never cuts another");
        sp.free(&s);
        sp.free(&s);
        sp.free(&s);
        assert_eq!(sp.played(), ["jumped", "under_attack", "warp_scramble", "docking", "new_system"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_pack_or_voice_says_nothing_and_names_what_is_missing() {
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        let none = Pack::load(None);
        assert_eq!(none.missing, ["no voice folder set"]);
        assert!(!sp.say(&none, &s, 0, "under_attack", true));
        let gone = Pack::load(Some(Path::new("Z:\\no\\such\\voice")));
        assert_eq!(gone.missing.len(), 1);
        assert!(!sp.say(&gone, &s, 0, "under_attack", true));

        // Odette missing: Artaius (the default) still speaks; choosing Odette says nothing.
        let (dir, pack) = pack("missing", &["artaius"]);
        assert_eq!(pack.missing, ["ODETTE: folder missing"]);
        assert!(sp.say(&pack, &s, 0, "under_attack", true));
        let odette = Settings { voice_name: "odette".into(), ..Settings::default() };
        assert!(!sp.say(&pack, &odette, 5_000, "decloak", true));
        // A clip file gone: that voice counts as missing.
        std::fs::remove_file(dir.join("artaius").join("tackled.mp3")).unwrap();
        let broken = Pack::load(Some(&dir));
        assert!(broken.voices.is_empty());
        assert!(broken.missing.iter().any(|m| m == "ARTAIUS: missing tackled"));
        assert_eq!(sp.played(), ["under_attack"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_settings_table_lists_every_alert_clip_but_the_prefix_and_parts() {
        let (dir, pack) = pack("table", &["artaius", "odette"]);
        let rows = pack.voices["artaius"].alerts();
        assert_eq!(rows.len(), 23);
        assert!(rows.iter().all(|r| r.id != PREFIX && r.id != "jumps_2"));
        assert!(default_switch("some_new_clip", false) && !default_switch("some_new_clip", true));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn intel_reports_are_spoken_with_their_distance() {
        let (dir, pack) = pack("intel", &["artaius", "odette"]);
        let s = Settings::default();
        let mut sp = Speaker::new(Fake::default());
        assert!(sp.say_intel(&pack, &s, 0, false, 2, true));
        sp.free(&s);
        assert!(sp.say_intel(&pack, &s, 10_000, false, 0, false), "Hostiles: ALTS on by default");
        sp.free(&s);
        assert!(sp.say_intel(&pack, &s, 20_000, true, 3, true));
        sp.free(&s);
        assert!(!sp.say_intel(&pack, &s, 30_000, true, 3, false), "Clear: ALTS off by default");
        assert_eq!(sp.played(), ["intel_hostiles+jumps_2", "alt+intel_hostiles+here", "intel_clear+jumps_3"]);
        // Urgent only for hostiles at 0-1 jump: a far report waits behind Jumped, a near one cuts in.
        sp.say(&pack, &s, 40_000, "jumped", true);
        sp.say_intel(&pack, &s, 40_000, false, 4, true);
        assert_eq!(sp.player.cut, 0);
        sp.say_intel(&pack, &s, 40_000, false, 1, true);
        assert_eq!(sp.player.cut, 1);
        assert_eq!(sp.played().last().unwrap(), "intel_hostiles+jumps_1");
        // The switch for Hostiles off for the main: nothing.
        let mut off = Settings::default();
        off.voice_main.insert(INTEL_HOSTILES.into(), false);
        assert!(!sp.say_intel(&pack, &off, 50_000, false, 2, true));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The clips that ship: both voices complete and saying the same lines, and tauri.conf.json
    /// bundles their folder to where the installed app looks (`voice`).
    #[test]
    fn the_shipped_pack_is_complete_and_bundled() {
        let pack = Pack::load(Some(&repo_dir()));
        assert!(pack.missing.is_empty(), "{:?}", pack.missing);
        let lines = |voice: &str| {
            let mut l: Vec<(String, String, String)> =
                pack.voices[voice].clips.iter().map(|c| (c.id.clone(), c.file.clone(), c.text.clone())).collect();
            l.sort();
            l
        };
        assert_eq!(lines("artaius"), lines("odette"));
        assert_eq!(lines("artaius").len(), 35);
        for (id, ..) in DEFAULTS {
            assert!(pack.voices["artaius"].clips.iter().any(|c| c.id == id), "no clip for {id}");
        }
        for (voice, _) in VOICES {
            for c in &pack.voices[voice].clips {
                assert!(std::fs::metadata(repo_dir().join(voice).join(&c.file)).unwrap().len() > 1000, "{voice}/{}", c.file);
            }
        }
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let (from, _) = conf["bundle"]["resources"].as_object().unwrap().iter().find(|(_, to)| *to == "voice/").expect("bundled as voice/");
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join(from);
        assert_eq!(from.canonicalize().unwrap(), repo_dir().canonicalize().unwrap());
    }

    #[test]
    fn env_file_values() {
        let text = "# comment\nOTHER=1\nVIGIL_VOICE_DIR=\"C:\\Voice Pack\"\r\n";
        assert_eq!(env_value(text, "VIGIL_VOICE_DIR").as_deref(), Some("C:\\Voice Pack"));
        assert_eq!(env_value("VIGIL_VOICE_DIR=", "VIGIL_VOICE_DIR"), None);
    }
}

/// A look at the real pack (never run by `cargo test`): each clip's length, and the silence
/// at its start and end. `cargo test -p vigil clip_lengths -- --ignored --nocapture`
/// (reads VIGIL_VOICE_DIR like a debug build).
#[cfg(test)]
mod real_pack {
    use super::*;
    use rodio::Source;

    #[test]
    #[ignore]
    fn clip_lengths() {
        let Some(dir) = pack_dir(None) else { return };
        for (voice, _) in VOICES {
            let folder = dir.join(voice);
            let Ok(text) = std::fs::read_to_string(folder.join("manifest.json")) else { continue };
            let Ok(m) = serde_json::from_str::<Manifest>(&text) else { continue };
            println!("== {voice}");
            for c in m.clips {
                let Ok(file) = std::fs::File::open(folder.join(&c.file)) else {
                    println!("{:16} missing", c.id);
                    continue;
                };
                let Ok(d) = rodio::Decoder::try_from(file) else {
                    println!("{:16} does not decode", c.id);
                    continue;
                };
                let (rate, channels) = (d.sample_rate().get() as f64, d.channels().get() as usize);
                let samples: Vec<f32> = d.collect();
                let frames = samples.len() / channels.max(1);
                // Silence: below -40 dB (0.01 of full scale).
                let loud = |i: &usize| samples[*i].abs() > 0.01;
                let first = (0..samples.len()).find(loud).map_or(frames, |i| i / channels);
                let last = (0..samples.len()).rev().find(loud).map_or(0, |i| i / channels);
                let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
                println!(
                    "{:16} {:5.2} s  silence {:4.2} s start, {:4.2} s end  peak {:4.2}  {} Hz {}",
                    c.id,
                    frames as f64 / rate,
                    first as f64 / rate,
                    frames.saturating_sub(last + 1) as f64 / rate,
                    peak,
                    rate,
                    if channels == 1 { "mono" } else { "stereo" }
                );
            }
        }
    }
}
