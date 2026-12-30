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
import { roomAbove, roomRight, siteTabs, tabHitRect, tabRow } from "./sitetabs";
import { INSET, ZOOM_DELAY_MS, aspectOf, freeSpot, pictureOpacity, pilotChoice, smallestSize, zoomRect, type Box, type Side } from "./preview";
import { TileView, type TileHandlers, type TilePreview } from "./tile";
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
const OWN = ["layout", "locked", "voice", "main", "tile_scale", "position", "free_positions", "preview_pilots"] as const;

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


// ---- client previews (docs/design/CLIENT_PREVIEW.md) -----------------------------------------------

/** Each running client's size (its client area), by character: the shape of its preview. The
 *  Rust side sends it only while client previews are on. */
let sizes: Record<string, [number, number]> = await invoke<Record<string, [number, number]>>("preview_sizes").catch(() => ({}));
void listen<Record<string, [number, number]>>("vigil-preview-sizes", ({ payload }) => {
  sizes = payload;
  render();
});

/** The preview the pointer is on (full brightness), and the zoom shown for it. */
let hovered: string | null = null;
let zoomTimer: number | undefined;
/** The zoom window's last request, sent again when the tile's look changes. */
let zoomed: { character: string; rect: number[]; from: number[]; opacity: number; look: { colour: string; front: boolean } } | null = null;

/** A character's preview: on, a running client of known shape, the pilot's side and size (the
 *  main's on top no smaller than 75%, so its tab row clears the power button). */
function previewFor(name: string, main: boolean): TilePreview | null {
  if (!settings.preview_on || name === WAITING || !tiles.length) return null;
  const size = sizes[name];
  if (!size) return null;
  const choice = pilotChoice(settings, name);
  const sideways = choice.side === "left" || choice.side === "right";
  return { side: choice.side, size: sideways ? 1 : Math.max(choice.size, smallestSize(choice.side, main)), aspect: aspectOf(size) };
}

/** A pilot's own side or size; the same as the settings' is no override. */
function setPilotPreview(name: string, change: { side?: Side; size?: number }, done = true): void {
  const pilots = { ...(settings.preview_pilots ?? {}) };
  const own = { ...(pilots[name] ?? {}), ...change };
  if (own.side === settings.preview_side) delete own.side;
  if (own.size !== undefined && Math.abs(own.size - (settings.preview_size ?? 1)) < 0.001) delete own.size;
  if (own.side === undefined && own.size === undefined) delete pilots[name];
  else pilots[name] = own;
  settings.preview_pilots = pilots;
  if (done) save();
  render();
}

function stopZoom(): void {
  clearTimeout(zoomTimer);
  if (zoomed) {
    zoomed = null;
    void invoke("preview_zoom", { zoom: null });
  }
}

/** The look the zoom window's frame copies from the tile. */
function zoomLook(name: string): { colour: string; front: boolean } {
  return { colour: tiles.find((t) => t.character === name)?.colour ?? "green", front: name === front };
}

/** After the hover delay: the preview, bigger, in its own window (nothing in the layout moves). */
async function startZoom(name: string): Promise<void> {
  const factor = settings.preview_zoom ?? 3;
  const view = views.get(name);
  if (hovered !== name || !(factor > 1) || !view || view.preview.hidden || !view.side) return;
  const [at, scale, monitor] = await Promise.all([win.outerPosition(), win.scaleFactor(), currentMonitor()]);
  if (hovered !== name || !monitor || !view.side) return;
  const r = view.preview.getBoundingClientRect();
  const i = INSET * Number(view.el.style.zoom || "1");
  const picture = { x: at.x + (r.left + i) * scale, y: at.y + (r.top + i) * scale, w: (r.width - 2 * i) * scale, h: (r.height - 2 * i) * scale };
  const area = monitor.workArea;
  const work = { x: area.position.x, y: area.position.y, w: area.size.width, h: area.size.height };
  const rect = zoomRect(picture, view.side, factor, work, INSET * scale);
  if (!rect) return;
  zoomed = {
    character: name,
    rect: [rect.x, rect.y, rect.w, rect.h],
    from: [r.left, r.top, r.width, r.height],
    opacity: pictureOpacity(settings.preview_opacity, true, false),
    look: zoomLook(name),
  };
  void invoke("preview_zoom", { zoom: zoomed });
}

