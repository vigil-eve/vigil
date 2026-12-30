// Shapes sent by the Rust side (crates/rules TileState and Output, src-tauri Settings).

import type { PilotPreview } from "./preview";

export type Colour = "green" | "orange" | "red";

export interface Lights {
  scram: boolean;
  ecm: boolean;
  neut: boolean;
  bubble: boolean;
}

export interface TileState {
  character: string;
  character_id: string | null;
  colour: Colour;
  lights: Lights;
  tackle: "SCRAMMED" | "POINTED" | "TACKLED" | null;
  in_fight: boolean;
  system: string | null;
  /** Movement word being shown (already in display text) and its detail line. */
  word: [string, string | null] | null;
  /** The ship the character flies, when the logs named it (a self-destruct) and it has not
   *  undocked since. */
  ship: string | null;
  /** When the logs named that ship (ms). */
  ship_at?: number | null;
  /** During a fight: rates over the last 10 s, and the HP left when the fit is known. */
  combat: CombatState | null;
  /** Shield, armor and hull left when the fit is known: in a fight, and after it while the
   *  ship's own reps refill it; null: full. */
  hp: [number, number, number] | null;
  /** What the ship is doing, in status line order (crates/rules/src/activity.rs). */
  activity: ActivityState[];
}

export type Act =
  | "shooting" | "repping" | "repped" | "cap_chain" | "boosting" | "drones"
  | "mining" | "huffing" | "depleted" | "reloading" | "autopilot";

export interface ActivityState {
  kind: Act;
  /** DPS out, HP/s or GJ/s given, fleet members boosted, or seconds left reloading. */
  value: number | null;
}

/** The combat analyst's numbers (crates/rules/src/combat.rs). */
export interface CombatState {
  dps_in: number;
  dps_out: number;
  reps_in: number;
  neut_in: number;
  taken: number;
  /** Shield, armor and hull left (HP). */
  hp: [number, number, number] | null;
  /** Seconds until the hull is gone at the current rates, shield regen counted. */
  breaks_in: number | null;
  /** The ship's own reps (crates/rules/src/selfrep.rs), when its fit has any. */
  self_rep: SelfRepState | null;
  /** Passive shield regen HP/s now and at its peak, when the fit's tank is known. */
  regen?: { now: number; peak: number } | null;
}

export interface SelfRepState {
  /** Shield and armor HP/s the local reps give now, and with all of them running. */
  reps: [number, number];
  fitted: [number, number];
  /** Capacitor left, 0 to 1. */
  cap: number;
  /** Seconds until the capacitor is empty at the current neut; null: it holds. */
  cap_empty_in: number | null;
  charges: ChargesLeft[];
}

export interface ChargesLeft {
  module: string;
  charge: string;
  /** Cycles left in the module and in the cargo hold. */
  loaded: number;
  cargo: number;
  /** Seconds left reloading. */
  reloading: number | null;
  /** The copied fit named no charge: a full load was assumed. */
  assumed: boolean;
}

/** The fit's own tank, as saved (only what the overlay reads). */
export interface LocalTank {
  reps: { module: string; layer: number; amount: number; cycle: number }[];
  capacitor: number;
  /** Full shield recharge time (s). */
  shield_recharge: number;
}

/** A copied fit, worked out by EVEShipFit's dogma engine (src-tauri/src/fits.rs). */
export interface FitStats {
  ship: string;
  ship_en: string;
  ship_type_id: number;
  shield: number;
  armor: number;
  hull: number;
  shield_ehp: number;
  armor_ehp: number;
  hull_ehp: number;
  ehp: number;
  /** Capacitor (GJ) and full recharge time (s); 0 when not known. */
  capacitor: number;
  cap_recharge: number;
  skills: number;
  /** null/missing: a fit saved before Vigil kept its own tank (copy it again). */
  tank?: LocalTank | null;
  at: number;
}

export type CalloutKind =
  | "under_attack"
  | "scrambled"
  | "pointed"
  | "tackled"
  | "bubble"
  | "jammed"
  | "neuted"
  | "hold_full"
  | "decloaked";

export type Output =
  | { type: "callout"; character: string; kind: CalloutKind; detail: string | null }
  | { type: "word"; character: string; word: string; detail: string | null };

