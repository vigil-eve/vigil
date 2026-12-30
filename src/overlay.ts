// Overlay window: one tile per character, kept in step with the Rust log loop.
//
// Layouts: "row" and "column" keep the window just around the tiles (dragging a tile moves the
// window). "free" makes the window cover the screen's work area and places each tile on its
// own; clicks pass through everywhere except on the tiles (see set_hit_rects).

import { invoke } from "@tauri-apps/api/core";
import { LogicalSize, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/dpi";
import { listen } from "@tauri-apps/api/event";
import { currentMonitor, getCurrentWindow } from "@tauri-apps/api/window";
import { mainName } from "./common";
import { calloutClip, say, wordClip } from "./sounds";
import { applyLook } from "./panel";
import { siteTabs } from "./sitetabs";
import { TileView, type TileHandlers } from "./tile";
import { busy, UpdateWord } from "./updateword";
import type { FitStats, IntelReport, Layout, Presence, Settings, ThreatView, TileState, Update } from "./types";

const win = getCurrentWindow();
const box = document.getElementById("tiles")!;
const views = new Map<string, TileView>();
let settings: Settings = await invoke<Settings>("load_settings");
/** Each character's copied fit, worked out (Rust keeps them; "vigil-fits" on a change). */
let fits: Record<string, FitStats> = await invoke<Record<string, FitStats>>("fits_now");
settings.free_positions ??= {};
settings.signed_in ??= {};
/** What ESI says about signed-in characters, by character ID ("vigil-presence" on a change). */
let presence: Record<string, Presence> = await invoke<Record<string, Presence>>("presence_now");
/** Threat level per system ("vigil-threat" on a change). */
let threat: ThreatView = await invoke<ThreatView>("threat_now");
let tiles: TileState[] = [];
let front: string | null = null;
let aside = false;
let shown = false;
/** "free" layout: the window covers the work area (until then, positions are not clamped). */
let covered = false;
/** A tile is being dragged in the "free" layout: the whole window takes the pointer. */
let draggingTile = false;

/** Shown until a character's logs appear, so the main controls (and Quit) are reachable. */
const WAITING = "Waiting for EVE";
const waitingState = (): TileState => ({
  character: WAITING,
  character_id: null,
  colour: "green",
  lights: { scram: false, ecm: false, neut: false, bubble: false },
  tackle: null,
  ship: null,
  activity: [],
  combat: null,
  hp: null,
  in_fight: false,
  system: "Log in a character",
  word: null,
});

const NEXT_LAYOUT: Record<Layout, Layout> = { row: "column", column: "free", free: "row" };
/** Space kept between a free tile and the screen edge, and between new tiles. */
const EDGE = 8;

// ---- settings ---------------------------------------------------------------------------------

/** The settings this window owns; it sends only these (the travel and context windows send
 *  their own). */
const OWN = ["layout", "locked", "voice", "main", "tile_scale", "position", "free_positions"] as const;

let saveTimer: number | undefined;
function save(): void {
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    saveTimer = undefined;
    const patch = Object.fromEntries(OWN.map((k) => [k, settings[k]]));
    void invoke("update_settings", { patch });
  }, 300);
}

// Any change (other windows, the settings window: main, tile switches, placement, look). Our own
// fields keep this window's values while a save of ours is waiting.
void listen<Settings>("vigil-settings", ({ payload }) => {
  const mine = saveTimer !== undefined ? Object.fromEntries(OWN.map((k) => [k, settings[k]])) : {};
  settings = { ...payload, ...mine, signed_in: payload.signed_in ?? {} };
  applyLook(settings, "tiles_opacity");
  render();
});
applyLook(settings, "tiles_opacity");

void listen<Record<string, Presence>>("vigil-presence", ({ payload }) => {
  presence = payload;
  render();
});

void listen<ThreatView>("vigil-threat", ({ payload }) => {
  threat = payload;
  render();
});

/** A verified update downloaded and waiting (version only): UPDATE READY and the power dot. */
const update = new UpdateWord();
void invoke<string | null>("update_waiting").then((v) => {
  update.set(v ?? null);
  render();
}).catch(() => {});
void listen<string | null>("vigil-update-ready", ({ payload }) => {
  update.set(payload ?? null);
  render();
});


