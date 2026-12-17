// Map drawing shared by the travel window and the trip log's map (milestone 5 step 3):
// zoomable, pannable views, J-space chains and single lines as boxes, known-space regions with
// CCP's layout, character trails and name markers. The travel window adds its live numbers and
// route; the trip log adds what happened in each system (marks).

import { detail } from "./common";
import { buildChain, destLabel } from "./jspace";
import { secColour, secText, type RegionScene } from "./kspace";
import type { IntelReport, LiveView, Route, RouteWarning, Shortcut, Stat, SystemInfo, Visit } from "./types";

export const SVG_FONT = 'font-family="Barlow Semi Condensed, system-ui, sans-serif"';
export const BOX_W = 104;
export const BOX_H = 44;
export const GAP = 48;
/** J-space tree: distance between columns and rows (the canvas board's spacing). */
export const COL_W = 150;
export const ROW_H = 120;
const MIN_ZOOM = 0.25;
const MAX_ZOOM = 3;
/** Below this zoom the region map hides system names (dots only). */
const NAMES_FROM = 0.6;
/** Radius of a system dot on the region map. */
export const DOT = 5;
/** Mini view: default and smallest size (CSS px). */
/** Known-space numbers: circle colour, and how fast the circle grows (px per square root). */
const STAT: Record<Stat, { colour: string; grow: number }> = {
  npc: { colour: "#e0b04a", grow: 1.1 },
  deaths: { colour: "#ff5d50", grow: 4 },
  jumps: { colour: "#4ecef8", grow: 1.4 },
};
export const KILL_RED = "#ff5d50";
/** The route on the region map. */
export const ROUTE = "#f5d76e";


export type Bounds = { x0: number; y0: number; x1: number; y1: number };

/**
 * fit: everything in view whenever the content or the window changes (the default, and FIT).
 * free: where the pilot zoomed or panned to, until FIT or the picture changes.
 */
type Mode = "fit" | "free";

const clamp = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

/** One zoomable, pannable picture: the big view or the mini view. */
export class Viewport {
  /** Zoom, and where the world's origin sits in the view (CSS px). */
  k = 1;
  tx = 0;
  ty = 0;
  mode: Mode = "fit";
  bounds: Bounds | null = null;
  /** What the picture shows ("j", a region ID, ...); a change fits it again. */
  shown: string | null = null;

  constructor(
    readonly box: HTMLElement,
    readonly svg: Element,
    readonly world: Element,
    readonly pad: number,
    /** The zoom readout, for the big view. */
    readonly readout?: HTMLElement,
  ) {}

  apply(): void {
    this.world.setAttribute("transform", `translate(${this.tx} ${this.ty}) scale(${this.k})`);
    this.svg.classList.toggle("far", this.k < NAMES_FROM);
    if (this.readout) this.readout.textContent = `${Math.round(this.k * 100)}%`;
  }

  fit(): void {
    const b = this.bounds;
    if (!b) return this.apply();
    const w = this.box.clientWidth;
    const h = this.box.clientHeight;
    const bw = Math.max(1, b.x1 - b.x0);
    const bh = Math.max(1, b.y1 - b.y0);
    this.k = clamp(Math.min((w - 2 * this.pad) / bw, (h - 2 * this.pad) / bh, 1.5));
    this.tx = (w - bw * this.k) / 2 - b.x0 * this.k;
    this.ty = (h - bh * this.k) / 2 - b.y0 * this.k;
    this.apply();
  }

  /** Places the world as the mode wants it. */
  place(): void {
    if (this.mode === "fit") this.fit();
    else this.apply();
  }

  /** Zooms by `f`, keeping the point (px, py) of the view still. */
  zoomAt(f: number, px: number, py: number): void {
    const nk = clamp(this.k * f);
    this.tx = px - ((px - this.tx) * nk) / this.k;
    this.ty = py - ((py - this.ty) * nk) / this.k;
    this.k = nk;
    this.mode = "free";
    this.apply();
  }

  zoomMiddle(f: number): void {
    this.zoomAt(f, this.box.clientWidth / 2, this.box.clientHeight / 2);
  }

