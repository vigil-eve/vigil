// Travel window: where the main character is and the path it took this run.
//
// Main in J-space: the chain every character grew this run (jspace.ts), as a top-down tree.
// Main in known space: the main's region drawn with CCP's 2D layout (kspace.ts).
// Both fit the window unless the pilot zooms or pans (until FIT, or the picture changes).
// After the main crosses between the two, the space it left shows in a mini view in the
// lower-left corner (spaces.ts), with swap and hide.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mainName } from "./common";
import { applyLook, panel, patch } from "./panel";
import { isJ } from "./jspace";
import { layoutRegion, secText, type RegionScene } from "./kspace";
import { chainScene, drawBoxes, drawRegion, esc, lineScene, NOTHING, show, Viewport, type Drawn, type Who } from "./mapdraw";
import { big, hide, mini, moveTo, START, swap, type Space, type Spaces } from "./spaces";
import type { IntelReport, LiveView, RegionMap, Route, RouteAnswer, RouteWarning, Settings, Shortcut, Stat, SystemInfo, TileState, Update } from "./types";

let settings: Settings = await invoke<Settings>("load_settings");
let update: Update | null = null;
let live: LiveView = { k: {}, j: {} };
/** Counts the live updates, so a drawing knows it is out of date. */
let liveVersion = 0;
/** Intel reports within the danger zone (milestone 6): rings on the map. */
let intel: IntelReport[] = [];
void invoke<IntelReport[]>("intel_now").then((list) => {
  intel = list;
  redraw();
});
void listen<IntelReport[]>("vigil-intel", ({ payload }) => {
  intel = payload;
  redraw();
});

const el = (id: string) => document.getElementById(id)!;
const title = el("title");
const pct = el("pct");
const view = el("view");
const empty = el("empty");
const others = el("others");
const stats = el("stats");
const miniBox = el("mini");
const miniTitle = el("mini-title");

const MINI_SIZE: [number, number] = [190, 130];
const MINI_MIN: [number, number] = [120, 80];
const STATE: Record<TileState["colour"], string> = { green: "#4fd08a", orange: "#f39a2b", red: "#ff5d50" };

// ---- settings this window owns: travel_open (close), travel_rect, travel_mini -------------------

void listen<Settings>("vigil-settings", ({ payload }) => {
  settings = payload;
  applyLook(settings, "travel_opacity");
  if (!resizingMini) sizeMini(settings.travel_mini ?? MINI_SIZE);
  draw();
});

// ---- views: zoom and pan ------------------------------------------------------------------------
const main = new Viewport(view, el("map"), el("world"), 24, pct);
main.bind("#mini, [data-zk]");

const small = new Viewport(el("mini-view"), el("mini-map"), el("mini-world"), 8);
small.bind("[data-zk]");
small.box.addEventListener("dblclick", () => {
  small.mode = "fit";
  small.fit();
});

el("zin").addEventListener("click", () => main.zoomMiddle(1.25));
// The trip log window (milestone 5): opens and closes from here.
el("trips").addEventListener("click", () => patch({ trips_open: !settings.trips_open }));
el("zout").addEventListener("click", () => main.zoomMiddle(1 / 1.25));
el("fit").addEventListener("click", () => {
  main.mode = "fit";
  main.fit();
});

// ---- the mini view: swap, hide, resize ----------------------------------------------------------

let spaces: Spaces = START;

el("mini-swap").addEventListener("click", () => {
  spaces = swap(spaces);
  redraw();
});
el("mini-close").addEventListener("click", () => {
  spaces = hide(spaces);
  redraw();
});
// The mini's header is not a place to pan the big view from.
el("mini-head").addEventListener("mousedown", (e) => e.stopPropagation());

let miniSize: [number, number] = MINI_SIZE;
function sizeMini([w, h]: [number, number]): void {
  const maxW = Math.max(MINI_MIN[0], view.clientWidth - 12);
  const maxH = Math.max(MINI_MIN[1], view.clientHeight - 12);
  miniSize = [Math.round(Math.min(maxW, Math.max(MINI_MIN[0], w))), Math.round(Math.min(maxH, Math.max(MINI_MIN[1], h)))];
  miniBox.style.width = `${miniSize[0]}px`;
  miniBox.style.height = `${miniSize[1]}px`;
  others.style.left = miniBox.hidden ? "10px" : `${miniSize[0] + 14}px`;
  if (small.mode !== "free") small.place();
}

