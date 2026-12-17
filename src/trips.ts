// Trip log window (milestone 5 step 2): the trips (src-tauri trip.rs), newest first, and the
// report of the one picked: a timeline of stays (one row per system visit) and route events;
// a click on a stay opens its card. Times in EVE time (UTC), local time on hover.
// The MAP tab (step 3) draws the trip as the travel window does, one space at a time (a region,
// or J-space), with one colour per character and marks where something happened.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { layoutRegion, type RegionScene } from "./kspace";
import { chainScene, drawBoxes, drawRegion, NOTHING, show, Viewport, type Drawn } from "./mapdraw";
import { applyLook, panel } from "./panel";
import { exportHtml } from "./tripexport";
import { colourIn, day, esc, hm, local, marksOf, plural, reportHtml, span, spacesOf, stayKey, type Look, type Report, type SpaceVisit, type Stay, type Summary } from "./tripview";
import type { RegionMap, Settings, Update } from "./types";


let settings: Settings = await invoke<Settings>("load_settings");
const el = (id: string) => document.getElementById(id)!;
const list = el("list");
const reportBox = el("report");
const timeline = el("timeline");
const mapBox = el("mapbox");
const chipsBox = el("chips");
const mapEmpty = el("map-empty");
const sub = el("sub");

const shell = panel({ openKey: "trips_open", rectKey: "trips_rect", locked: () => settings.locked, minSize: [360, 220] });
void listen<Settings>("vigil-settings", ({ payload }) => {
  settings = payload;
  applyLook(settings);
  document.body.classList.toggle("locked", settings.locked);
});
void listen<Update>("vigil-update", ({ payload }) => shell.stepAside(payload.step_aside));
document.body.classList.toggle("locked", settings.locked);
applyLook(settings);

let trips: Summary[] = [];
let selected: string | null = null;
let report: Report | null = null;
/** Stays with their card open (by arrival time and character). */
const open = new Set<string>();
/** The trip asked to delete (waiting for YES). */
let confirming: string | null = null;

/** The report in this window: cards open on click, kills open zKillboard in the browser. */
const inApp: Look = {
  export: false,
  isOpen: (key) => open.has(key),
  killLink: (id) => ` · <a data-kill="${esc(id)}">zKillboard</a>`,
};


async function refresh(): Promise<void> {
  trips = await invoke<Summary[]>("trips_list");
  if (!selected || !trips.some((t) => t.id === selected)) selected = trips[0]?.id ?? null;
  report = selected ? await invoke<Report | null>("trip_report", { id: selected }) : null;
  draw();
}

function draw(): void {
  sub.textContent = trips.length ? plural(trips.length, "trip") : "";
  list.innerHTML = trips.length
    ? trips
        .map((t) => {
          const del =
            t.current
              ? ""
              : confirming === t.id
                ? `<div class="del">Delete this trip? <button type="button" class="yes" data-yes="${esc(t.id)}">YES</button><button type="button" data-no="1">NO</button></div>`
                : `<div class="del"><button type="button" data-del="${esc(t.id)}">DELETE</button></div>`;
          return `<div class="trip${t.id === selected ? " sel" : ""}" data-id="${esc(t.id)}" title="${esc(local(t.start))}">
            <div class="date">${day(t.start)}${t.current ? '<span class="live">● NOW</span>' : ""}</div>
            <div>${hm(t.start)}–${hm(t.end)} EVE · ${span(t.end - t.start)}</div>
            <div class="dim">${plural(t.jumps, "jump")} · ${plural(t.systems, "system")}</div>
            <div class="dim">${esc(t.characters.join(", "))}</div>${del}</div>`;
        })
        .join("")
    : `<div class="empty">No trips yet. Vigil writes one as you fly.</div>`;
  reportBox.hidden = !report;
  for (const b of reportBox.querySelectorAll<HTMLButtonElement>("#tabs button")) b.classList.toggle("lit", b.dataset.tab === tab);
  timeline.hidden = tab !== "timeline";
  mapBox.hidden = tab !== "map";
  timeline.innerHTML = report ? reportHtml(report, inApp) : "";
  drawMap();
}