  /** Wheel zoom and drag-to-pan on the view; `skip` = an element inside that handles its own. */
  bind(skip?: string): void {
    const mine = (e: Event) => !skip || !(e.target as Element).closest(skip);
    this.box.addEventListener(
      "wheel",
      (e) => {
        if (!mine(e)) return;
        e.preventDefault();
        const r = this.box.getBoundingClientRect();
        this.zoomAt(e.deltaY < 0 ? 1.15 : 1 / 1.15, e.clientX - r.left, e.clientY - r.top);
      },
      { passive: false },
    );
    this.box.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || !mine(e)) return;
      let x = e.clientX;
      let y = e.clientY;
      this.box.classList.add("panning");
      const move = (m: MouseEvent) => {
        this.tx += m.clientX - x;
        this.ty += m.clientY - y;
        x = m.clientX;
        y = m.clientY;
        this.mode = "free";
        this.apply();
      };
      const up = () => {
        this.box.classList.remove("panning");
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", up);
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", up);
    });
  }
}


export const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** One system tile in the drawing, at (x, y) = its top-left corner. */
interface Box {
  x: number;
  y: number;
  name: string;
  detail: string;
  /** A static wormhole nobody has been through: dashed, text centred. */
  dashed?: boolean;
  start?: boolean;
}

interface Scene {
  boxes: Map<string, Box>;
  links: [string, string][];
  dashedLinks: [string, string][];
  /** Draw each character's dotted trail along the links. */
  trails: boolean;
}

/** Known space with no region map: the main's path as a line of boxes. */
export function lineScene(path: Visit[], systems: Record<string, SystemInfo>): Scene {
  const boxes = new Map<string, Box>();
  for (const v of path) {
    if (boxes.has(v.system)) continue;
    const x = boxes.size * (BOX_W + GAP);
    boxes.set(v.system, { x, y: 0, name: v.system, detail: detail(systems[v.system]), start: boxes.size === 0 && v.via === "start" });
  }
  const links: [string, string][] = [];
  for (let i = 1; i < path.length; i++) {
    if (path[i].via === "gate" || path[i].via === "other") links.push([path[i - 1].system, path[i].system]);
  }
  return { boxes, links, dashedLinks: [], trails: false };
}

/** J-space: the chain every character has grown this run, as a top-down tree. */
export function chainScene(paths: Record<string, Visit[]>, systems: Record<string, SystemInfo>): Scene {
  const chain = buildChain(paths, systems);
  const boxes = new Map<string, Box>();
  for (const n of chain.nodes.values()) {
    const x = n.col * COL_W;
    const y = n.row * ROW_H;
    if (n.kind === "static") boxes.set(n.id, { x, y, name: destLabel(n.dest ?? ""), detail: "NOT VISITED", dashed: true });
    else boxes.set(n.id, { x, y, name: n.id, detail: detail(systems[n.id]), start: n.start });
  }
  return { boxes, links: chain.links, dashedLinks: chain.staticLinks, trails: true };
}

/** Where the line from a box's centre towards (tx, ty) leaves the box (plus a small gap). */
export function edgePoint(b: Box, tx: number, ty: number): [number, number] {
  const cx = b.x + BOX_W / 2;
  const cy = b.y + BOX_H / 2;
  const dx = tx - cx;
  const dy = ty - cy;
  const t = Math.min(dx ? (BOX_W / 2 + 4) / Math.abs(dx) : Infinity, dy ? (BOX_H / 2 + 4) / Math.abs(dy) : Infinity);
  return [cx + dx * t, cy + dy * t];
}

export const centre = (b: Box): [number, number] => [b.x + BOX_W / 2, b.y + BOX_H / 2];

export const line = (a: [number, number], b: [number, number], attrs: string) =>
  `<line x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}" ${attrs}/>`;

/** A dotted trail from a to b, moved sideways by `offset` px so characters sit side by side. */
export function trail(a: [number, number], b: [number, number], offset: number, colour: string): string {
  const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const nx = (-(b[1] - a[1]) / len) * offset;
  const ny = ((b[0] - a[0]) / len) * offset;
  return `<path d="M${a[0] + nx},${a[1] + ny} L${b[0] + nx},${b[1] + ny}" fill="none" stroke="${colour}" stroke-width="2.2" stroke-dasharray="1 5" stroke-linecap="round" opacity="0.9"/>`;
}

export interface Marker {
  character: string;
  colour: string;
}