export interface Update {
  tiles: TileState[];
  outputs: Output[];
  /** The character whose EVE client is in front (white tile). */
  front: string | null;
  /** Every EVE client is minimized: show nothing and let every click through. */
  step_aside: boolean;
  /** Each tile's path this run, START first (travel window). */
  paths: Record<string, Visit[]>;
  /** Map details of every system on those paths, by the name the logs use. */
  systems: Record<string, SystemInfo>;
}

/** How a character arrived: start = START; gate; other = drawn as a wormhole link;
 *  login and clone have no link. */
export type Via = "start" | "gate" | "other" | "login" | "clone";

export interface Visit {
  system: string;
  /** ms since 1970 UTC (time on the log line). */
  at: number;
  via: Via;
}

export interface SystemInfo {
  id: number;
  name: string;
  space: "k" | "j";
  security: number | null;
  region_id: number;
  region: string;
  /** Wormhole class key: c1..c6, c13, thera, sentinel, … */
  class: string | null;
  effect: string | null;
  /** Where each static wormhole leads: hs, ls, ns, c1..c6, … */
  statics: string[];
}

export interface Settings {
  /** Horizontal, vertical, or each tile anywhere on the screen. */
  layout: Layout;
  locked: boolean;
  voice: boolean;
  main: string | null;
  tile_scale: Record<string, number>;
  position: [number, number] | null;
  /** "free" layout: tile positions in logical px from the screen's work-area corner. */
  free_positions: Record<string, [number, number]>;
  /** The travel window is open. */
  travel_open: boolean;
  /** Trip report window open, and its place and size. */
  trips_open: boolean;
  trips_rect: [number, number, number, number] | null;
  settings_open: boolean;
  settings_rect: [number, number, number, number] | null;
  /** Folders picked in the settings window (null = the default). */
  logs_dir: string | null;
  trips_dir: string | null;
  exports_dir: string | null;
  // ---- settings window (docs/design/SETTINGS.md) ----
  tiles_opacity: number;
  travel_opacity: number;
  context_opacity: number;
  no_flashing: boolean;
  placing: boolean;
  /** "Ctrl+Shift+V", or "off". */
  hotkey: string;
  hide_unless_front: boolean;
  hidden_tiles: string[];
  /** 4 Client Preview (docs/design/CLIENT_PREVIEW.md): off by default. */
  preview_on: boolean;
  /** "top", "bottom", "left" or "right", for every pilot. */
  preview_side: string;
  /** Top and bottom: width as a share of the tile's (0.75-1.5). */
  preview_size: number;
  /** The picture's opacity (0.4-1). */
  preview_opacity: number;
  /** Zoom on hover (1 = off, up to 10). */
  preview_zoom: number;
  /** Each pilot's own side or size, set on the tiles while unlocked. */
  preview_pilots: Record<string, PilotPreview>;
  voice_mode: "silent" | "tactical" | "copilot";
  /** The voice: "artaius" or "odette" (docs/design/VOICE.md). */
  voice_name: string;
  /** Each clip's switch for the main character and for alts; a missing clip has its default. */
  voice_main: Record<string, boolean>;
  voice_alts: Record<string, boolean>;
  audio_device: string | null;
  volume: number;
  ear: "left" | "both" | "right";
  intel_channels: string[];
  danger_zone: number;
  clear_words: string[];
  ignore_words: string[];
  silenced_systems: string[];
  friendly_tags: string[];
  /** 8 External Mapper: the mapper's address, the window open, its place and size. */
  mapper_url: string;
  mapper_open: boolean;
  mapper_rect: [number, number, number, number] | null;
  /** The zKillboard window's place and size (it opens only with a click). */
  zkill_rect: [number, number, number, number] | null;
  /** 9 External Websites (EXTERNAL_WEBSITES.md): four, changed one at a time with update_website. */
  websites: Website[];
  /** Every network call Vigil makes by itself. */
  online_features: boolean;
  /** Travel window x, y, width, height (physical pixels). */
  travel_rect: [number, number, number, number] | null;
  /** Travel window mini view width, height (CSS px); null = default size. */
  travel_mini: [number, number] | null;
  /** Known-space numbers on the travel map (last hour). */
  travel_stat: Stat;
  /** The context window is open. */
  context_open: boolean;
  /** Context window x, y, width, height (physical pixels). */
  context_rect: [number, number, number, number] | null;
  /** Context window text size (1 = design size). */
  context_zoom: number;
  /** Share links leave the system out. */
  share_hide_system: boolean;
  /** Skill level assumed for every skill when a copied fit is worked out. */
  fit_skills: number;
  /** Characters signed in for extras: character ID → name (set by the Rust side only). */
  signed_in: Record<string, string>;
  /** Travel route (known space): destination kept until reached or cleared. */
  travel_dest: string | null;
  /** Systems to pass through on the way, in order. */
  travel_waypoints: string[];
  /** Safer route (high sec first) instead of the shortest. */
  travel_safer: boolean;
  /** The Thera/Turnur shortcut in use: its EVE-Scout connection IDs (empty = none). */
  travel_holes: string[];
  /** Route around possible gate camps. */
  travel_avoid: boolean;
}