/** The Mapper URL is usable (the Rust side checks it the same way). */
const mapperReady = () => /^https:\/\/[^\s/]+/.test((settings.mapper_url ?? "").trim());
/** The External Websites tabs that show (a website with a usable address). */
const shownSites = () => siteTabs(settings.websites);

// ---- tiles --------------------------------------------------------------------------------------

const handlers: TileHandlers = {
  makeMain(name) {
    settings.main = name;
    save();
    render();
  },
  gear() {
    settings.settings_open = !settings.settings_open;
    void invoke("update_settings", { patch: { settings_open: settings.settings_open } });
    render();
  },
  quit() {
    void invoke("quit");
  },
  hitAreasChanged() {
    reportHitRects();
  },
  layout() {
    void changeLayout(NEXT_LAYOUT[settings.layout] ?? "row");
  },
  travel() {
    settings.travel_open = !settings.travel_open;
    void invoke("update_settings", { patch: { travel_open: settings.travel_open } });
    render();
  },
  context() {
    settings.context_open = !settings.context_open;
    void invoke("update_settings", { patch: { context_open: settings.context_open } });
    render();
  },
  // The edge tab (shown only with a Mapper URL set): opens or closes the External Mapper.
  mapper() {
    if (mapperReady()) void invoke("update_settings", { patch: { mapper_open: !settings.mapper_open } });
  },
  // An External Websites tab: opens or closes that website's window.
  website(index) {
    const w = settings.websites?.[index];
    if (w) void invoke("update_website", { index, patch: { open: !w.open } });
  },
  lock() {
    settings.locked = !settings.locked;
    save();
    render();
  },
  sound() {
    settings.voice = !settings.voice;
    save();
    render();
  },
  fitWord(name, word) {
    const clip = wordClip(word);
    if (clip) speak(name, clip);
  },
  scale(name, scale, done) {
    settings.tile_scale[name] = scale;
    if (done) save();
    render();
  },
  drag(name, press) {
    if (settings.layout === "free") dragTile(name, press);
    else void win.startDragging();
  },
  select(name) {
    // Focus change only; nothing is sent to the client. Fails quietly if it just closed.
    if (name !== WAITING && name !== front) invoke("switch_to", { character: name }).catch(() => {});
  },
};

/** Intel reports within the danger zone (milestone 6), newest first. */
let intel: IntelReport[] = [];
void invoke<IntelReport[]>("intel_now").then((list) => {
  intel = list;
  render();
});
void listen<IntelReport[]>("vigil-intel", ({ payload }) => {
  intel = payload;
  render();
});

/** The nearest hostile report about a character, for its tile's tag (clear reports give none). */
function intelFor(character: string): { jumps: number; title: string } | undefined {
  let best: { jumps: number; title: string } | undefined;
  for (const r of intel) {
    if (r.clear) continue;
    for (const s of r.spots) {
      if (s.character !== character || (best && best.jumps <= s.jumps)) continue;
      const what = [r.count !== null ? `+${r.count}` : "", ...r.ships.map(([n, c]) => (c > 1 ? `${n} ×${c}` : n))].filter(Boolean).join(" · ");
      best = { jumps: s.jumps, title: `Intel: ${s.system}${what ? ` · ${what}` : ""}\n${r.reporter} › ${r.text}` };
    }
  }
  return best;
}

/** The main shown last: kept while the chosen main's client is not running, so the main does
 *  not jump when another client starts or closes. */
let shownMain: string | undefined;

/** Says a clip for a character: alone for the main, "Alt" + the clip for the others. Quiet
 *  while muted or stepped aside (no tile to show what it is about). */
function speak(character: string, clip: string): void {
  if (!settings.voice || aside) return;
  const main = shownMain ?? mainName(tiles.map((t) => t.character), settings.main ?? null);
  say(clip, character === main);
}