/** Name pills stacked above a point; returns the top-right corner they reach. */
export function markers(at: [number, number], list: Marker[], parts: string[]): { top: number; right: number } {
  let top = Infinity;
  let right = -Infinity;
  list.forEach((m, n) => {
    const label = m.character.toUpperCase();
    const w = label.length * 6 + 14;
    const px = at[0] - 6;
    const py = at[1] - 26 - n * 20;
    top = Math.min(top, py);
    right = Math.max(right, px + w);
    parts.push(
      line(at, [px + 6, py + 16], `stroke="${m.colour}" stroke-width="1"`),
      `<rect x="${px}" y="${py}" width="${w}" height="16" rx="8" fill="${m.colour}"/>`,
      `<text x="${px + w / 2}" y="${py + 12}" text-anchor="middle" font-size="10" font-weight="700" fill="#071013" letter-spacing="0.06em">${esc(label)}</text>`,
    );
  });
  return { top, right };
}

export interface Drawn {
  svg: string;
  bounds: Bounds | null;
  has: (system: string) => boolean;
}

export const NOTHING: Drawn = { svg: "", bounds: null, has: () => false };

/** What happened in a system on a trip (the trip log's map). */
export interface Mark {
  kills: number;
  fight: boolean;
  /** The worst threat level reached, when orange or red. */
  threat: "active" | "danger" | null;
  /** Most dangerous pilots seen in Local at once. */
  dangerous: number;
}

/** Who and what a drawing shows. */
export interface Who {
  /** The characters, each with its colour. */
  chars: { character: string; colour: string }[];
  paths: Record<string, Visit[]>;
  systems: Record<string, SystemInfo>;
  /** Travel window: live numbers (zKillboard, ESI) and which known-space number to show. */
  live?: LiveView;
  stat?: Stat;
  /** Travel window: the route, an offered shortcut, camps and fights, destination, waypoints. */
  route?: Route | null;
  shortcut?: Shortcut | null;
  warnings?: RouteWarning[];
  dest?: string | null;
  waypoints?: string[];
  /** Trip log: what happened in each system. */
  marks?: Record<string, Mark>;
  /** Travel window: intel reports within the danger zone (milestone 6), and the time now. */
  intel?: IntelReport[];
  now?: number;
}

/** An intel report on one system: the newest one, for its ring. */
interface IntelMark {
  colour: string;
  count: number | null;
  opacity: number;
  title: string;
}

const INTEL_LIFE = 10 * 60_000;
const INTEL_RED = "#ff5d50";
const INTEL_AMBER = "#f39a2b";
const INTEL_GREEN = "#4fd08a";

/** Each reported system's ring: red at 0-1 jump, amber further, green when the newest report
 *  is a clear; fading over the report's 10 minutes. */
function intelMarks(who: Who): Map<string, IntelMark> {
  const out = new Map<string, IntelMark>();
  const now = who.now ?? Date.now();
  for (const r of who.intel ?? []) {
    for (const s of r.spots) {
      if (out.has(s.system)) continue; // newest first: the newest report wins
      const age = Math.max(0, now - r.at);
      const min = Math.floor(age / 60_000);
      const far = s.jumps === 0 ? "in system" : `${s.jumps} ${s.jumps === 1 ? "jump" : "jumps"}`;
      const bits = [
        `INTEL · ${s.system} · ${far}${s.main ? "" : ` (${s.character})`}`,
        r.clear ? "clear" : "",
        r.count !== null && !r.clear ? `+${r.count}` : "",
        ...r.ships.map(([n, c]) => (c > 1 ? `${n} ×${c}` : n)),
        min < 1 ? "just now" : `${min} min ago`,
      ].filter(Boolean);
      out.set(s.system, {
        colour: r.clear ? INTEL_GREEN : s.jumps <= 1 ? INTEL_RED : INTEL_AMBER,
        count: r.clear ? null : r.count,
        opacity: Math.max(0.35, 1 - (0.65 * age) / INTEL_LIFE),
        title: `${bits.join(" · ")}\n${r.reporter} › ${r.text}`,
      });
    }
  }
  return out;
}