let resizingMini = false;
el("mini-grip").addEventListener("mousedown", (e) => {
  if (e.button !== 0 || settings.locked) return;
  e.preventDefault();
  e.stopPropagation();
  resizingMini = true;
  const [x0, y0] = [e.clientX, e.clientY];
  const [w0, h0] = miniSize;
  // Anchored at the lower-left corner: the grip at the top-right grows it up and to the right.
  const move = (m: MouseEvent) => sizeMini([w0 + m.clientX - x0, h0 - (m.clientY - y0)]);
  const up = () => {
    resizingMini = false;
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", up);
    patch({ travel_mini: miniSize });
  };
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", up);
});

// ---- the window: move, resize, close ------------------------------------------------------------

const shell = panel({
  openKey: "travel_open",
  rectKey: "travel_rect",
  locked: () => settings.locked,
  minSize: [240, 160],
  resized: () => {
    sizeMini(settings.travel_mini ?? MINI_SIZE);
    if (main.mode !== "free") main.place();
  },
});

// ---- region maps, fetched once each -------------------------------------------------------------

/** Region ID → its scene; null when the region has no map (should not happen). */
const regions = new Map<number, RegionScene | null>();
const loading = new Set<number>();

function regionScene(id: number): RegionScene | null | undefined {
  if (regions.has(id)) return regions.get(id);
  if (!loading.has(id)) {
    loading.add(id);
    invoke<RegionMap | null>("region_map", { regionId: id })
      .then((r) => regions.set(id, r ? layoutRegion(r) : null))
      .catch(() => regions.set(id, null))
      .finally(() => {
        loading.delete(id);
        redraw();
      });
  }
  return undefined;
}

// ---- drawing ------------------------------------------------------------------------------------

/** "J-SPACE" or "K-SPACE · REGION". */
function spaceName(s: Space, systems: Record<string, SystemInfo>): string {
  if (s.kind === "j") return "J-SPACE";
  const name = regions.get(s.region)?.name ?? Object.values(systems).find((i) => i.region_id === s.region)?.region ?? "";
  return name ? `K-SPACE · ${name.toUpperCase()}` : "K-SPACE";
}

/** A region's map is loaded (or J-space, which needs nothing). */
const ready = (s: Space | null) => !s || s.kind === "j" || regionScene(s.region) !== undefined;

let lastKey = "";
function redraw(): void {
  lastKey = "";
  draw();
}