function render(): void {
  const states = tiles.length ? tiles : [waitingState()];
  const sites = shownSites();
  const names = states.map((t) => t.character);
  const main =
    settings.main && names.includes(settings.main)
      ? settings.main
      : shownMain && names.includes(shownMain) && shownMain !== WAITING
        ? shownMain
        : mainName(names, settings.main);
  shownMain = main;
  update.note(Date.now(), busy(tiles));
  // Tiles switched off in the settings window (never the main's: it holds the buttons).
  const hidden = new Set(settings.hidden_tiles ?? []);
  const ordered = states
    .filter((s) => s.character === main || !hidden.has(s.character))
    .sort((a, b) => (a.character === main ? -1 : b.character === main ? 1 : a.character.localeCompare(b.character)));

  for (const s of ordered) {
    let view = views.get(s.character);
    if (!view) {
      view = new TileView(s.character, handlers);
      views.set(s.character, view);
    }
    view.update({
      state: s,
      main: s.character === main,
      front: s.character === front,
      switchable: tiles.length > 0,
      locked: settings.locked,
      layout: settings.layout,
      voice: settings.voice,
      travelOpen: settings.travel_open,
      fit: s.character === WAITING ? undefined : (fits[s.character] ?? null),
      contextOpen: settings.context_open,
      settingsOpen: settings.settings_open,
      mapperSet: mapperReady(),
      mapperOpen: !!settings.mapper_open && mapperReady(),
      websites: sites,
      scale: settings.tile_scale[s.character] ?? 1,
      presence: s.character_id !== null ? presence[s.character_id] : undefined,
      threat: s.system && settings.online_features ? threat.systems[s.system]?.level : undefined,
      intel: intelFor(s.character),
      update: s.character === main ? update : null,
    });
  }
  for (const [name, view] of views) {
    if (!ordered.some((s) => s.character === name)) {
      view.el.remove();
      views.delete(name);
    }
  }


  // Re-append only when the order changed, so a drag in progress is not broken.
  const wanted = ordered.map((s) => views.get(s.character)!.el);
  const current = Array.from(box.children);
  if (wanted.length !== current.length || wanted.some((el, i) => el !== current[i])) {
    box.replaceChildren(...wanted);
  }
  const free = settings.layout === "free";
  box.className = free ? "free" : settings.layout === "column" ? "column" : "";
  box.style.setProperty("--main-zoom", String(settings.tile_scale[main ?? ""] ?? 1));
  box.classList.toggle("has-mapper", mapperReady());
  box.classList.toggle("has-sites", sites.length > 0);
  if (free) placeFreeTiles(ordered.map((s) => s.character), main);
  else clearFreePlacement();
  void fit();
}

// ---- the "free" layout: each tile anywhere --------------------------------------------------------

/** Chromium scales an element's own left/top by its CSS zoom (tiles are zoomed to resize). */
let zoomScalesOffsets: boolean | null = null;
function zoomFactorForOffsets(el: HTMLElement): number {
  if (zoomScalesOffsets === null) {
    const probe = document.createElement("div");
    probe.style.cssText = "position:absolute;left:10px;top:0;width:1px;height:1px;zoom:2";
    document.body.append(probe);
    zoomScalesOffsets = Math.round(probe.getBoundingClientRect().left) === 20;
    probe.remove();
  }
  return zoomScalesOffsets ? Number(el.style.zoom || "1") : 1;
}

/** Puts an element's top-left corner at (x, y) in window CSS pixels. */
function moveTo(el: HTMLElement, x: number, y: number): void {
  const z = zoomFactorForOffsets(el);
  el.style.left = `${x / z}px`;
  el.style.top = `${y / z}px`;
}

type Box = { x: number; y: number; w: number; h: number };
const overlaps = (a: Box, b: Box) => a.x < b.x + b.w + EDGE && b.x < a.x + a.w + EDGE && a.y < b.y + b.h + EDGE && b.y < a.y + a.h + EDGE;

function placeFreeTiles(names: string[], main: string | undefined): void {
  const placed: Box[] = [];
  const fresh: string[] = [];
  for (const name of names) {
    const el = views.get(name)!.el;
    const r = el.getBoundingClientRect();
    const saved = settings.free_positions[name];
    if (!saved) {
      fresh.push(name);
      continue;
    }
    let [x, y] = saved;
    if (covered) {
      // Keep the whole tile on the screen (the screen may have changed since it was saved).
      x = Math.min(Math.max(0, x), Math.max(0, innerWidth - r.width - tabRoom(name, main)));
      y = Math.min(Math.max(topRoom(name, main), y), Math.max(0, innerHeight - r.height));
    }
    moveTo(el, x, y);
    placed.push({ x, y, w: r.width + tabRoom(name, main), h: r.height });
  }
  // A tile seen for the first time goes in the first free spot along the top.
  for (const name of fresh) {
    const el = views.get(name)!.el;
    const r = el.getBoundingClientRect();
    const spot: Box = { x: EDGE, y: Math.max(EDGE, topRoom(name, main)), w: r.width + tabRoom(name, main), h: r.height };
    for (let guard = 0; guard < 50; guard++) {
      const hit = placed.find((p) => overlaps(spot, p));
      if (!hit) break;
      spot.x = hit.x + hit.w + EDGE;
      if (covered && spot.x + spot.w > innerWidth) {
        spot.x = EDGE;
        spot.y += spot.h + EDGE;
      }
    }
    moveTo(el, spot.x, spot.y);
    placed.push(spot);
    if (name !== WAITING && covered) {
      settings.free_positions[name] = [Math.round(spot.x), Math.round(spot.y)];
      save();
    }
  }
}