// The pointer left the zoomed preview (the Rust side saw it): shrink back, full brightness off.
void listen("vigil-preview-unzoom", () => {
  zoomed = null;
  hovered = null;
  clearTimeout(zoomTimer);
  render();
});

/** Tells the Rust side where each picture goes (inside its frame) and how opaque; Windows draws
 *  them. None while stepped aside or with previews off. */
let lastPreviews = "";
function reportPreviews(): void {
  const list: { character: string; rect: number[]; opacity: number }[] = [];
  if (!aside && settings.preview_on) {
    for (const [name, view] of views) {
      if (view.preview.hidden) continue;
      const r = view.preview.getBoundingClientRect();
      const i = INSET * Number(view.el.style.zoom || "1");
      const dimmed = view.el.matches(".docked:not(.red):not(.orange)");
      list.push({
        character: name,
        rect: [r.left + i, r.top + i, r.width - 2 * i, r.height - 2 * i].map((v) => Math.round(v * 100) / 100),
        opacity: Math.round(pictureOpacity(settings.preview_opacity, hovered === name, dimmed) * 1000) / 1000,
      });
    }
  }
  const key = JSON.stringify(list);
  if (key !== lastPreviews) {
    lastPreviews = key;
    void invoke("set_previews", { list });
  }
  if (!list.length || (zoomed && !list.some((p) => p.character === zoomed!.character))) stopZoom();
}

