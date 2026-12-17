// J-space chain for the travel window: which systems to draw, the connections between them,
// and a top-down tree layout (START at the top, one row per jump). Pure: no drawing here.
//
// The chain is shared by every character: J-space systems anyone visited this run, plus the
// k-space systems reached straight from one (exits). Connections come from the paths (no hole
// types). Each J-space system also gets a dashed "not visited" tile per static wormhole, unless
// a visited neighbour of the same kind is probably that static.

import type { SystemInfo, Visit } from "./types";

export type NodeKind = "j" | "k" | "static";

export interface ChainNode {
  /** System name; statics: "static:<system>:<n>". */
  id: string;
  kind: NodeKind;
  /** Grid position: column (may be fractional, parents sit over their children) and row. */
  col: number;
  row: number;
  /** Some character started here (START). */
  start: boolean;
  /** Statics: where the hole leads (hs, ls, ns, c1..c6, …). */
  dest?: string;
}

export interface Chain {
  nodes: Map<string, ChainNode>;
  /** Connections, each once (system names). */
  links: [string, string][];
  /** Dashed lines from a system to its unvisited statics. */
  staticLinks: [string, string][];
}

const J_CODE = /^J\d{6}$/;

export function isJ(name: string, systems: Record<string, SystemInfo>): boolean {
  const info = systems[name];
  return info ? info.space === "j" : J_CODE.test(name);
}

/** The kind of space a system is, in the words statics use (hs, ls, ns, c1..c6, …). */
export function kindOf(info: SystemInfo | undefined): string | undefined {
  if (!info) return undefined;
  if (info.space === "j") return info.class ?? undefined;
  if (info.region === "Pochven") return "pochven";
  const sec = info.security ?? 0;
  return sec >= 0.45 ? "hs" : sec > 0 ? "ls" : "ns";
}

const linked = (v: Visit) => v.via === "gate" || v.via === "other";
const pairKey = (a: string, b: string) => (a < b ? `${a}\u0000${b}` : `${b}\u0000${a}`);

export function buildChain(paths: Record<string, Visit[]>, systems: Record<string, SystemInfo>): Chain {
  const j = (s: string) => isJ(s, systems);
  const firstSeen = new Map<string, number>();
  const startAt = new Map<string, number>();
  const edges = new Map<string, [string, string]>();
  const names = new Set<string>();

  for (const path of Object.values(paths)) {
    path.forEach((v, i) => {
      if (v.via === "start" && j(v.system)) startAt.set(v.system, Math.min(startAt.get(v.system) ?? Infinity, v.at));
      if (j(v.system)) names.add(v.system);
      firstSeen.set(v.system, Math.min(firstSeen.get(v.system) ?? Infinity, v.at));
      const prev = path[i - 1];
      if (prev && linked(v) && prev.system !== v.system && (j(prev.system) || j(v.system))) {
        names.add(prev.system).add(v.system);
        edges.set(pairKey(prev.system, v.system), [prev.system, v.system]);
      }
    });
  }

  const neighbours = new Map<string, string[]>();
  for (const n of names) neighbours.set(n, []);
  for (const [a, b] of edges.values()) {
    neighbours.get(a)!.push(b);
    neighbours.get(b)!.push(a);
  }
  const seen = (s: string) => firstSeen.get(s) ?? Infinity;
  for (const list of neighbours.values()) list.sort((a, b) => seen(a) - seen(b) || a.localeCompare(b));

  // Unvisited statics of each J-space system, as extra children.
  const statics = new Map<string, string[]>();
  for (const n of names) {
    const info = systems[n];
    if (!info || info.space !== "j") continue;
    const found = neighbours.get(n)!.map((x) => kindOf(systems[x]));
    const missing: string[] = [];
    for (const dest of info.statics) {
      const i = found.indexOf(dest);
      if (i >= 0) found.splice(i, 1);
      else missing.push(dest);
    }
    statics.set(n, missing);
  }

  // Roots: per connected group, the earliest START, else the system seen first.
  const rootScore = (s: string) => [startAt.has(s) ? 0 : 1, startAt.get(s) ?? seen(s)] as const;
  const ordered = [...names].sort((a, b) => {
    const [ra, ta] = rootScore(a);
    const [rb, tb] = rootScore(b);
    return ra - rb || ta - tb || a.localeCompare(b);
  });

  const nodes = new Map<string, ChainNode>();
  const links: [string, string][] = [...edges.values()];
  const staticLinks: [string, string][] = [];
  const children = new Map<string, string[]>();
  let slot = 0;

  const place = (id: string, row: number): number => {
    const kids = children.get(id) ?? [];
    let col: number;
    if (!kids.length) col = slot++;
    else {
      const cols = kids.map((k) => place(k, row + 1));
      col = (cols[0] + cols[cols.length - 1]) / 2;
    }
    const node = nodes.get(id)!;
    node.col = col;
    node.row = row;
    return col;
  };

  for (const root of ordered) {
    if (nodes.has(root)) continue;
    // Breadth first: each system hangs under the first system that reached it.
    const queue = [root];
    nodes.set(root, { id: root, kind: j(root) ? "j" : "k", col: 0, row: 0, start: startAt.has(root) });
    while (queue.length) {
      const at = queue.shift()!;
      const kids: string[] = [];
      for (const next of neighbours.get(at) ?? []) {
        if (nodes.has(next)) continue;
        nodes.set(next, { id: next, kind: j(next) ? "j" : "k", col: 0, row: 0, start: startAt.has(next) });
        kids.push(next);
        queue.push(next);
      }
      (statics.get(at) ?? []).forEach((dest, i) => {
        const id = `static:${at}:${i}`;
        nodes.set(id, { id, kind: "static", col: 0, row: 0, start: false, dest });
        kids.push(id);
        staticLinks.push([at, id]);
      });
      children.set(at, kids);
    }
    if (slot > 0) slot += 0.5; // a little room between separate chains
    place(root, 0);
  }
  return { nodes, links, staticLinks };
}

/** Words for a static's destination on its dashed tile. */
export function destLabel(dest: string): string {
  const words: Record<string, string> = { hs: "HIGH-SEC", ls: "LOW-SEC", ns: "NULL-SEC", pochven: "POCHVEN", thera: "THERA" };
  return words[dest] ?? dest.toUpperCase();
}