function draw(): void {
  document.body.classList.toggle("locked", settings.locked);
  el("trips").classList.toggle("lit", !!settings.trips_open);
  const tiles = update?.tiles ?? [];
  const mainChar = mainName(
    tiles.map((t) => t.character),
    settings.main,
  );
  const paths = update?.paths ?? {};
  const path = (mainChar && paths[mainChar]) || [];
  const systems = update?.systems ?? {};
  const current = path.at(-1)?.system;
  const info = current ? systems[current] : undefined;
  const inJ = !!current && isJ(current, systems);

  mainId = tiles.find((t) => t.character === mainChar)?.character_id ?? null;
  arrive(current, inJ);
  updateRoute(current, inJ);
  routeBar(mainChar, current, inJ);

  const now: Space | null = !current ? null : inJ ? { kind: "j" } : info ? { kind: "k", region: info.region_id } : null;
  spaces = moveTo(spaces, now);
  const bigSpace = big(spaces);
  const miniSpace = mini(spaces);
  title.textContent = bigSpace ? `TRAVEL · ${spaceName(bigSpace, systems)}` : "TRAVEL";
  // The known-space numbers toggle shows while a region is on screen.
  stats.hidden = !settings.online_features || (bigSpace?.kind !== "k" && miniSpace?.kind !== "k");
  for (const b of stats.querySelectorAll<HTMLButtonElement>("button")) b.classList.toggle("lit", b.dataset.stat === (settings.travel_stat ?? "npc"));

  const colourOf = (t: TileState) => (t.character === update?.front ? "#ffffff" : STATE[t.colour]);
  const chars = tiles.map((t) => ({ character: t.character, colour: colourOf(t) }));
  const key = JSON.stringify([
    mainChar,
    spaces,
    ready(bigSpace),
    ready(miniSpace),
    Object.entries(paths).map(([c, p]) => [c, p.map((v) => [v.system, v.via])]),
    tiles.map((t) => [t.character, colourOf(t)]),
    settings.travel_stat,
    settings.online_features,
    liveVersion,
    route?.systems.map((x) => x.name),
    shortcut?.route.systems.map((x) => x.name),
    warnings,
    settings.travel_dest,
    settings.travel_waypoints,
    // Intel rings fade: redraw every 30 s while there are reports.
    intel.map((r) => [r.id, r.spots, Math.floor((Date.now() - r.at) / 30_000)]),
  ]);
  if (key === lastKey) return;
  lastKey = key;

  if (!mainChar) empty.textContent = "No character yet.";
  else if (!path.length) empty.textContent = `Waiting to see where ${mainChar} is.`;
  else if (!ready(bigSpace)) empty.textContent = "Loading the region map.";
  else empty.textContent = "";

  const who: Who = {
    chars,
    paths,
    systems,
    live: settings.online_features ? live : { k: {}, j: {} },
    stat: settings.travel_stat ?? "npc",
    route,
    shortcut,
    warnings,
    dest: settings.travel_dest,
    waypoints: settings.travel_waypoints,
    intel,
    now: Date.now(),
  };
  const render = (s: Space | null): Drawn => {
    if (!s) return path.length ? drawBoxes(lineScene(path, systems), who) : NOTHING;
    if (s.kind === "j") return drawBoxes(chainScene(paths, systems), who);
    const r = regionScene(s.region);
    if (r) return drawRegion(r, current, who);
    // No map for this region (should not happen): the main's path as a line, once loaded.
    return r === null ? drawBoxes(lineScene(path, systems), who) : NOTHING;
  };
  const keyOf = (s: Space | null) => (!s ? "line" : s.kind === "j" ? "j" : `k${s.region}`);

  // Big view: the main's space (or the one it left, after a swap).
  const bigDrawn = render(bigSpace);
  show(main, bigDrawn, keyOf(bigSpace));

  // Mini view: the space the main left (or the main's, after a swap).
  miniBox.hidden = !miniSpace;
  let miniDrawn = NOTHING;
  if (miniSpace) {
    miniTitle.textContent = spaceName(miniSpace, systems);
    miniDrawn = render(miniSpace);
    show(small, miniDrawn, keyOf(miniSpace));
  }
  sizeMini(settings.travel_mini ?? MINI_SIZE);

  // Characters on neither picture, in one line at the bottom.
  const away = tiles
    .map((t) => {
      const at = paths[t.character]?.at(-1)?.system;
      if (!at || bigDrawn.has(at) || miniDrawn.has(at)) return "";
      const s = systems[at];
      const where = !s ? at : s.space === "j" ? "J-SPACE" : s.region.toUpperCase();
      return `<span style="color:${colourOf(t)}">${esc(t.character.toUpperCase())}</span> · ${esc(where)}`;
    })
    .filter(Boolean);
  others.innerHTML = away.join("&emsp;");
}

// ---- route: destination, waypoints, Shortest/Safer, sent to EVE (milestone 4 step 3) -----------
// Known space only: EVE sets no route from or into a wormhole. A route the pilot changes goes to
// EVE's autopilot (signed-in main only, CLAUDE.md rule 1); one set from a wormhole goes once the
// main reaches known space.

const win = getCurrentWindow();
const destInput = el("dest") as HTMLInputElement;
const destList = el("dest-list");
const preferBtn = el("prefer");
const routeInfo = el("routeinfo");
const eveNote = el("eve-note");
const clearBtn = el("rclear");
const ctx = el("ctx");
const scBox = el("shortcut");
const warnEl = el("warn");
const avoidBtn = el("avoid");
/** Bumped when EVE-Scout's list changes: the route is worked out again. */
let scoutVersion = 0;

/** The route shown: by stargates, or through the shortcut in use. */
let route: Route | null = null;
/** A Thera/Turnur shortcut: offered, or the one in use. */
let shortcut: Shortcut | null = null;
/** Route safety: camps on the route, fights near it; camps gone around; EVE's points. */
let warnings: RouteWarning[] = [];
let avoided: string[] = [];
let eveList: string[] | null = null;
/** "Shortcut closed" shown for a while. */
let closedUntil = 0;
/** After a shortcut's first part went to EVE: where the main comes out (then the rest goes). */
let awaitExit: string | null = null;
let routeFor = "";
let routeBusy = false;
/** "Arrived in X." shown for a while after the destination is reached. */
let arrived: { system: string; until: number } | null = null;
/** The last send to EVE (or a note about it), shown for a while; `cls` good, bad or plain. */
let eveMsg: { cls: string; text: string; until: number } | null = null;
/** The pilot changed the route and it has not gone to EVE yet (waits in a wormhole). */
let sendPending = false;
/** A route went to EVE since the last clear (so clearing needs a word about EVE's copy). */
let sentToEve = false;
let mainNow: string | undefined;

