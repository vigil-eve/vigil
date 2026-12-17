// Known space: one region drawn with CCP's own 2D map layout (from the region_map command).
//
// CCP's positions come scaled to 0..1000. Regions differ a lot in how tightly they pack their
// systems, so the scale is picked per region: the typical distance between a system and its
// nearest neighbour becomes NEAR px, which leaves room for a name at 100% zoom.

import type { RegionMap } from "./types";

/** Typical distance between neighbouring systems on screen at 100% (px). */
const NEAR = 66;
/** Length of the line that points out of the region at a gate to another region (px). */
const EXIT_LEN = 30;

export interface RegionNode {
  name: string;
  security: number;
  x: number;
  y: number;
}

export interface RegionExitLine {
  from: string;
  /** The system across the border. */
  to: string;
  /** Where the line ends and its label starts. */
  x: number;
  y: number;
  /** The label reads to the right (true) or ends at the line (false). */
  right: boolean;
  label: string;
}

export interface RegionScene {
  id: number;
  name: string;
  nodes: Map<string, RegionNode>;
  links: [string, string][];
  exits: RegionExitLine[];
}

/** Security as EVE shows it: one decimal, and anything above 0.0 shows at least 0.1. */
export function secText(s: number): string {
  return s > 0 && s < 0.05 ? "0.1" : (Math.round(s * 10) / 10).toFixed(1);
}

/** EVE's usual security colours, from 1.0 (blue) down to 0.0 and below (purple-red). */
const SEC_COLOURS = ["#8d3264", "#722020", "#bb1116", "#ce440f", "#dc6d07", "#f3fd82", "#71e554", "#60dba3", "#4ecef8", "#399aeb", "#2c75e1"];
export function secColour(s: number): string {
  const tenth = Math.max(0, Math.min(10, Math.round(Number(secText(s)) * 10)));
  return SEC_COLOURS[tenth];
}

export function layoutRegion(r: RegionMap): RegionScene {
  // Scale: median nearest-neighbour distance → NEAR px.
  const pts = r.systems;
  const nearest = pts
    .map((a) => Math.min(...pts.filter((b) => b !== a).map((b) => Math.hypot(a.x - b.x, a.y - b.y))))
    .filter((d) => Number.isFinite(d) && d > 0)
    .sort((a, b) => a - b);
  const median = nearest.length ? nearest[Math.floor(nearest.length / 2)] : 50;
  const s = NEAR / median;

  const nodes = new Map<string, RegionNode>();
  for (const p of pts) nodes.set(p.name, { name: p.name, security: p.security, x: p.x * s, y: p.y * s });

  // Exits point away from the middle of the region; several from one system fan out.
  const all = [...nodes.values()];
  const cx = all.reduce((t, n) => t + n.x, 0) / (all.length || 1);
  const cy = all.reduce((t, n) => t + n.y, 0) / (all.length || 1);
  const perSystem = new Map<string, number>();
  for (const e of r.exits) perSystem.set(e.from, (perSystem.get(e.from) ?? 0) + 1);
  const seen = new Map<string, number>();
  const exits: RegionExitLine[] = [];
  for (const e of r.exits) {
    const n = nodes.get(e.from);
    if (!n) continue;
    const i = seen.get(e.from) ?? 0;
    seen.set(e.from, i + 1);
    const count = perSystem.get(e.from) ?? 1;
    let angle = Math.atan2(n.y - cy, n.x - cx);
    if (!Number.isFinite(angle) || (n.x === cx && n.y === cy)) angle = -Math.PI / 2;
    angle += (i - (count - 1) / 2) * 0.45;
    const x = n.x + Math.cos(angle) * EXIT_LEN;
    const y = n.y + Math.sin(angle) * EXIT_LEN;
    exits.push({ from: e.from, to: e.to, x, y, right: Math.cos(angle) >= 0, label: `${e.to} › ${e.region}` });
  }
  return { id: r.id, name: r.name, nodes, links: r.links, exits };
}