/** A route through known space (src-tauri map.rs). */
export interface Route {
  /** `j`: a wormhole system (Thera); `hole`: reached through a wormhole, not a gate. */
  systems: { name: string; security: number; region: string; j: boolean; hole: boolean }[];
  jumps: number;
  low: number;
  null: number;
}

/** One wormhole jump of a Thera/Turnur shortcut (src-tauri evescout.rs). */
export interface HoleHop {
  from: string;
  /** The signature to warp to in `from`. */
  from_sig: string;
  to: string;
  hub: string;
  size: string;
  hours_left: number;
  /** The main's ship is too heavy for this wormhole. */
  too_big: boolean;
}

export interface Shortcut {
  route: Route;
  hops: HoleHop[];
  saves: number;
  in_use: boolean;
  ids: string[];
}

/** The `route` command's answer: by stargates, a shortcut, and a shortcut in use closing. */
export interface RouteAnswer {
  route: Route | null;
  shortcut: Shortcut | null;
  closed: boolean;
  /** Route safety (src-tauri safety.rs): camps on the route, fights near it. */
  warnings: RouteWarning[];
  /** Camp systems the route goes around (AVOID). */
  avoided: string[];
  /** For a detour: the systems to give EVE. */
  eve: string[] | null;
}

export interface RouteWarning {
  kind: "camp" | "fight";
  system: string;
  kills: number;
  /** A camp: minutes since its newest kill. */
  ago_min: number | null;
  /** A fight: jumps from the route (0 = on it). */
  away: number;
}

/** Threat level of the systems the characters are in (crates/threat, src-tauri threat_view.rs). */
export type ThreatLevel = "unknown" | "quiet" | "active" | "danger";

export type ThreatReason =
  | { kind: "last_kill"; ago: number; victim_ship: number | null; pilots: number; corp: number | null }
  | { kind: "kills"; n: number }
  | { kind: "dangerous_in_local"; n: number; from_killers: number }
  | { kind: "no_recent_local" }
  | { kind: "no_kill_data"; failed: boolean };

export interface Assessment {
  level: ThreatLevel;
  reasons: ThreatReason[];
  corps: { corp: number; alliance: number | null; kills: number; in_local: number }[];
  /** The newest counted kills, newest first. */
  recent: { id: number; ago: number; victim_ship: number | null; pilots: number; corp: number | null }[];
}

export interface Group {
  name: string | null;
  ticker: string | null;
  kills: number | null;
  danger: number | null;
}

export interface ThreatView {
  /** By system name. */
  systems: Record<string, Assessment>;
  groups: Record<string, Group>;
  ships: Record<string, string>;
}

/** Who a signed-in character counts as friendly (positive standings, own corp and alliance). */
export interface Friends {
  pilots: number[];
  corps: number[];
  alliances: number[];
}

/** What ESI says about a signed-in character (src-tauri/src/presence.rs). */
export interface Presence {
  online: boolean | null;
  /** Docked in a station or structure. */
  docked: boolean;
  /** The station's name, or "a structure", when docked. */
  place: string | null;
  ship_type_id: number | null;
  /** The ship type's name (English). */
  ship: string | null;
}