const same = (a: string | null | undefined, b: string | null | undefined) => !!a && !!b && a.toLowerCase() === b.toLowerCase();

/** Changes the route settings (saved); `draw` false when called from inside a drawing. */
function setRoute(fields: Partial<Settings>, draw = true): void {
  Object.assign(settings, fields);
  patch(fields);
  routeFor = "";
  if (draw) redraw();
}

/** The pilot changed the route: send it to EVE (now, or on reaching known space). */
function changeRoute(fields: Partial<Settings>): void {
  sendPending = true;
  setRoute(fields);
}

/** The pilot cleared the route: nothing to send, and ESI cannot clear EVE's own. */
function clearRoute(): void {
  sendPending = false;
  awaitExit = null;
  if (sentToEve) eveMsg = { cls: "", text: "Clear it in EVE too", until: Date.now() + 8000 };
  sentToEve = false;
  setRoute({ travel_dest: null, travel_waypoints: [], travel_holes: [] });
}

/** The main's character ID when it is signed in. */
let mainId: string | null = null;
const signedMain = () => mainId !== null && mainId in (settings.signed_in ?? {});

/** Sends the waypoints, then the destination, to the main's autopilot. */
function sendToEve(): void {
  const dest = settings.travel_dest;
  sendPending = false;
  awaitExit = null;
  if (!dest || !mainId) return;
  let systems = [...(settings.travel_waypoints ?? []), dest];
  // Through a wormhole: EVE flies only the part up to it; the rest goes once the main is out.
  const stops = route?.systems ?? [];
  const cut = stops.findIndex((x) => x.hole);
  if (cut > 0) {
    const before = stops.slice(1, cut).map((x) => x.name);
    systems = (settings.travel_waypoints ?? []).filter((w) => before.some((b) => same(b, w)));
    systems.push(stops[cut - 1].name);
    if (eveList) systems = eveList;
    awaitExit = stops.slice(cut).find((x) => !x.j)?.name ?? null;
    if (cut === 1) {
      // Already at the wormhole: nothing for EVE until the other side.
      eveMsg = { cls: "", text: `Take the wormhole; the rest goes to EVE on the other side`, until: Date.now() + 10_000 };
      return;
    }
  } else if (eveList) {
    // Around camps: the points EVE needs to fly the detour.
    systems = eveList;
  }
  sentToEve = true;
  eveMsg = { cls: "", text: "Sending to EVE…", until: Date.now() + 20_000 };
  invoke("set_in_eve", { characterId: mainId, systems }).catch((e) => {
    eveMsg = { cls: "bad", text: String(e), until: Date.now() + 8000 };
    redraw();
  });
}

/** Drops a reached waypoint; clears the destination once reached. */
function arrive(current: string | undefined, inJ: boolean): void {
  if (!current || inJ) return;
  const wps = settings.travel_waypoints ?? [];
  if (wps.length && same(wps[0], current)) setRoute({ travel_waypoints: wps.slice(1) }, false);
  else if (!wps.length && same(settings.travel_dest, current)) {
    arrived = { system: current, until: Date.now() + 15_000 };
    awaitExit = null;
    setRoute({ travel_dest: null, travel_holes: [] }, false);
  }
}