/** Room the main tile needs on its right ("free" layout): the widened mapper tab, or the corner
 *  power button. */
function tabRoom(name: string, main: string | undefined): number {
  if (name !== main) return 0;
  return Math.max(mapperReady() ? TAB_ROOM : 0, CORNER_ROOM) * (settings.tile_scale[name] ?? 1);
}

/** Room the main tile needs above it ("free" layout): the corner power button, or the website
 *  tabs slid out. */
function topRoom(name: string, main: string | undefined): number {
  if (name !== main) return 0;
  return Math.max(shownSites().length ? SITE_ROOM : 0, CORNER_ROOM) * (settings.tile_scale[name] ?? 1);
}

function clearFreePlacement(): void {
  for (const view of views.values()) {
    view.el.style.left = "";
    view.el.style.top = "";
  }
}

/** Moves one tile with the pointer (only that tile; the window stays put). */
function dragTile(name: string, press: MouseEvent): void {
  const el = views.get(name)?.el;
  if (!el) return;
  const r = el.getBoundingClientRect();
  const dx = press.clientX - r.left;
  const dy = press.clientY - r.top;
  draggingTile = true;
  reportHitRects();
  const room = tabRoom(name, shownMain);
  const above = topRoom(name, shownMain);
  const move = (m: MouseEvent) => {
    const x = Math.min(Math.max(0, m.clientX - dx), Math.max(0, innerWidth - r.width - room));
    const y = Math.min(Math.max(above, m.clientY - dy), Math.max(0, innerHeight - r.height));
    settings.free_positions[name] = [Math.round(x), Math.round(y)];
    moveTo(el, x, y);
  };
  const up = () => {
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", up);
    draggingTile = false;
    save();
    render();
  };
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", up);
}

/** Makes the window cover the work area of the screen it is on. */
async function cover(): Promise<void> {
  const monitor = await currentMonitor();
  if (!monitor) return;
  const area = monitor.workArea;
  await win.setPosition(new PhysicalPosition(area.position.x, area.position.y));
  await win.setSize(new PhysicalSize(area.size.width, area.size.height));
  lastSize = "";
  covered = true;
}

async function changeLayout(next: Layout): Promise<void> {
  const was = settings.layout;
  if (next === "free" && was !== "free") {
    // Start every tile exactly where it is now, so nothing jumps.
    const monitor = await currentMonitor();
    if (!monitor) return;
    const scale = monitor.scaleFactor;
    const at = await win.outerPosition();
    const ox = (at.x - monitor.workArea.position.x) / scale;
    const oy = (at.y - monitor.workArea.position.y) / scale;
    for (const [name, view] of views) {
      if (name === WAITING) continue;
      const r = view.el.getBoundingClientRect();
      settings.free_positions[name] = [Math.round(ox + r.left), Math.round(oy + r.top)];
    }
    settings.layout = "free";
    save();
    render();
    await cover();
    render();
    return;
  }
  settings.layout = next;
  save();
  if (was === "free") {
    // Back to the compact window, where it was before.
    covered = false;
    render();
    await fit();
    await placeCompact();
    return;
  }
  render();
}

// ---- window size and position -------------------------------------------------------------------

let lastSize = "";
async function fit(): Promise<void> {
  await new Promise(requestAnimationFrame);
  if (settings.layout !== "free") {
    const r = box.getBoundingClientRect();
    const w = Math.ceil(r.width);
    const h = Math.ceil(r.height);
    const key = `${w}x${h}`;
    if (key !== lastSize && w > 0 && h > 0) {
      lastSize = key;
      await win.setSize(new LogicalSize(w, h));
    }
  }
  reportHitRects();
  if (!shown) await place();
}

