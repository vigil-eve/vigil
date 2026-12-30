// The setup guide's pictures: what each one shows, and the answers the page gets in place of
// Vigil's Rust side (tools/guide_shots.mjs, docs/GUIDE.md).
//
// Only invented names (CLAUDE.md rule 5): the characters are "Your main", "Your hauler" and
// "Your scout" (as in the tiles GIF); other pilots are "Example Pilot NN"; corporations and
// alliances are "Guide Example ..." with made-up tickers; paths use the user name "Pilot".
// Systems, ship types and site types come from the data shipped in the repo (SDE, Rykki's
// Guide, the site guide), and wormhole effects are worked out as map.rs does.

import { readFileSync } from "node:fs";
import { join } from "node:path";

export function buildScenes(root, demo) {
  const read = (p) => JSON.parse(readFileSync(join(root, p), "utf8"));
  const kmap = read("data/sde/vigil_kspace_map.json");
  const layouts = read("data/sde/vigil_region_layouts.json").regions;
  const wh = read("data/wormholes/vigil_wormhole_systems.json");
  const rykki = read("data/rykki/rykki_sites.json");
  const guide = read("data/sites/eveuni_sites.json");
  const manifest = read("data/voice/artaius/manifest.json");
  const privacy = readFileSync(join(root, "PRIVACY.md"), "utf8");
  const VERSION = read("package.json").version;

  // ---- the world: systems, briefings, region maps, routes ---------------------------------------
  const regionName = Object.fromEntries(kmap.regions.map((r) => [r.id, r.name]));
  const constName = Object.fromEntries(kmap.constellations.map((c) => [c.id, c.name]));
  const kByName = Object.fromEntries(kmap.systems.map((s) => [s.name, s]));
  const kById = Object.fromEntries(kmap.systems.map((s) => [s.id, s]));
  const jByName = Object.fromEntries(wh.systems.map((s) => [s.name, s]));

  /** SystemInfo, as the Rust side sends it in an update. */
  const info = (name) => {
    const k = kByName[name];
    if (k) return { id: k.id, name, space: "k", security: k.security, region_id: k.regionID, region: regionName[k.regionID], class: null, effect: null, statics: [] };
    const j = jByName[name];
    if (!j) throw new Error(`unknown system ${name}`);
    return { id: j.id, name, space: "j", security: null, region_id: j.regionID, region: j.regionName, class: j.classKey, effect: j.effect, statics: j.statics.map((s) => s.destination) };
  };
  /** The HERE briefing of a wormhole system (map.rs: effect strength by class). */
  const brief = (name) => {
    const j = jByName[name];
    if (!j) {
      const k = kByName[name];
      return { name, constellation: constName[k.constellationID] ?? null, statics: [], modifiers: [], sun: null, planets: k.planets ?? 0, planet_types: {}, moons: null };
    }
    const table = j.effect ? wh.effects[j.effect] ?? {} : {};
    const modifiers = Object.entries(table).map(([n, values]) => ({ name: n, value: j.effectStrengthIndex === null ? null : values[j.effectStrengthIndex] ?? null }));
    return { name, constellation: j.constellationName, statics: j.statics, modifiers, sun: j.sun, planets: j.planetCount, planet_types: j.planetTypes, moons: j.moonCount };
  };
  /** A region as the travel window gets it (map.rs region()). */
  const regionMap = (id) => {
    const l = layouts.find((r) => r.regionID === id);
    const nm = (sid) => kById[sid]?.name;
    return {
      id,
      name: l.name,
      systems: l.nodes.filter((n) => kById[n.id]).map((n) => ({ name: kById[n.id].name, security: kById[n.id].security, x: n.x, y: n.y })),
      links: l.edges.map(([a, b]) => [nm(a), nm(b)]).filter(([a, b]) => a && b),
      exits: l.exits.map(([a, b]) => ({ from: nm(a), to: kById[b]?.name, region: regionName[kById[b]?.regionID] })).filter((e) => e.from && e.to),
    };
  };
  /** Shortest gate path (names), for the invented routes. */
  const path = (from, to) => {
    const start = kByName[from].id, goal = kByName[to].id;
    const prev = new Map([[start, null]]);
    const queue = [start];
    while (queue.length) {
      const id = queue.shift();
      if (id === goal) break;
      for (const g of kById[id].gates) if (!prev.has(g)) { prev.set(g, id); queue.push(g); }
    }
    if (!prev.has(goal)) return [];
    const out = [];
    for (let id = goal; id !== null; id = prev.get(id)) out.unshift(kById[id].name);
    return out;
  };
  const jumps = (from, to) => path(from, to).length - 1;
  const routeOf = (names, holes = new Set()) => {
    const systems = names.map((n) => {
      const k = kByName[n];
      return k
        ? { name: n, security: k.security, region: regionName[k.regionID], j: false, hole: holes.has(n) }
        : { name: n, security: -1, region: "", j: true, hole: holes.has(n) };
    });
    const sec = (s) => Math.round(s.security * 10) / 10;
    return { systems, jumps: systems.length - 1, low: systems.filter((s) => !s.j && sec(s) < 0.5 && sec(s) > 0).length, null: systems.filter((s) => !s.j && sec(s) <= 0).length };
  };

  // ---- site cards, as sites.rs builds them ------------------------------------------------------
  const siteCards = (names, cls) => {
    const n = Number(cls?.replace(/^c/, ""));
    const cards = {};
    for (const name of names) {
      const low = name.toLowerCase();
      const c = (rykki.combatSites[`c${n}`] ?? []).find((s) => s.name.toLowerCase() === low);
      const gas = rykki.gasSites.find((s) => s.name.toLowerCase() === low);
      const ore = rykki.oreSites.find((s) => s.name.toLowerCase() === low);
      const g = guide.sites.find((s) => s.name.toLowerCase() === low);
      if (c) cards[name] = { kind: "combat", name: c.name, signature_type: c.signatureType, wormhole_class: c.wormholeClass, blue_loot: c.blueLoot, total_ehp: c.totalEhp ?? 0, peak_dps: c.peakDps ?? 0, waves: c.waves };
      else if (gas || ore) {
        const s = gas ?? ore;
        cards[name] = { kind: gas ? "gas" : "ore", name: s.name, signature_type: s.signatureType, blue_loot: s.blueLoot ?? 0, defenders: s.defenders ?? null, contents: s.gas ?? s.ore ?? [], estimated_value: s.estimatedValue ?? 0 };
      } else if (g) cards[name] = { kind: "guide", ...g };
    }
    return { file: "ok", guide: "ok", prices_as_of: rykki.meta.sourceUpdatedAt.slice(0, 10), cards };
  };

  // ---- time: one fixed moment, so every run gives the same pictures --------------------------------
  const T0 = Date.UTC(2026, 11, 20, 19, 0, 0);
  const MIN = 60_000;

  // ---- characters (invented) ----------------------------------------------------------------------
  const ID = { main: "90000001", hauler: "90000002", scout: "90000003" };
  const fit = (ship, shield, armor, hull) => ({
    ship, ship_en: ship, ship_type_id: 0, shield, armor, hull,
    shield_ehp: shield * 1.6, armor_ehp: armor * 1.5, hull_ehp: hull * 1.5, ehp: (shield * 1.6 + armor * 1.5 + hull * 1.5),
    capacitor: 900, cap_recharge: 220, skills: 4, at: T0 - 90 * MIN,
  });
  const FITS = { "Your main": fit("Astero", 1900, 1400, 1100), "Your hauler": fit("Epithal", 2600, 1800, 3900), "Your scout": fit("Heron", 900, 500, 600) };
  const NO_LIGHTS = { scram: false, ecm: false, neut: false, bubble: false };
  const tile = (character, system, ship, more = {}) => ({
    character, character_id: ID[character.split(" ")[1]] ?? null, colour: "green", lights: NO_LIGHTS, tackle: null,
    in_fight: false, system, word: null, ship, combat: null, activity: [], ...more,
  });

  // ---- settings ---------------------------------------------------------------------------------
  const voiceMain = {}, voiceAlts = {};
  const DEFAULTS = {
    hold_full: [false, false], jumped: [true, false], new_system: [true, false], undocked: [true, false], docking: [true, false],
    in_warp: [true, false], regrouping: [true, false], stopped: [true, false], fleet_boss: [true, false], fit_updated: [true, false], intel_clear: [true, false],
  };
  const alerts = manifest.clips.filter((c) => c.kind === "alert");
  for (const c of alerts) [voiceMain[c.id], voiceAlts[c.id]] = DEFAULTS[c.id] ?? [true, true];
  // External Websites: four, empty unless a picture sets some (invented addresses).
  const websites = (set = []) => ["cyan", "green", "amber", "violet"].map((colour, i) => ({ url: "", letters: "", colour, open: false, rect: null, ...set[i] }));
  const someWebsites = () => websites([{ url: "https://maps.example.org/region/Guide", letters: "MAP" }, { url: "https://wiki.example.net/" }]);
  // The main tile's picture: two websites in colours of their own, so they stand apart from the cyan MAP tab first in the row.
  const tileWebsites = () => websites([{ url: "https://intel.example.org/", colour: "amber" }, { url: "https://wiki.example.net/", colour: "violet" }]);
  const settings = (more = {}) => ({
    layout: "column", locked: true, voice: true, main: "Your main", tile_scale: {}, position: null, free_positions: {},
    travel_open: false, trips_open: false, trips_rect: null, settings_open: false, settings_rect: null,
    logs_dir: null, trips_dir: null, exports_dir: null, tiles_opacity: 0.12, travel_opacity: 0.18, context_opacity: 0.18,
    no_flashing: false, placing: false, hotkey: "Ctrl+Shift+V", hide_unless_front: true, hidden_tiles: [],
    voice_mode: "tactical", voice_name: "artaius", voice_main: voiceMain, voice_alts: voiceAlts, audio_device: null, volume: 0.7, ear: "both",
    intel_channels: [], danger_zone: 5, clear_words: ["clr", "clear", "nv"], ignore_words: ["status", "?"], silenced_systems: [], friendly_tags: [],
    mapper_url: "", mapper_open: false, mapper_rect: null, online_features: true, travel_rect: null, travel_mini: null, travel_stat: "npc",
    context_open: true, context_rect: null, context_zoom: 1, share_hide_system: false, fit_skills: 4,
    signed_in: { [ID.main]: "Your main" }, travel_dest: null, travel_waypoints: [], travel_holes: [], travel_avoid: false,
    websites: websites(),
    ...more,
  });

  // ---- groups and kills (invented) ------------------------------------------------------------------
  const CORP = { hunt: 98000101, wh: 98000102, blue: 98000103, other: 98000104 };
  const ALLY = { hunt: 99000201 };
  const groups = {
    [CORP.hunt]: { name: "Guide Example Hunters", ticker: "GEXH", kills: 1840, danger: 71 },
    [ALLY.hunt]: { name: "Guide Example Alliance", ticker: "GEXA", kills: null, danger: null },
    [CORP.wh]: { name: "Guide Example Wormholers", ticker: "GEXW", kills: 960, danger: 44 },
  };
  const ships = { 32880: "Venture", 605: "Heron", 17478: "Retriever", 29990: "Loki" };

  // ---- the J-space chain (scene A) --------------------------------------------------------------
  const HOME = "J114342"; // C3, Black Hole, static to low sec
  const OUT = "Amamake"; // where the hauler came in from
  const DEEP = "J135100"; // a C5 the scout found
  const chainUpdate = (front = "Your main") => ({
    tiles: [tile("Your main", HOME, "Astero"), tile("Your hauler", HOME, "Epithal"), tile("Your scout", DEEP, "Heron")],
    outputs: [], front, step_aside: false,
    paths: {
      "Your main": [{ system: HOME, at: T0 - 95 * MIN, via: "start" }],
      "Your hauler": [{ system: OUT, at: T0 - 70 * MIN, via: "start" }, { system: HOME, at: T0 - 12 * MIN, via: "other" }],
      "Your scout": [{ system: HOME, at: T0 - 95 * MIN, via: "start" }, { system: DEEP, at: T0 - 25 * MIN, via: "other" }],
    },
    systems: Object.fromEntries([HOME, OUT, DEEP].map((s) => [s, info(s)])),
  });
  const homeThreat = {
    systems: {
      [HOME]: {
        level: "active",
        reasons: [{ kind: "last_kill", ago: 52 * MIN, victim_ship: 32880, pilots: 3, corp: CORP.hunt }, { kind: "kills", n: 2 }, { kind: "no_recent_local" }],
        corps: [{ corp: CORP.hunt, alliance: ALLY.hunt, kills: 2, in_local: 0 }],
        recent: [{ id: 1, ago: 52 * MIN, victim_ship: 32880, pilots: 3, corp: CORP.hunt }, { id: 2, ago: 97 * MIN, victim_ship: 17478, pilots: 2, corp: CORP.hunt }],
      },
      [DEEP]: { level: "quiet", reasons: [], corps: [], recent: [] },
      [OUT]: { level: "active", reasons: [{ kind: "kills", n: 4 }], corps: [], recent: [] },
    },
    groups, ships,
  };

  // ---- known space (scene B): the main in Kehjari (Black Rise), a route to Dodixie -------------------
  const K_HERE = "Kehjari";
  const DEST = "Dodixie";
  /** A system of the same region `n` jumps from K_HERE. */
  const near = (n) => kmap.systems.find((s) => s.regionID === kByName[K_HERE].regionID && s.name !== K_HERE && jumps(K_HERE, s.name) === n)?.name;
  const cameFrom = path(near(3), K_HERE);
  const HAULER_AT = cameFrom[0];
  const kUpdate = (front = "Your main") => ({
    tiles: [tile("Your main", K_HERE, "Astero"), tile("Your hauler", HAULER_AT, "Epithal"), tile("Your scout", cameFrom.at(-2), "Heron")],
    outputs: [], front, step_aside: false,
    paths: {
      "Your main": cameFrom.map((s, i) => ({ system: s, at: T0 - (cameFrom.length - i) * 3 * MIN, via: i ? "gate" : "start" })),
      "Your hauler": [{ system: HAULER_AT, at: T0 - 60 * MIN, via: "start" }],
      "Your scout": cameFrom.slice(0, -1).map((s, i) => ({ system: s, at: T0 - (cameFrom.length - i) * 3 * MIN, via: i ? "gate" : "start" })),
    },
    systems: Object.fromEntries([...new Set([...cameFrom, ...path(K_HERE, DEST)])].map((s) => [s, info(s)])),
  });
  const gateRoute = routeOf(path(K_HERE, DEST));
  const entry = "Hykanima", exit = "Botane";
  const scRoute = routeOf([...path(K_HERE, entry), "Thera", ...path(exit, DEST)], new Set(["Thera", exit]));
  const camp = gateRoute.systems.find((s) => s.security < 0.45 && s.name !== K_HERE)?.name ?? gateRoute.systems[2].name;
  const routeAnswer = {
    route: gateRoute,
    shortcut: {
      route: scRoute, saves: gateRoute.jumps - scRoute.jumps, in_use: false, ids: ["guide-1", "guide-2"],
      hops: [
        { from: entry, from_sig: "QJX-310", to: "Thera", hub: "thera", size: "L", hours_left: 11, too_big: false },
        { from: "Thera", from_sig: "BVC-627", to: exit, hub: "thera", size: "L", hours_left: 14, too_big: false },
      ],
    },
    closed: false,
    warnings: [{ kind: "camp", system: camp, kills: 3, ago_min: 14, away: 0 }],
    avoided: [], eve: null,
  };
  // Live numbers for the region on screen: invented, the same every run.
  const live = { k: {}, j: { [DEEP]: { h1: 2, h6: 5 }, [HOME]: { h1: 0, h6: 2 } } };
  for (const s of regionMap(kByName[K_HERE].regionID).systems) {
    const h = [...s.name].reduce((a, c) => (a * 31 + c.charCodeAt(0)) % 997, 7);
    live.k[s.name] = { npc: s.security < 0.45 ? h % 140 : h % 12, deaths: h % 5 === 0 ? (h % 4) + 1 : 0, jumps: 10 + (h % 160) };
  }
  live.k[K_HERE] = { npc: 4, deaths: 3, jumps: 187 };

  // ---- copies ------------------------------------------------------------------------------------
  const dscanCopy = { character: "Your main", system: HOME, at: T0 - 40_000, copy: demo.dscan.copy, dscan: demo.dscan.report };
  const probeCopy = { character: "Your main", system: HOME, at: T0 - 95_000, copy: demo.probes.copy, new_ids: ["XHD-260", "PLO-731", "WDE-054"] };

  const pilot = (name, corp, alliance, stats, more = {}) => ({ name, id: 91000000 + Number(name.slice(-2)) || null, own: false, corp, alliance, stats, state: "done", wh: false, ...more });
  const ORG_NAMES = { [CORP.blue]: ["Guide Sample Industries", "GSMP"], [CORP.other]: ["Guide Example Traders", "GEXT"] };
  const org = (id, npc = false) =>
    npc ? { id, name: "State War Academy", ticker: "SWA", npc: true } : { id, name: groups[id]?.name ?? ORG_NAMES[id][0], ticker: groups[id]?.ticker ?? ORG_NAMES[id][1], npc: false };
  const hunters = org(CORP.hunt), hunterAlly = { id: ALLY.hunt, name: "Guide Example Alliance", ticker: "GEXA", npc: false };
  const whCorp = org(CORP.wh), blueCorp = org(CORP.blue), npcCorp = org(1000167, true);
  const localPilots = [
    pilot("Example Pilot 01", hunters, hunterAlly, { kills: 412, losses: 31, danger: 88, dangerous: true }),
    pilot("Example Pilot 02", hunters, hunterAlly, { kills: 230, losses: 40, danger: 74, dangerous: true }),
    pilot("Example Pilot 03", hunters, hunterAlly, { kills: 96, losses: 22, danger: 61, dangerous: true }),
    pilot("Example Pilot 04", whCorp, null, { kills: 154, losses: 60, danger: 47, dangerous: false }, { wh: true }),
    pilot("Example Pilot 05", whCorp, null, { kills: 38, losses: 19, danger: 33, dangerous: false }, { wh: true }),
    pilot("Example Pilot 06", blueCorp, null, { kills: 12, losses: 9, danger: 20, dangerous: false }),
    pilot("Example Pilot 07", npcCorp, null, { kills: 0, losses: 3, danger: 0, dangerous: false }),
    pilot("Example Pilot 08", npcCorp, null, { kills: 2, losses: 1, danger: 10, dangerous: false }),
    pilot("Example Pilot 09", org(CORP.other), null, { kills: 7, losses: 14, danger: 12, dangerous: false }),
    pilot("Example Pilot 10", org(CORP.other), null, null, { state: "waiting" }),
    { name: "Your main", id: Number(ID.main), own: true, corp: blueCorp, alliance: null, stats: null, state: "done", wh: false },
  ];
  const localCopy = { character: "Your main", system: K_HERE, at: T0 - 70_000, copy: { kind: "local", pilots: localPilots.map((p) => p.name) } };
  const localView = { character: "Your main", at: localCopy.at, offline: false, pilots: localPilots, busy: false, esi_failed: false, zkill_failed: false, stats_for: 9 };
  const kThreat = {
    systems: { [K_HERE]: { level: "danger", reasons: [{ kind: "dangerous_in_local", n: 3, from_killers: 3 }, { kind: "kills", n: 3 }], corps: [{ corp: CORP.hunt, alliance: ALLY.hunt, kills: 3, in_local: 3 }], recent: [] } },
    groups, ships,
  };

  // ---- intel (scene B) -----------------------------------------------------------------------------
  const one = near(1), three = near(3), two = near(2);
  const intel = [
    { id: 3, at: T0 - 50_000, channel: "Guide Intel", reporter: "Example Scout 01", text: `${one} +3 loki sabre`, clear: false, count: 3, ships: [["Loki", 1], ["Sabre", 1]], tags: [], spots: [{ system: one, jumps: 1, character: "Your main", main: true }], quiet: false },
    { id: 2, at: T0 - 4 * MIN, channel: "Guide Intel", reporter: "Example Scout 02", text: `${three} gate camp, 2x stratios`, clear: false, count: null, ships: [["Stratios", 2]], tags: ["camp"], spots: [{ system: three, jumps: 3, character: "Your main", main: true }], quiet: false },
    { id: 1, at: T0 - 8 * MIN, channel: "Guide Intel", reporter: "Example Scout 01", text: `${two} clr`, clear: true, count: null, ships: [], tags: [], spots: [{ system: two, jumps: 2, character: "Your main", main: true }], quiet: false },
  ];

  // ---- answers shared by most pages ------------------------------------------------------------------
  const base = (s, more = {}) => ({
    load_settings: s, fits_now: FITS, presence_now: {}, friends_now: { "Your main": { pilots: [], corps: [CORP.blue], alliances: [] } },
    threat_now: { systems: {}, groups, ships }, intel_now: [], latest_copies: [], local_views: [], live_now: live,
    discord_invite: "https://discord.gg/Duzc7TpXwZ", ...more,
  });
  const ready = (more = {}) => ({
    version: VERSION, logs_dir: "C:\\Users\\Pilot\\Documents\\EVE\\logs", logs_found: true, characters: ["Your hauler", "Your main", "Your scout"],
    clients: 3, at_selection: 0, fill_screen: 0, tracking: true, voice_missing: [], wh_groups_problem: null, site_guide_problem: null, rykki_problem: null,
    online: true, updated: null, ...more,
  });
  const folders = [
    { which: "logs", path: "C:\\Users\\Pilot\\Documents\\EVE\\logs", custom: false, restart: false, ok: true, status: "✓ found automatically · Chatlogs and Gamelogs present" },
    { which: "trips", path: "C:\\Users\\Pilot\\AppData\\Roaming\\app.vigil.overlay\\trips", custom: false, restart: false, ok: null, status: null },
    { which: "exports", path: "C:\\Users\\Pilot\\Documents\\Vigil\\exports", custom: false, restart: false, ok: null, status: null },
  ];
  const settingsAnswers = (s) => base(s, {
    sso_view: { available: true, waiting_for: null, message: null }, app_version: VERSION,
    site_guide_version: `expo-catalog ${String(guide.meta.sourceCommit ?? "").slice(0, 8)} (${String(guide.meta.sourceBuiltAt ?? "").slice(0, 10)})`,
    privacy_text: privacy, folders, chat_channels: ["Guide Intel", "Guide Fleet"],
    voice_info: { voices: [["artaius", "ARTAIUS", true], ["odette", "ODETTE", true]], missing: [], clips: alerts.map((c) => ({ id: c.id, text: c.text })), devices: ["Speakers", "Headset"] },
  });

  // ---- the pictures ----------------------------------------------------------------------------------
  const settingsShot = (name, section, alt, s = settings(), markers = []) => ({
    name, page: "settings", size: [760, 4200], answers: settingsAnswers(s), events: [["vigil-update", kUpdate()]], clip: `#s-${section}`, pad: 12, markers, alt,
  });
  const contextShot = (name, answers, events, more = {}) => ({ name, page: "context", size: [400, 640], answers, events, clip: "#panel", pad: 0, ...more });

  return {
    T0,
    facts: { HOME, OUT, DEEP, K_HERE, DEST, camp, entry, exit, one, two, three, gateJumps: gateRoute.jumps, scJumps: scRoute.jumps },
    shots: [
      // 4. First start
      { name: "startup-ready", page: "startup", size: [560, 590], answers: base(settings(), { ready_check: ready() }), clip: null,
        alt: "Vigil's start-up screen: every READY CHECK line has a green tick" },
      { name: "startup-warnings", page: "startup", size: [560, 590], answers: base(settings(), { ready_check: ready({ logs_found: false, characters: [], clients: 0 }) }), clip: null,
        alt: "The start-up screen with three warnings: EVE log folder not found, no characters in the last 26 hours, no EVE client running" },

      // 5. The overlay
      { name: "overlay-tiles", page: "overlay", size: [420, 330], answers: base(settings({ tile_scale: { "Your main": 1.2, "Your hauler": 1.2, "Your scout": 1.2 } }), {
          threat_now: { systems: { [K_HERE]: { level: "quiet", reasons: [], corps: [], recent: [] }, [cameFrom.at(-2)]: { level: "quiet", reasons: [], corps: [], recent: [] }, [HAULER_AT]: { level: "active", reasons: [], corps: [], recent: [] } }, groups, ships },
          intel_now: [{ ...intel[0], spots: [{ system: one, jumps: 1, character: "Your scout", main: false }] }],
        }),
        events: [["vigil-update", { ...kUpdate("Your main"), tiles: [
          tile("Your main", K_HERE, "Astero"),
          tile("Your hauler", HAULER_AT, "Epithal", { colour: "orange", tackle: "POINTED", lights: { ...NO_LIGHTS, scram: true } }),
          tile("Your scout", cameFrom.at(-2), "Heron"),
        ] }]],
        clip: null, freeze: true,
        alt: "Three character tiles stacked: Your main green and clear in a quiet system, with the buttons; Your hauler orange and pointed in an active system, with the scram light on; Your scout with a red INTEL 1J tag" },
      { name: "main-tile", page: "overlay", size: [780, 250], answers: base(settings({ locked: false, mapper_url: "https://mapper.example.org/your-map", websites: tileWebsites(), tile_scale: { "Your main": 2 } })),
        events: [["vigil-update", { ...kUpdate(null), tiles: [tile("Your main", K_HERE, "Astero")] }]],
        clip: null, freeze: true, markerSize: 15,
        markers: [
          { sel: ".tile.main .controls button:nth-child(1)", n: 1, at: "corner" },
          { sel: ".tile.main .controls button:nth-child(2)", n: 2, at: "corner" },
          { sel: ".tile.main .controls button:nth-child(3)", n: 3, at: "corner" },
          { sel: ".tile.main .controls button:nth-child(4)", n: 4, at: "corner" },
          { sel: ".tile.main .controls button:nth-child(5)", n: 5, at: "corner" },
          { sel: ".tile.main .controls button:nth-child(6)", n: 6, at: "corner" },
          { sel: ".tile.main .quit", n: 7, at: "right" },
          { sel: ".tile.main .map-tab", n: 8, at: "top" },
          { sel: ".tile.main .grip", n: 9, at: "bottom" },
          { sel: ".tile.main .site-tab:nth-child(3)", n: 10, at: "right" },
        ],
        alt: "The main tile, shown larger, with numbered markers: 1 to 6 the six buttons, 7 the power button, 8 the MAP tab first on its top edge, 9 the resize grip, 10 the two website tabs after it" },

      // 6. Settings, one picture per section
      settingsShot("settings-sign-in", "sso", "Settings, EVE sign-in: Your main is signed in, the two alts each have a SIGN IN button"),
      settingsShot("settings-characters", "chars", "Settings, Characters: three characters, Your main marked MAIN, each with a tile switch"),
      settingsShot("settings-look", "look", "Settings, Overlay look: opacity sliders, No flashing, the show and hide hotkey, Hide when EVE is not in front, tile and text size resets"),
      settingsShot("settings-voice", "voice", "Settings, Voice: ARTAIUS chosen, and the spoken alerts table with a MAIN and an ALTS switch for each alert"),
      settingsShot("settings-intel", "intel", "Settings, Intel: one intel channel picked, danger zone 5 jumps, the default clear and ignore words", settings({ intel_channels: ["Guide Intel"] })),
      settingsShot("settings-dscan", "local", "Settings, D-Scan: one friendly tag", settings({ friendly_tags: ["GSMP"] })),
      settingsShot("settings-mapper", "mapper", "Settings, External Mapper: a Mapper URL is set", settings({ mapper_url: "https://mapper.example.org/your-map" })),
      settingsShot("settings-websites", "websites", "Settings, External Websites: the tab preview, Website 1 with its address, letters MAP and cyan, Website 2 with letters from its address, Websites 3 and 4 empty", settings({ websites: someWebsites() })),
      settingsShot("settings-fits", "fits", "Settings, Fits: assumed skill level IV"),
      settingsShot("settings-files", "files", "Settings, Files and data: the EVE log folder found automatically, the trip log and exports folders, CLEAR TRIP LOG and CLEAR WEBSITE SIGN-INS"),
      settingsShot("settings-about", "about", "Settings, About: the version, the Online features switch, Privacy, the Setup guide link, Discord, Licences and the Fenris Creations notice"),

      // 7. Everyday use: the context window
      contextShot("context-here", base(settings(), { threat_now: homeThreat, system_brief: brief(HOME) }), [["vigil-update", chainUpdate()]],
        { alt: `The context window's HERE tab in ${HOME}: a C3 Black Hole, THREAT ACTIVE with its reasons, corporations seen and last kills, kills from zKillboard, the static, the effect and the system` }),
      contextShot("context-dscan", base(settings(), { threat_now: homeThreat, latest_copies: [dscanCopy], system_brief: brief(HOME) }), [["vigil-update", chainUpdate()]],
        { alt: "The D-SCAN tab: 9 ships on scan, roles, signals of interest (an interdictor, strategic cruisers, a covert hunter, logistics), combat probes, and the assessment: tackle gang, threat HIGH" }),
      contextShot("context-local", base(settings(), { threat_now: kThreat, latest_copies: [localCopy], local_views: [localView] }), [["vigil-update", kUpdate()]],
        { alt: "The LOCAL tab: 11 in local, 3 dangerous, 2 in wormhole groups, 1 blue; the corporations, then each pilot with kills and danger" }),
      contextShot("context-probes", base(settings(), { threat_now: homeThreat, latest_copies: [probeCopy], site_cards: siteCards(demo.probes.copy.sigs.map((s) => s.name).filter(Boolean), "c3") }), [["vigil-update", chainUpdate()]],
        { actions: `document.querySelector('[data-site$="QRV-482"]')?.click();`, alt: "The PROBES tab: six signatures by type, new ones marked, a relic site's card open with its waves, and two anomalies" }),
      contextShot("context-intel", base(settings({ intel_channels: ["Guide Intel"] }), { threat_now: kThreat, intel_now: intel }), [["vigil-update", kUpdate()]],
        { actions: `document.querySelector('[data-tab="intel"]').click();`, alt: "The INTEL tab: a report one jump away in red, a camp three jumps away in amber, and a clear in green" }),
      contextShot("share", base(settings(), { threat_now: homeThreat, latest_copies: [dscanCopy] }), [["vigil-update", chainUpdate()]],
        { clip: "#panel", crop: { top: 0, height: 120 }, actions: `document.querySelector('button[data-share="link"]').click();`,
          markers: [{ sel: 'button[data-share="link"]', n: 1, at: "bottom" }, { sel: 'button[data-share="hide"]', n: 2, at: "bottom" }, { sel: 'button[data-share="summary"]', n: 3, at: "bottom" }],
          alt: "The top of the D-SCAN tab after a click on SHARE: the header says LINK COPIED; markers on 1 SHARE, 2 hide system, 3 COPY SUMMARY" }),

      // 7. Everyday use: the travel window
      { name: "travel-jspace", page: "travel", size: [560, 400], answers: base(settings({ travel_open: true }), { threat_now: homeThreat }), events: [["vigil-update", chainUpdate()]], clip: "#panel",
        alt: `The travel window in J-space: the chain from ${OUT} into ${HOME} and on to ${DEEP}, START on each character's first system, statics not visited yet as dashed boxes, and a kills badge` },
      { name: "travel-kspace", page: "travel", size: [700, 500], answers: base(settings({ travel_open: true, travel_dest: DEST }), { threat_now: kThreat, route: routeAnswer, region_map: regionMap(kByName[K_HERE].regionID) }),
        events: [["vigil-update", kUpdate()]], clip: "#panel",
        alt: `The travel window in known space: the Black Rise region map with NPC kills as circles, the route to ${DEST} with a camp warning, and a Thera shortcut offered` },
    ],
  };
}