/** Works the route out again when the start, the destination or the choice changes. */
function updateRoute(current: string | undefined, inJ: boolean): void {
  const dest = settings.travel_dest;
  const holes = settings.travel_holes ?? [];
  const avoid = !!settings.travel_avoid;
  // New kill numbers (liveVersion) change the warnings, and the detour with AVOID.
  const key = JSON.stringify([current, dest, settings.travel_waypoints, settings.travel_safer, holes, avoid, inJ, mainId, scoutVersion, liveVersion, settings.online_features]);
  if (key === routeFor) return;
  routeFor = key;
  if (!dest || !current || inJ) {
    warnings = [];
    avoided = [];
    eveList = null;
    void invoke("route_off");
    // In Thera on a shortcut in use: keep showing it.
    if (!(inJ && holes.length)) {
      route = null;
      shortcut = null;
    }
    routeBusy = false;
    return;
  }
  routeBusy = true;
  void invoke<RouteAnswer>("route", {
    from: current,
    via: settings.travel_waypoints ?? [],
    to: dest,
    safer: !!settings.travel_safer,
    holes,
    avoid,
    characterId: mainId,
  }).then((a) => {
    if (routeFor !== key) return;
    route = a.shortcut?.in_use ? a.shortcut.route : a.route;
    shortcut = a.shortcut;
    warnings = a.warnings;
    // With AVOID on, a camp appearing or ending changes the detour: EVE gets the new one
    // (owner, step 5), once a route has gone to EVE.
    if (avoid && sentToEve && JSON.stringify(a.avoided) !== JSON.stringify(avoided)) sendPending = true;
    avoided = a.avoided;
    eveList = a.eve;
    routeBusy = false;
    if (a.closed) {
      closedUntil = Date.now() + 15_000;
      awaitExit = null;
      // The shortcut in use closed: the stargate route goes to EVE (owner, step 5).
      changeRoute({ travel_holes: [] });
    } else redraw();
  });
}

/** The route bar: the box, Shortest/Safer, the route line, SET IN EVE. */
function routeBar(mainChar: string | undefined, current: string | undefined, inJ: boolean): void {
  mainNow = mainChar;
  const dest = settings.travel_dest;
  const wps = settings.travel_waypoints ?? [];
  if (document.activeElement !== destInput) destInput.value = dest ?? "";
  preferBtn.textContent = settings.travel_safer ? "SAFER" : "SHORTEST";
  preferBtn.classList.toggle("safer", !!settings.travel_safer);
  clearBtn.hidden = !dest;

  let html = "";
  let tip = "";
  if (!dest) {
    if (arrived && Date.now() < arrived.until) html = `<span class="ok">Arrived in ${esc(arrived.system)}.</span>`;
  } else if (inJ) {
    html = "In a wormhole: the route waits for known space.";
  } else if (routeBusy && !route) {
    html = "Working out the route…";
  } else if (!route) {
    html = `No gate route to ${esc(dest)}.`;
  } else {
    const via = wps.length ? ` · via ${wps.map(esc).join(", ")}` : "";
    html = `${plural(route.jumps, "jump")}${route.low ? ` · <span class="low">${route.low} low</span>` : ""}${route.null ? ` · <span class="null">${route.null} null</span>` : ""}${via}`;
    tip = route.systems.map((x, i) => `${i}. ${x.name} ${secText(x.security)} (${x.region})`).join("\n");
  }
  routeInfo.innerHTML = html;
  routeInfo.title = tip;
  safetyBar(!!dest && !inJ && !!route);

  // To EVE: a signed-in main only, and not from a wormhole (it waits for known space).
  const signed = signedMain();
  // Out of a shortcut's wormhole: the shortcut is done, the rest of the route goes to EVE.
  if (awaitExit && same(current, awaitExit)) {
    awaitExit = null;
    sendPending = true;
    setRoute({ travel_holes: [] }, false);
    updateRoute(current, inJ);
  }
  // Online features off: worked out here, not sent to EVE.
  if (sendPending && (!dest || !signed || !settings.online_features)) sendPending = false;
  if (sendPending && !inJ && !routeBusy) sendToEve();
  shortcutBar(dest);
  let note = "";
  let cls = "";
  if (eveMsg && Date.now() < eveMsg.until) {
    note = eveMsg.text;
    cls = eveMsg.cls;
  } else if (dest && signed && !settings.online_features) note = "Online features off: not sent to EVE";
  else if (dest && !signed && mainChar) note = "Sign in this character to send routes to EVE";
  else if (sendPending && inJ) note = "Goes to EVE on reaching known space";
  eveNote.textContent = note;
  eveNote.className = cls;
}