// ---- what sticks out of the main tile -------------------------------------------------------------

/** Room for the mapper tab beside the main tile (overlay.css: 20 px, scaled with the tile). */
const TAB_ROOM = 20;
/** The mapper tab's width when widened (overlay.css .mapper-tab:hover). */
const TAB_OPEN = 17;
/** The corner power button sticks out this far above and right of the main tile (scaled). */
const CORNER_ROOM = 10;
/** Room above the main tile for the website tabs slid out (overlay.css: 15 px tall, 1 px outside
 *  the border, 1 px for the glow; scaled with the tile). */
const SITE_ROOM = 17;
/** A website tab's height when slid out (sitetabs.css .site-tab:hover). */
const SITE_OPEN = 15;

/** Tells the Rust side where the tiles, the main's mapper tab, its corner power button and the
 *  quit question are; clicks elsewhere pass to EVE. The tab counts at its widened size while the
 *  pointer is on it. */
let lastRects = "";
function reportHitRects(): void {
  let parts: number[][];
  if (aside) parts = [];
  else if (draggingTile) parts = [[0, 0, innerWidth, innerHeight]];
  else
    parts = [...box.querySelectorAll<HTMLElement>(".tile, .tile.main.has-mapper .mapper-tab, .tile.main .site-tab, .tile.main .quit, .tile.main .quit-ask:not([hidden])")].map((el) => {
      const r = el.getBoundingClientRect();
      const zoom = Number((el.closest(".tile") as HTMLElement).style.zoom || "1");
      let w = r.width;
      if (el.classList.contains("mapper-tab") && el.matches(":hover")) {
        w = Math.max(w, TAB_OPEN * zoom);
      }
      // A website tab slides up from the tile's edge: its full height while the pointer is on it.
      if (el.classList.contains("site-tab") && el.matches(":hover")) {
        const h = Math.max(r.height, SITE_OPEN * zoom);
        return [r.left, r.bottom - h, w, h].map((v) => Math.round(v));
      }
      return [r.left, r.top, w, r.height].map((v) => Math.round(v));
    });
  const key = JSON.stringify(parts);
  if (key !== lastRects) {
    lastRects = key;
    void invoke("set_hit_rects", { rects: parts });
  }
}

/** The compact window's place: where the pilot left it, or top centre of the screen. */
async function placeCompact(): Promise<void> {
  if (settings.position) {
    await win.setPosition(new PhysicalPosition(settings.position[0], settings.position[1]));
    return;
  }
  const monitor = await currentMonitor();
  if (monitor) {
    const size = await win.outerSize();
    const x = monitor.position.x + Math.round((monitor.size.width - size.width) / 2);
    const y = monitor.position.y + Math.round(8 * monitor.scaleFactor);
    await win.setPosition(new PhysicalPosition(x, y));
  }
}

/** First show, once the tiles are laid out. */
async function place(): Promise<void> {
  shown = true;
  await placeCompact();
  if (settings.layout === "free") {
    await cover();
    render();
  }
  // Shown through Tauri; the window is never focusable, so EVE keeps focus.
  await invoke("show_overlay");
  // From now on, remember where the pilot puts the compact overlay.
  void win.onMoved(({ payload }) => {
    if (settings.layout === "free") return;
    settings.position = [payload.x, payload.y];
    save();
  });
}

// ---- updates from the log loop ------------------------------------------------------------------

void listen<Record<string, FitStats>>("vigil-fits", ({ payload }) => {
  fits = payload;
});

void listen<Update>("vigil-update", ({ payload }) => {
  tiles = payload.tiles;
  front = payload.front;
  if (payload.step_aside !== aside) {
    aside = payload.step_aside;
    document.body.classList.toggle("aside", aside);
  }
  for (const out of payload.outputs) {
    const clip = out.type === "callout" ? calloutClip(out.kind) : wordClip(out.word);
    if (clip) speak(out.character, clip);
  }
  render();
});


// The mapper tab widens and the website tabs slide up under the pointer: their click areas follow
// (and shrink back after).
for (const type of ["mouseover", "mouseout", "transitionend"]) {
  box.addEventListener(type, (e) => {
    if ((e.target as Element).closest(".mapper-tab, .site-tab")) requestAnimationFrame(reportHitRects);
  });
}

render();