export function drawBoxes(scene: Scene, who: Who): Drawn {
  const { boxes } = scene;
  const { chars, paths } = who;
  const parts: string[] = [];
  const intelOn = intelMarks(who);

  for (const [a, b] of scene.links) {
    if (boxes.has(a) && boxes.has(b)) parts.push(line(centre(boxes.get(a)!), centre(boxes.get(b)!), 'stroke="#5d6f75" stroke-width="1.4"'));
  }
  for (const [a, b] of scene.dashedLinks) {
    parts.push(line(centre(boxes.get(a)!), centre(boxes.get(b)!), 'stroke="#5d6f75" stroke-width="1.2" stroke-dasharray="3 4"'));
  }

  for (const b of boxes.values()) {
    const { x, y } = b;
    if (b.dashed) {
      parts.push(
        `<rect x="${x}" y="${y}" width="${BOX_W}" height="${BOX_H}" rx="5" fill="rgba(14,22,27,0.92)" stroke="#5d6f75" stroke-dasharray="3 3"/>`,
        `<text x="${x + BOX_W / 2}" y="${y + 20}" text-anchor="middle" font-size="12" font-weight="600" fill="#d9e4e7">${esc(b.name)}</text>`,
        `<text x="${x + BOX_W / 2}" y="${y + 34}" text-anchor="middle" font-size="10" fill="#8a979b" letter-spacing="0.05em">${esc(b.detail)}</text>`,
      );
      continue;
    }
    parts.push(
      `<rect data-box="${esc(b.name)}" x="${x}" y="${y}" width="${BOX_W}" height="${BOX_H}" rx="5" fill="rgba(14,22,27,0.92)" stroke="#5d6f75" stroke-width="1"/>`,
      `<text x="${x + 8}" y="${y + 18}" font-size="13" font-weight="600" fill="#d9e4e7">${esc(b.name)}</text>`,
      `<text x="${x + 8}" y="${y + 33}" font-size="10" font-weight="500" fill="#8a979b" letter-spacing="0.05em">${esc(b.detail)}</text>`,
    );
    // J-space kills (zKillboard): last 6 h in the corner; any in the last hour turn the tile
    // red with a count badge that opens the system on zKillboard.
    const kills = who.live?.j[b.name];
    if (kills) {
      parts.push(`<text x="${x + BOX_W - 7}" y="${y + 17}" text-anchor="end" font-size="9" font-weight="600" fill="${kills.h6 ? "#c7d3d6" : "#6f8085"}" letter-spacing="0.05em">6H · ${kills.h6}</text>`);
      const id = who.systems[b.name]?.id;
      if (kills.h1 && id) {
        parts.push(
          `<rect x="${x}" y="${y}" width="${BOX_W}" height="${BOX_H}" rx="5" fill="rgba(255,93,80,0.14)" stroke="${KILL_RED}" stroke-width="1.6"/>`,
          `<g data-zk="${id}"><title>Kills in the last hour: open zKillboard</title><circle cx="${x + BOX_W}" cy="${y}" r="9" fill="${KILL_RED}" stroke="#071013" stroke-width="1"/>`,
          `<text x="${x + BOX_W}" y="${y + 3.5}" text-anchor="middle" font-size="10" font-weight="700" fill="#ffffff">${kills.h1}</text></g>`,
        );
      }
    }
    if (b.start) parts.push(`<text x="${x + 2}" y="${y - 6}" font-size="10" font-weight="700" fill="#8fe0b4" letter-spacing="0.12em">START</text>`);
    const mark = who.marks?.[b.name];
    if (mark) boxMark(b, mark, parts);
    const intel = intelOn.get(b.name);
    if (intel) {
      parts.push(
        `<g opacity="${intel.opacity.toFixed(2)}" pointer-events="stroke"><title>${esc(intel.title)}</title><rect x="${x - 4}" y="${y - 4}" width="${BOX_W + 8}" height="${BOX_H + 8}" rx="7" fill="none" stroke="${intel.colour}" stroke-width="2.4"/></g>`,
      );
      if (intel.count !== null) parts.push(`<text x="${x - 6}" y="${y + BOX_H + 4}" text-anchor="end" font-size="11" font-weight="700" fill="${intel.colour}" opacity="${intel.opacity.toFixed(2)}" pointer-events="none">+${intel.count}</text>`);
    }
  }

  // Trails: each character's moves along the drawn links, dotted, in its colour.
  if (scene.trails) {
    chars.forEach((t, ci) => {
      const p = paths[t.character] ?? [];
      const offset = (ci - (chars.length - 1) / 2) * 4;
      for (let i = 1; i < p.length; i++) {
        const a = boxes.get(p[i - 1].system);
        const b = boxes.get(p[i].system);
        if (!a || !b || a === b || !(p[i].via === "gate" || p[i].via === "other")) continue;
        const [bx, by] = centre(b);
        const [ax, ay] = centre(a);
        parts.push(trail(edgePoint(a, bx, by), edgePoint(b, ax, ay), offset, t.colour));
      }
    });
  }

  // Name markers on each character's current system, from the box's top-right corner.
  let top = 0;
  let right = 0;
  const bySystem = new Map<string, Marker[]>();
  for (const t of chars) {
    const at = paths[t.character]?.at(-1)?.system;
    if (at && boxes.has(at)) bySystem.set(at, [...(bySystem.get(at) ?? []), { character: t.character, colour: t.colour }]);
  }
  for (const [system, list] of bySystem) {
    const b = boxes.get(system)!;
    const m = markers([b.x + BOX_W - 12, b.y], list, parts);
    top = Math.min(top, m.top);
    right = Math.max(right, m.right);
  }

  const all = [...boxes.values()];
  return {
    svg: parts.join(""),
    bounds: all.length
      ? {
          x0: Math.min(...all.map((b) => b.x)),
          y0: Math.min(top, ...all.map((b) => b.y - 16)),
          x1: Math.max(right, ...all.map((b) => b.x + BOX_W)),
          y1: Math.max(...all.map((b) => b.y + BOX_H)),
        }
      : null,
    has: (s) => boxes.has(s),
  };
}