/** The optional EVE sign-in's state (src-tauri/src/sso.rs). */
export interface SsoView {
  /** False while this build has no client ID. */
  available: boolean;
  /** The tile's character whose sign-in waits for the browser. */
  waiting_for: string | null;
  /** The last sign-in's outcome, in plain words. */
  message: string | null;
}

export type Stat = "npc" | "deaths" | "jumps";

/** Live numbers ("vigil-live"), by system name: ESI for known space, zKillboard for J-space. */
export interface LiveView {
  k: Record<string, Record<Stat, number>>;
  j: Record<string, { h6: number; h1: number }>;
}

export type Layout = "row" | "column" | "free";

export interface Ready {
  version: string;
  logs_dir: string;
  logs_found: boolean;
  characters: string[];
  clients: number;
  at_selection: number;
  fill_screen: number;
  tracking: boolean;
  /** What is missing from the voice pack (empty = complete). */
  voice_missing: string[];
  /** Why the known wormhole group list could not be read (null = it was). */
  wh_groups_problem: string | null;
  /** Why the site guide could not be read (null = it was). */
  site_guide_problem: string | null;
  /** Why Rykki's Guide data could not be read (null = it was). */
  rykki_problem: string | null;
  /** The Online features switch. */
  online: boolean;
  /** The new version, at the first start after an update. */
  updated: string | null;
}

/** One system of an intel report, for the character it is about (the main when in range). */
export interface IntelSpot {
  system: string;
  /** Gate jumps from that character; 0 = in the same system. */
  jumps: number;
  character: string;
  main: boolean;
}

/** An intel report within the danger zone (intel_now, "vigil-intel"). What was said lives in
 *  memory only while the report lasts (10 min). */
export interface IntelReport {
  id: number;
  at: number;
  channel: string;
  reporter: string;
  text: string;
  clear: boolean;
  count: number | null;
  ships: [string, number][];
  tags: string[];
  /** Nearest first. */
  spots: IntelSpot[];
  /** Read from the logs at start-up: never spoken. */
  quiet: boolean;
}

/** Settings › Voice (voice_info command). */
export interface VoiceInfo {
  /** id, name, files all there */
  voices: [string, string, boolean][];
  missing: string[];
  /** The alert clips, in pack order. */
  clips: { id: string; text: string }[];
  devices: string[];
}

/** One known-space region (region_map command). Positions are CCP's, 0..1000, y down. */
export interface RegionMap {
  id: number;
  name: string;
  systems: { name: string; security: number; x: number; y: number }[];
  links: [string, string][];
  exits: { from: string; to: string; region: string }[];
}
/** A d-scan line: the item's own name is not kept. km is null when EVE shows "-". */
export interface DscanRow {
  type_id: number;
  type_name: string;
  km: number | null;
}

export interface Sig {
  id: string;
  kind: "anomaly" | "signature";
  /** null until scanned down. */
  group: string | null;
  name: string | null;
  signal: number;
  au: number | null;
}

export interface FitItem {
  name: string;
  charge: string | null;
  count: number;
  offline: boolean;
}

/** What a pilot copied in EVE, parsed (the copied text is never kept). */
export type Copy =
  | { kind: "dscan"; rows: DscanRow[] }
  | { kind: "probes"; sigs: Sig[] }
  | { kind: "local"; pilots: string[] }
  | { kind: "fit"; ship: string; items: FitItem[] }
  | { kind: "locations"; sites: Bookmark[]; others: number };

/** A site bookmark from EVE's Locations window: only what Vigil recognised in it
 *  (crates/copies, `Bookmark`). */
export interface Bookmark {
  /** The signature ID at the start of the label, if any. */
  id: string | null;
  /** The site's name as the guides write it. */
  name: string;
  /** Its group from the guides ("Gas Site", "Relic Site"…). */
  group: string | null;
  /** From the line's own solar system column, if shown. */
  system: string | null;
}

export interface Copied {
  character: string;
  /** Where the character was when it copied. */
  system: string | null;
  /** ms since 1970. */
  at: number;
  copy: Copy;
  /** For a d-scan: what it says. */
  dscan?: DscanReport;
  /** For a probe scan: IDs not seen in this system before, this session. */
  new_ids?: string[];
  /** For a fit: its numbers, if it could be worked out. */
  fit?: FitStats;
}