list.addEventListener("click", (e) => {
  const t = e.target as HTMLElement;
  const del = t.closest<HTMLElement>("[data-del]")?.dataset.del;
  const yes = t.closest<HTMLElement>("[data-yes]")?.dataset.yes;
  if (del) {
    confirming = del;
    draw();
    return;
  }
  if (t.closest("[data-no]")) {
    confirming = null;
    draw();
    return;
  }
  if (yes) {
    confirming = null;
    invoke("trip_delete", { id: yes })
      .catch(() => {})
      .finally(() => void refresh());
    return;
  }
  const id = t.closest<HTMLElement>("[data-id]")?.dataset.id;
  if (id && id !== selected) {
    selected = id;
    savedFor = null;
    saved.innerHTML = "";
    open.clear();
    void refresh();
  }
});
timeline.addEventListener("click", (e) => {
  const t = e.target as HTMLElement;
  const kill = t.closest<HTMLElement>("[data-kill]")?.dataset.kill;
  if (kill) {
    void invoke("open_zkill_kill", { killId: Number(kill) });
    return;
  }
  const key = t.closest<HTMLElement>("[data-stay]")?.dataset.stay;
  if (!key) return;
  if (open.has(key)) open.delete(key);
  else open.add(key);
  draw();
});

// ---- the map (step 3) -------------------------------------------------------------------------

let tab: "timeline" | "map" = "timeline";
/** The space shown on the map ("j" or "k<region id>"), per trip; none: the default. */
let spaceKey: string | null = null;
let spaceOf: string | null = null;

el("tabs").addEventListener("click", (e) => {
  const t = (e.target as HTMLElement).closest<HTMLElement>("[data-tab]")?.dataset.tab;
  if (t === "timeline" || t === "map") {
    tab = t;
    draw();
  }
});

const viewBox = el("view");
const view = new Viewport(viewBox, el("map"), el("world"), 20);
view.bind();
const fitView = () => {
  view.mode = "fit";
  view.fit();
};
el("fit").addEventListener("click", fitView);
el("fit").addEventListener("mousedown", (e) => e.stopPropagation());
viewBox.addEventListener("dblclick", fitView);
new ResizeObserver(() => {
  if (!mapBox.hidden && view.mode !== "free") view.place();
}).observe(viewBox);

/** Region maps, fetched once each (the same command as the travel window's). */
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
        drawMap();
      });
  }
  return undefined;
}

/** A region's scene, once loaded (the export waits for each map it draws). */
async function loadRegion(id: number): Promise<RegionScene | null> {
  if (regions.has(id)) return regions.get(id)!;
  const r = await invoke<RegionMap | null>("region_map", { regionId: id }).catch(() => null);
  const scene = r ? layoutRegion(r) : null;
  regions.set(id, scene);
  return scene;
}


function drawMap(): void {
  if (mapBox.hidden || !report) return;
  const r = report;
  const spaces = spacesOf(r);
  if (spaceOf !== r.summary.id || !spaces.some((s) => s.key === spaceKey)) {
    spaceOf = r.summary.id;
    spaceKey = spaces.reduce<SpaceVisit | null>((best, s) => (!best || s.stays > best.stays ? s : best), null)?.key ?? null;
  }
  chipsBox.innerHTML = spaces
    .map((s) => `<button type="button" data-space="${esc(s.key)}" class="${s.key === spaceKey ? "lit" : ""}">${esc(s.label)} · ${plural(s.jumps, "jump").toUpperCase()}</button>`)
    .join("");
  chipsBox.hidden = spaces.length < 2;

  const colour = colourIn(r.summary);
  const who = {
    chars: r.summary.characters.map((c) => ({ character: c, colour: colour(c) })),
    paths: r.paths,
    systems: r.systems,
    marks: marksOf(r),
  };
  let drawn: Drawn = NOTHING;
  mapEmpty.textContent = "";
  if (!spaceKey) mapEmpty.textContent = "No systems on this trip yet.";
  else if (spaceKey === "j") drawn = drawBoxes(chainScene(r.paths, r.systems), who);
  else {
    const scene = regionScene(Number(spaceKey.slice(1)));
    if (scene) drawn = drawRegion(scene, undefined, who);
    else mapEmpty.textContent = scene === null ? "No map for this region." : "Loading the region map.";
  }
  show(view, drawn, `${r.summary.id}|${spaceKey}`);
}