export function drawRegion(r: RegionScene, current: string | undefined, who: Who): Drawn {
  const { nodes } = r;
  const { chars, paths } = who;
  const parts: string[] = [];
  const pt = (s: string): [number, number] => [nodes.get(s)!.x, nodes.get(s)!.y];

  for (const [a, b] of r.links) {
    if (nodes.has(a) && nodes.has(b)) parts.push(line(pt(a), pt(b), 'stroke="#5d6f75" stroke-width="1.2"'));
  }
  // The route: a bright line along its gates; an exit it uses is bright too ("route continues").
  // A wormhole jump: dashed between two systems here, else a tag on the system ("→ THERA").
  const { route, shortcut } = who;
  const stops = route?.systems ?? [];
  const routeExits = new Set<string>();
  const holeTags: [string, string][] = [];
  for (let i = 1; i < stops.length; i++) {
    const [a, b] = [stops[i - 1].name, stops[i].name];
    const hole = stops[i].hole;
    if (nodes.has(a) && nodes.has(b)) parts.push(line(pt(a), pt(b), `stroke="${ROUTE}" stroke-width="3" stroke-opacity="0.85"${hole ? ' stroke-dasharray="6 4"' : ""}`));
    else if (hole && nodes.has(a)) holeTags.push([a, `→ ${b.toUpperCase()}`]);
    else if (hole && nodes.has(b)) holeTags.push([b, `← ${a.toUpperCase()}`]);
    else if (nodes.has(a)) routeExits.add(`${a}>${b}`);
    else if (nodes.has(b)) routeExits.add(`${b}>${a}`);
  }
  // An offered shortcut (not in use): where it starts.
  if (shortcut && !shortcut.in_use) {
    const h = shortcut.hops[0];
    if (nodes.has(h.from)) holeTags.push([h.from, `→ ${h.to.toUpperCase()} (shortcut)`]);
  }
  for (const e of r.exits) {
    const onRoute = routeExits.has(`${e.from}>${e.to}`);
    parts.push(
      line(pt(e.from), [e.x, e.y], onRoute ? `stroke="${ROUTE}" stroke-width="2.4" stroke-dasharray="3 3"` : 'stroke="#5d6f75" stroke-width="1.2" stroke-dasharray="2 3"'),
      `<text class="lbl" data-sys="${esc(e.to)}" x="${e.x + (e.right ? 4 : -4)}" y="${e.y + 3}" text-anchor="${e.right ? "start" : "end"}" font-size="9" fill="${onRoute ? ROUTE : "#8a979b"}" letter-spacing="0.04em">${esc(e.label)}${onRoute ? " · route continues" : ""}</text>`,
    );
  }

  // Trails: each character's gate jumps inside the region, dotted, in its colour.
  chars.forEach((t, ci) => {
    const p = paths[t.character] ?? [];
    const offset = (ci - (chars.length - 1) / 2) * 4;
    for (let i = 1; i < p.length; i++) {
      const a = p[i - 1].system;
      const b = p[i].system;
      if (a === b || p[i].via !== "gate" || !nodes.has(a) || !nodes.has(b)) continue;
      const [ax, ay] = pt(a);
      const [bx, by] = pt(b);
      const len = Math.hypot(bx - ax, by - ay) || 1;
      const cut = (DOT + 4) / len;
      parts.push(trail([ax + (bx - ax) * cut, ay + (by - ay) * cut], [bx - (bx - ax) * cut, by - (by - ay) * cut], offset, t.colour));
    }
  });

  // Known-space numbers (ESI, last hour): a circle around each system, as SMT does.
  const { colour, grow } = STAT[who.stat ?? "npc"];
  const valueOf = (name: string) => (who.live && who.stat ? (who.live.k[name]?.[who.stat] ?? 0) : 0);
  for (const n of nodes.values()) {
    const v = valueOf(n.name);
    if (v > 0) {
      const r = DOT + 2 + Math.min(34, Math.sqrt(v) * grow);
      parts.push(`<circle cx="${n.x}" cy="${n.y}" r="${r}" fill="${colour}" fill-opacity="0.16" stroke="${colour}" stroke-opacity="0.7" stroke-width="1"/>`);
    }
  }

  const dest = who.dest?.toLowerCase();
  const via = new Set((who.waypoints ?? []).map((w) => w.toLowerCase()));
  for (const n of nodes.values()) {
    const v = valueOf(n.name);
    if (n.name === current) parts.push(`<circle cx="${n.x}" cy="${n.y}" r="${DOT + 4}" fill="none" stroke="#ffffff" stroke-width="1.4"/>`);
    const low = n.name.toLowerCase();
    if (low === dest) parts.push(`<circle cx="${n.x}" cy="${n.y}" r="${DOT + 7}" fill="none" stroke="${ROUTE}" stroke-width="2"/>`);
    else if (via.has(low)) parts.push(`<circle cx="${n.x}" cy="${n.y}" r="${DOT + 6}" fill="none" stroke="${ROUTE}" stroke-width="1.5" stroke-dasharray="3 2"/>`);
    parts.push(
      `<circle data-sys="${esc(n.name)}" cx="${n.x}" cy="${n.y}" r="${DOT}" fill="${secColour(n.security)}" stroke="#071013" stroke-width="1"/>`,
      `<text class="lbl" data-sys="${esc(n.name)}" x="${n.x + DOT + 4}" y="${n.y + DOT + 9}" font-size="11" font-weight="600" fill="#d9e4e7">${esc(n.name)} <tspan font-size="10" fill="${secColour(n.security)}">${secText(n.security)}</tspan>${v > 0 ? ` <tspan font-size="10" fill="${colour}">${v}</tspan>` : ""}</text>`,
    );
  }

  // Trip log: what happened in each system.
  for (const [name, mark] of Object.entries(who.marks ?? {})) {
    if (nodes.has(name)) dotMark(name, pt(name), mark, parts);
  }

  // Route safety on the map: camps (red ring, CAMP?), fights (FIGHT).
  const shownWarnings = route ? (who.warnings ?? []) : [];
  for (const w of shownWarnings) {
    if (!nodes.has(w.system)) continue;
    const [x, y] = pt(w.system);
    const camp = w.kind === "camp";
    if (camp) parts.push(`<circle cx="${x}" cy="${y}" r="${DOT + 9}" fill="none" stroke="${KILL_RED}" stroke-width="2"/>`);
    parts.push(`<text x="${x - DOT - 4}" y="${y - DOT - 4}" text-anchor="end" font-size="9" font-weight="700" fill="${camp ? KILL_RED : "#f39a2b"}" letter-spacing="0.06em">${camp ? "CAMP?" : "FIGHT"}</text>`);
  }
  // Intel (milestone 6): a ring on each reported system, and the count low on the left.
  for (const [name, m] of intelMarks(who)) {
    if (!nodes.has(name)) continue;
    const [x, y] = pt(name);
    parts.push(
      `<g data-sys="${esc(name)}" opacity="${m.opacity.toFixed(2)}" pointer-events="stroke"><title>${esc(m.title)}</title><circle cx="${x}" cy="${y}" r="${DOT + 12}" fill="none" stroke="${m.colour}" stroke-width="2.4"/></g>`,
    );
    if (m.count !== null) parts.push(`<text x="${x - DOT - 9}" y="${y + DOT + 14}" text-anchor="end" font-size="10" font-weight="700" fill="${m.colour}" opacity="${m.opacity.toFixed(2)}" pointer-events="none">+${m.count}</text>`);
  }
  for (const [name, text] of holeTags) {
    const [x, y] = pt(name);
    parts.push(`<text x="${x + DOT + 4}" y="${y + DOT + 21}" font-size="9" font-weight="600" fill="${ROUTE}" letter-spacing="0.06em">${esc(text)}</text>`);
  }

  let top = Infinity;
  let right = -Infinity;
  const bySystem = new Map<string, Marker[]>();
  for (const t of chars) {
    const at = paths[t.character]?.at(-1)?.system;
    if (at && nodes.has(at)) bySystem.set(at, [...(bySystem.get(at) ?? []), { character: t.character, colour: t.colour }]);
  }
  for (const [system, list] of bySystem) {
    const m = markers(pt(system), list, parts);
    top = Math.min(top, m.top);
    right = Math.max(right, m.right);
  }

  const xs = [...nodes.values()].map((n) => n.x).concat(r.exits.map((e) => e.x));
  const ys = [...nodes.values()].map((n) => n.y).concat(r.exits.map((e) => e.y));
  return {
    svg: parts.join(""),
    bounds: xs.length
      ? { x0: Math.min(...xs) - 20, y0: Math.min(top, ...ys) - 20, x1: Math.max(right, ...xs) + 20, y1: Math.max(...ys) + 24 }
      : null,
    has: (s) => nodes.has(s),
  };
}