/** Route safety: "⚠ 1 camp · 1 fight" (details on hover), AVOID while there is a camp. */
function safetyBar(on: boolean): void {
  const camps = on ? warnings.filter((w) => w.kind === "camp") : [];
  const fights = on ? warnings.filter((w) => w.kind === "fight") : [];
  const parts = [camps.length ? plural(camps.length, "camp") : "", fights.length ? plural(fights.length, "fight") : ""].filter(Boolean);
  if (on && avoided.length) parts.push(`around ${avoided.map(esc).join(", ")}`);
  warnEl.textContent = parts.length ? `⚠ ${parts.join(" · ")}` : "";
  warnEl.title = [
    ...camps.map((w) => `Possible gate camp: ${w.system}, ${w.kills} kills at one stargate, last ${w.ago_min} min ago`),
    ...fights.map((w) => `Big fight: ${w.kills} kills in ${w.system} in the last hour, ${w.away ? plural(w.away, "jump") + " from the route" : "on the route"}`),
    ...(on ? avoided.map((s) => `Going around ${s} (possible gate camp)`) : []),
  ].join("\n");
  avoidBtn.hidden = !on || (!camps.length && !avoided.length && !settings.travel_avoid);
  avoidBtn.classList.toggle("on", !!settings.travel_avoid);
  avoidBtn.title = settings.travel_avoid ? "Going around possible gate camps: click to stop" : "Route around possible gate camps";
}

/** The shortcut line under the route bar: offered (USE) or in use (✕ to stop). */
function shortcutBar(dest: string | null | undefined): void {
  const sc = dest ? shortcut : null;
  let html = "";
  if (Date.now() < closedUntil) html = `<span class="bad">Shortcut closed: back to the stargates.</span>`;
  else if (sc) {
    const hub = sc.hops[0].hub.toUpperCase();
    const path = sc.hops
      .map((h) => `${esc(h.from)} <b>${esc(h.from_sig || "?")}</b> <span class="dim">(${esc(h.size)}, ${h.hours_left} h)</span>`)
      .join(" → ");
    const exit = esc(sc.hops.at(-1)!.to);
    const big = sc.hops.some((h) => h.too_big) ? ` · <span class="bad">ship too big for this hole</span>` : "";
    html = sc.in_use
      ? `<span class="tag">VIA ${hub}</span> ${path} → ${exit}${big}<button type="button" id="sc-stop" title="Back to the stargate route">✕</button>`
      : `<span class="tag">SHORTCUT via ${hub}</span> ${plural(sc.route.jumps, "jump")} instead of ${route ? route.jumps : "?"} · ${path} → ${exit}${big}<button type="button" id="sc-use" title="Take this shortcut">USE</button>`;
    scBox.title = sc.route.systems.map((x, i) => `${i}. ${x.name}${x.j ? " (wormhole)" : ` ${secText(x.security)} (${x.region})`}${x.hole ? " ← by wormhole" : ""}`).join("\n");
  }
  scBox.hidden = !html;
  if (scBox.innerHTML !== html) scBox.innerHTML = html;
}

const plural = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;

preferBtn.addEventListener("click", () => setRoute({ travel_safer: !settings.travel_safer }));
clearBtn.addEventListener("click", clearRoute);
avoidBtn.addEventListener("click", () => changeRoute({ travel_avoid: !settings.travel_avoid }));
scBox.addEventListener("mousedown", (e) => e.stopPropagation());
scBox.addEventListener("click", (e) => {
  const id = (e.target as HTMLElement).id;
  if (id === "sc-use" && shortcut) changeRoute({ travel_holes: shortcut.ids });
  if (id === "sc-stop") changeRoute({ travel_holes: [] });
});
void listen("vigil-scout", () => {
  scoutVersion++;
  draw();
});
void listen<{ ok: boolean; message: string }>("vigil-waypoints", ({ payload }) => {
  eveMsg = { cls: payload.ok ? "good" : "bad", text: payload.message, until: Date.now() + 8000 };
  redraw();
});
// Messages that time out ("Arrived", the send to EVE) need a redraw.
setInterval(() => {
  if ((arrived && Date.now() >= arrived.until) || (eveMsg && Date.now() >= eveMsg.until)) {
    if (arrived && Date.now() >= arrived.until) arrived = null;
    if (eveMsg && Date.now() >= eveMsg.until) eveMsg = null;
    redraw();
  }
}, 1000);