/** The Mapper URL is usable (the Rust side checks it the same way). */
const mapperReady = () => /^https:\/\/[^\s/]+/.test((settings.mapper_url ?? "").trim());
/** The External Websites tabs that show (a website with a usable address). */
const shownSites = () => siteTabs(settings.websites);
/** How many tabs the main tile's row holds: MAP (with a Mapper URL) and the websites. */
const shownTabs = () => tabRow(mapperReady(), false, shownSites()).length;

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
  // The MAP tab (first on top of the main tile, only with a Mapper URL set): opens or closes the
  // External Mapper.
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
  previewHover(name, on) {
    if (on) {
      hovered = name;
      stopZoom();
      zoomTimer = window.setTimeout(() => void startZoom(name), ZOOM_DELAY_MS);
    } else if (hovered === name) {
      hovered = null;
      stopZoom();
    }
    reportPreviews();
  },
  previewSide(name, side) {
    setPilotPreview(name, { side });
  },
  previewSize(name, size, done) {
    setPilotPreview(name, { size }, done);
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
      preview: previewFor(s.character, s.character === main),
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
  box.classList.toggle("has-tabs", shownTabs() > 0);
  if (free) placeFreeTiles(ordered.map((s) => s.character), main);
  else clearFreePlacement();
  if (zoomed) {
    const look = zoomLook(zoomed.character);
    if (look.colour !== zoomed.look.colour || look.front !== zoomed.look.front) {
      zoomed.look = look;
      void invoke("preview_zoom", { zoom: zoomed });
    }
  }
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

/** How far a tile's client preview reaches past the tile on each side, in window px (the
 *  tile's own --pv-* room times its zoom; none without a preview). */
function previewRoom(el: HTMLElement): { top: number; right: number; bottom: number; left: number } {
  const z = Number(el.style.zoom || "1");
  const v = (name: string) => (parseFloat(el.style.getPropertyValue(name)) || 0) * z;
  return { top: v("--pv-t"), right: v("--pv-r"), bottom: v("--pv-b"), left: v("--pv-l") };
}

/** Places each tile with its preview as one unit: units never overlap (the gap stays EDGE). */
function placeFreeTiles(names: string[], main: string | undefined): void {
  const placed: Box[] = [];
  const fresh: string[] = [];
  for (const name of names) {
    const el = views.get(name)!.el;
    const r = el.getBoundingClientRect();
    const g = previewRoom(el);
    const saved = settings.free_positions[name];
    if (!saved) {
      fresh.push(name);
      continue;
    }
    let [x, y] = saved;
    if (covered) {
      // Keep the whole unit on the screen (the screen may have changed since it was saved).
      x = Math.min(Math.max(g.left, x), Math.max(g.left, innerWidth - r.width - tabRoom(name, main) - g.right));
      y = Math.min(Math.max(topRoom(name, main) + g.top, y), Math.max(0, innerHeight - r.height - g.bottom));
    }
    moveTo(el, x, y);
    placed.push({ x: x - g.left, y: y - g.top, w: r.width + tabRoom(name, main) + g.left + g.right, h: r.height + g.top + g.bottom });
  }
  // A tile seen for the first time goes (with its preview) in the first free spot along the top.
  for (const name of fresh) {
    const el = views.get(name)!.el;
    const r = el.getBoundingClientRect();
    const g = previewRoom(el);
    const w = r.width + tabRoom(name, main) + g.left + g.right;
    const spot = freeSpot(placed, w, r.height + g.top + g.bottom, { x: EDGE, y: Math.max(EDGE, topRoom(name, main)) }, EDGE, covered ? innerWidth : null);
    const x = spot.x + g.left;
    const y = spot.y + g.top;
    moveTo(el, x, y);
    placed.push(spot);
    if (name !== WAITING && covered) {
      settings.free_positions[name] = [Math.round(x), Math.round(y)];
      save();
    }
  }
}

/** Room the main tile needs on its right ("free" layout): the corner power button's. */
function tabRoom(name: string, main: string | undefined): number {
  if (name !== main) return 0;
  return roomRight() * (settings.tile_scale[name] ?? 1);
}

/** Room the main tile needs above it ("free" layout): the tab row slid out (MAP or a website),
 *  or the corner power button. */
function topRoom(name: string, main: string | undefined): number {
  if (name !== main) return 0;
  return roomAbove(shownTabs()) * (settings.tile_scale[name] ?? 1);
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
  const g = previewRoom(el);
  const move = (m: MouseEvent) => {
    const x = Math.min(Math.max(g.left, m.clientX - dx), Math.max(g.left, innerWidth - r.width - room - g.right));
    const y = Math.min(Math.max(above + g.top, m.clientY - dy), Math.max(0, innerHeight - r.height - g.bottom));
    settings.free_positions[name] = [Math.round(x), Math.round(y)];
    moveTo(el, x, y);
    reportPreviews();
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
  reportPreviews();
  if (!shown) await place();
}

// ---- what sticks out of the main tile -------------------------------------------------------------

/** Tells the Rust side where the tiles, the main's tabs (MAP and websites), its corner power
 *  button and the quit question are; clicks elsewhere pass to EVE. A tab counts at its slid-out
 *  size while the pointer is on it (sitetabs.ts tabHitRect). */
let lastRects = "";
function reportHitRects(): void {
  let parts: number[][];
  if (aside) parts = [];
  else if (draggingTile) parts = [[0, 0, innerWidth, innerHeight]];
  else
    parts = [...box.querySelectorAll<HTMLElement>(".tile, .tile.main .site-tab, .tile.main .quit, .tile.main .quit-ask:not([hidden]), .tile .preview:not([hidden]), .tile .pv-arrow:not([hidden]), .tile .pv-grip:not([hidden])")].map((el) => {
      const r = el.getBoundingClientRect();
      // A tab (MAP or a website) slides up from the edge: its full height while the pointer is on it.
      if (el.classList.contains("site-tab")) {
        const zoom = Number((el.closest(".tile") as HTMLElement).style.zoom || "1");
        return tabHitRect(r, el.matches(":hover"), zoom);
      }
      return [r.left, r.top, r.width, r.height].map((v) => Math.round(v));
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


// The tabs on top (MAP and websites) slide up under the pointer: their click areas follow (and
// shrink back after).
for (const type of ["mouseover", "mouseout", "transitionend"]) {
  box.addEventListener(type, (e) => {
    if ((e.target as Element).closest(".site-tab")) requestAnimationFrame(reportHitRects);
  });
}

render();