/** Puts a drawing into a view; `placeKey` names what it shows, and a new picture is fitted. */
export function show(v: Viewport, drawn: Drawn, placeKey: string): void {
  v.world.innerHTML = `<g ${SVG_FONT}>${drawn.svg}</g>`;
  v.bounds = drawn.bounds;
  if (placeKey !== v.shown) {
    v.shown = placeKey;
    v.mode = "fit";
  }
  v.place();
}

const THREAT_COLOUR = { active: "#f39a2b", danger: "#ff5d50" } as const;

/** A kill count badge, centred on (x, y). */
function killBadge(x: number, y: number, n: number, attr: string, parts: string[]): void {
  parts.push(
    `<circle ${attr} cx="${x}" cy="${y}" r="8" fill="${KILL_RED}" stroke="#071013" stroke-width="1"/>`,
    `<text x="${x}" y="${y + 3.5}" text-anchor="middle" font-size="9.5" font-weight="700" fill="#ffffff" pointer-events="none">${n}</text>`,
  );
}

/** Trip log marks on a box: threat as its border, kills in the corner, FIGHT and ⚠ inside. */
function boxMark(b: Box, m: Mark, parts: string[]): void {
  const { x, y } = b;
  if (m.threat) parts.push(`<rect x="${x}" y="${y}" width="${BOX_W}" height="${BOX_H}" rx="5" fill="none" stroke="${THREAT_COLOUR[m.threat]}" stroke-width="1.8" pointer-events="none"/>`);
  const words = [m.dangerous ? `<tspan fill="#f39a2b">⚠${m.dangerous}</tspan>` : "", m.fight ? `<tspan fill="${KILL_RED}">FIGHT</tspan>` : ""].filter(Boolean);
  if (words.length) parts.push(`<text x="${x + BOX_W - 7}" y="${y + 33}" text-anchor="end" font-size="9" font-weight="700" letter-spacing="0.05em" pointer-events="none">${words.join(" ")}</text>`);
  if (m.kills) killBadge(x + BOX_W, y, m.kills, `data-box="${esc(b.name)}"`, parts);
}

/** Trip log marks on a region's system dot: threat ring, kills badge, FIGHT and ⚠ above. */
function dotMark(name: string, [x, y]: [number, number], m: Mark, parts: string[]): void {
  if (m.threat) parts.push(`<circle cx="${x}" cy="${y}" r="${DOT + 5}" fill="none" stroke="${THREAT_COLOUR[m.threat]}" stroke-width="2"/>`);
  const words = [m.fight ? `<tspan fill="${KILL_RED}">FIGHT</tspan>` : "", m.dangerous ? `<tspan fill="#f39a2b">⚠${m.dangerous}</tspan>` : ""].filter(Boolean);
  if (words.length) parts.push(`<text x="${x - DOT - 4}" y="${y - DOT - 4}" text-anchor="end" font-size="9" font-weight="700" letter-spacing="0.06em">${words.join(" ")}</text>`);
  if (m.kills) killBadge(x + DOT + 6, y - DOT - 6, m.kills, `data-sys="${esc(name)}"`, parts);
}