// The destination box. The window never takes focus (EVE keeps the keyboard), except while
// the pilot types here; then EVE's main client comes back to the front.
let typing = false;
destInput.addEventListener("mousedown", () => {
  if (typing) return;
  typing = true;
  void win.setFocusable(true).then(() => win.setFocus()).then(() => destInput.focus());
});
function stopTyping(): void {
  if (!typing) return;
  typing = false;
  void win.setFocusable(false);
  if (mainNow) invoke("switch_to", { character: mainNow }).catch(() => {});
}
destInput.addEventListener("input", () => {
  void invoke<string[]>("suggest_systems", { prefix: destInput.value }).then((names) => {
    destList.innerHTML = names.map((n) => `<option value="${esc(n)}"></option>`).join("");
  });
});
destInput.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    destInput.value = settings.travel_dest ?? "";
    destInput.blur();
  } else if (e.key === "Enter") {
    const typed = destInput.value.trim();
    if (!typed) {
      if (settings.travel_dest) clearRoute();
      destInput.blur();
      return;
    }
    void invoke<string[]>("suggest_systems", { prefix: typed }).then((names) => {
      const pick = names.find((n) => same(n, typed)) ?? names[0];
      if (pick) changeRoute({ travel_dest: pick });
      else destInput.value = settings.travel_dest ?? "";
      destInput.blur();
    });
  }
});
destInput.addEventListener("blur", stopTyping);
// The route bar is not a place to drag the window from.
el("routebar").addEventListener("mousedown", (e) => e.stopPropagation());

// Right-click a system (or a region exit) on the map: set the destination, add a waypoint.
view.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const target = (e.target as Element).closest<SVGElement>("[data-sys]");
  const sys = target?.dataset.sys;
  const r = view.getBoundingClientRect();
  const items: string[] = [];
  if (!sys) {
    if (big(spaces)?.kind === "j") items.push(`<div class="note">Routes are for known space.</div>`);
  } else {
    const dest = settings.travel_dest;
    const wps = settings.travel_waypoints ?? [];
    items.push(`<div class="title">${esc(sys.toUpperCase())}</div>`);
    if (same(sys, dest)) items.push(`<button type="button" data-act="clear">Clear destination</button>`);
    else items.push(`<button type="button" data-act="dest">Set destination</button>`);
    if (dest && !same(sys, dest)) {
      if (wps.some((w) => same(w, sys))) items.push(`<button type="button" data-act="unvia">Remove waypoint</button>`);
      else items.push(`<button type="button" data-act="via">Add waypoint</button>`);
    }
  }
  if (!items.length) return void (ctx.hidden = true);
  ctx.innerHTML = items.join("");
  ctx.dataset.sys = sys ?? "";
  ctx.hidden = false;
  ctx.style.left = `${Math.min(e.clientX - r.left, r.width - ctx.offsetWidth - 4)}px`;
  ctx.style.top = `${Math.min(e.clientY - r.top, r.height - ctx.offsetHeight - 4)}px`;
});
ctx.addEventListener("mousedown", (e) => e.stopPropagation());
ctx.addEventListener("click", (e) => {
  const act = (e.target as HTMLElement).closest<HTMLElement>("[data-act]")?.dataset.act;
  const sys = ctx.dataset.sys ?? "";
  const wps = settings.travel_waypoints ?? [];
  ctx.hidden = true;
  if (!act || !sys) return;
  if (act === "dest") changeRoute({ travel_dest: sys, travel_waypoints: wps.filter((w) => !same(w, sys)) });
  if (act === "clear") clearRoute();
  if (act === "via") changeRoute({ travel_waypoints: [...wps, sys] });
  if (act === "unvia") changeRoute({ travel_waypoints: wps.filter((w) => !same(w, sys)) });
});
window.addEventListener("mousedown", () => (ctx.hidden = true));
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") ctx.hidden = true;
});

// ---- updates from the log loop ------------------------------------------------------------------

// ---- live numbers (ESI, zKillboard) ------------------------------------------------------------

function takeLive(view: LiveView): void {
  live = view;
  liveVersion++;
  draw();
}
void invoke<LiveView>("live_now").then(takeLive);
void listen<LiveView>("vigil-live", ({ payload }) => takeLive(payload));

for (const b of stats.querySelectorAll<HTMLButtonElement>("button")) {
  b.addEventListener("click", () => patch({ travel_stat: b.dataset.stat as Stat }));
}
// A red kill badge on a J-space tile: that system on zKillboard, in the zKillboard window.
view.addEventListener("click", (e) => {
  const badge = (e.target as Element).closest<SVGElement>("[data-zk]");
  if (badge) void invoke("open_zkill", { systemId: Number(badge.dataset.zk) });
});

void listen<Update>("vigil-update", ({ payload }) => {
  update = payload;
  shell.stepAside(payload.step_aside);
  draw();
});

applyLook(settings, "travel_opacity");
main.apply();
sizeMini(settings.travel_mini ?? MINI_SIZE);
draw();