export type Level = "none" | "low" | "medium" | "high";
export type Role = "combat" | "recon" | "logi" | "hauler" | "other";

/** What a d-scan says (crates/copies/src/dscan.rs, adapted from Haruspex). */
export interface DscanReport {
  ships: number;
  others: number;
  roles: [Role, number][];
  signals: { chip: string; label: string; level: Level; hulls: [string, number][] }[];
  conditions: { what: string; why: string; level: Level }[];
  fleet: string | null;
  lines: string[];
  threat: Level;
  drones: number;
  fighters: number;
  structures: number;
  wrecks: number;
  npcs: number;
}
/** The arrival briefing's details for one system (system_brief command). */
export interface Brief {
  name: string;
  constellation: string | null;
  statics: { code: string; destination: string }[];
  /** The effect's modifiers at this class's strength ("+58%"); value null when not known. */
  modifiers: { name: string; value: string | null }[];
  sun: string | null;
  planets: number;
  planet_types: Record<string, number>;
  moons: number | null;
}
export interface Org {
  id: number;
  name: string | null;
  ticker: string | null;
  npc: boolean;
}

/** A Local list looked up through ESI and zKillboard (src-tauri/src/local.rs). */
export interface LocalView {
  character: string;
  at: number;
  /** Online features were off: nothing was looked up. */
  offline: boolean;
  pilots: {
    name: string;
    id: number | null;
    own: boolean;
    corp: Org | null;
    alliance: Org | null;
    stats: { kills: number; losses: number; danger: number; dangerous: boolean } | null;
    state: "waiting" | "done" | "skipped" | "failed";
    /** Why zKillboard was not asked (own characters: `own`): the same corporation or alliance
     *  as one of the pilot's characters, or past the first 50. */
    skip: "corp" | "alliance" | "limit" | null;
    /** A known wormhole group (built-in list or the pilot's own entries; never a friendly,
     *  blue or own pilot). */
    wh: boolean;
  }[];
  busy: boolean;
  esi_failed: boolean;
  zkill_failed: boolean;
  stats_for: number;
}

export interface Wave {
  wave: string;
  note: string | null;
  effects: { scram: number; web: number; neut: number; rrep: number };
  dps: number;
  alpha: number;
  ehp: number;
  sleepers: { qty: number; sleeper: string; flag: string | null }[];
}

/** A site of the site guide shipped with Vigil (EVE University wiki, src-tauri/src/sites.rs). */
export interface GuideSite {
  kind: "guide";
  name: string;
  /** Scanned down with probes; else an anomaly. */
  signature: boolean;
  space: string;
  faction: string | null;
  rating: string | null;
  dangerLabel: string;
  minShip: string | null;
  shipLimit: string | null;
  ewar: string[];
  enemies: string | null;
  waves: {
    wave: string;
    spawns: {
      min: number | null;
      max: number | null;
      shipClass: string;
      name: string;
      tier: string | null;
      ewar: string[];
      trigger: string | null;
      note: string | null;
    }[];
  }[];
  escalation: string | null;
  loot: string | null;
  description: string | null;
  status: string;
  source: string;
}

/** A site's card: from Rykki's Guide (wormhole sites) or the site guide. */
export type SiteCard =
  | GuideSite
  | { kind: "combat"; name: string; signature_type: string; wormhole_class: number; blue_loot: number; total_ehp: number; peak_dps: number; waves: Wave[] }
  | {
      kind: "gas" | "ore";
      name: string;
      signature_type: string;
      blue_loot: number;
      defenders: Wave | null;
      contents: { name: string; units: number; m3: number; isk: number }[];
      estimated_value: number;
    };

export interface SiteCards {
  /** Rykki's Guide. */
  file: "ok" | "missing";
  /** The date of Rykki's ISK figures ("2026-12-08"). */
  prices_as_of: string | null;
  /** The site guide shipped with Vigil. */
  guide: "ok" | "missing";
  cards: Record<string, SiteCard>;
}

/** One External Website (websites.rs Website). */
export interface Website {
  url: string;
  letters: string;
  colour: string;
  open: boolean;
  rect: [number, number, number, number] | null;
}