chipsBox.addEventListener("click", (e) => {
  const key = (e.target as HTMLElement).closest<HTMLElement>("[data-space]")?.dataset.space;
  if (key && key !== spaceKey) {
    spaceKey = key;
    drawMap();
  }
});

// A click on a system (not the end of a drag): the timeline, with that system's stays open.
let downAt: [number, number] = [0, 0];
viewBox.addEventListener("mousedown", (e) => (downAt = [e.clientX, e.clientY]), true);
viewBox.addEventListener("click", (e) => {
  if (Math.hypot(e.clientX - downAt[0], e.clientY - downAt[1]) > 4 || !report) return;
  const hit = (e.target as Element).closest<SVGElement>("[data-sys], [data-box]");
  const sys = hit?.dataset.sys ?? hit?.dataset.box;
  if (!sys) return;
  const stays = report.rows.filter((row): row is { row: "stay" } & Stay => row.row === "stay" && row.arrive.system === sys);
  if (!stays.length) return;
  open.clear();
  for (const s of stays) open.add(stayKey(s));
  tab = "timeline";
  draw();
  timeline.querySelector(`[data-stay="${CSS.escape(stayKey(stays[0]))}"]`)?.scrollIntoView({ block: "start" });
});

// ---- export (step 4): one HTML file in Documents\Vigil\exports --------------------------------

const exportBtn = el("export");
const exportBar = el("exportbar");
const hideBox = el("hide") as HTMLInputElement;
const saveBtn = el("save") as HTMLButtonElement;
const saved = el("saved");
/** The trip the last save message is about. */
let savedFor: string | null = null;

exportBtn.addEventListener("click", () => {
  exportBar.hidden = !exportBar.hidden;
  exportBtn.classList.toggle("lit", !exportBar.hidden);
});
saveBtn.addEventListener("click", () => {
  const r = report;
  if (!r) return;
  saveBtn.disabled = true;
  saved.innerHTML = "Saving…";
  savedFor = r.summary.id;
  exportHtml(r, hideBox.checked, loadRegion)
    .then((html) => invoke<string>("trip_export", { id: r.summary.id, html }))
    .then((name) => {
      if (savedFor === r.summary.id) saved.innerHTML = `<span class="ok">Saved: ${esc(name)}</span><a data-reveal="${esc(r.summary.id)}">OPEN FOLDER</a>`;
    })
    .catch((e) => {
      if (savedFor === r.summary.id) saved.innerHTML = `<span class="bad">Not saved: ${esc(e)}</span>`;
    })
    .finally(() => (saveBtn.disabled = false));
});
saved.addEventListener("click", (e) => {
  const id = (e.target as HTMLElement).closest<HTMLElement>("[data-reveal]")?.dataset.reveal;
  if (id) void invoke("trip_reveal", { id }).catch(() => {});
});

// New events in the trip being written: read it again (at most every 2 s).
let pending = false;
void listen("vigil-trip", () => {
  if (pending) return;
  pending = true;
  window.setTimeout(() => {
    pending = false;
    const sel = trips.find((t) => t.id === selected);
    if (!sel || sel.current || trips.length === 0) void refresh();
  }, 2000);
});

void refresh();
