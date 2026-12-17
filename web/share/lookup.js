// Who is in a pasted Local: names to IDs, then corporations and alliances, from ESI. The same
// calls as Vigil makes (src-tauri/src/local.rs), without zKillboard (owner, 2026-12-16).

import { esi } from "./esi.js";
import { fillNames } from "./names.js";

const AT_ONCE = 3;
/** Tickers need a call per group: the biggest ones first, at most this many. */
const MAX_GROUPS = 150;
const npcCorp = (id) => id >= 1_000_000 && id < 2_000_000;

const chunks = (list, n) => Array.from({ length: Math.ceil(list.length / n) }, (_, i) => list.slice(i * n, i * n + n));

/**
 * `names`: the pasted names; `wh`: { alliances, corporations } (IDs of known wormhole groups).
 * Gives { pilots, failed }, pilots as crates/share-wasm takes them. Never throws: what could not
 * be looked up stays empty and `failed` is true.
 */
export async function lookUp(names, wh, step = () => {}, ask = fetch) {
  const unique = [...new Set(names)];
  const ids = new Map();
  const of = new Map();
  const orgs = new Map();
  let failed = false;
  const listed = { alliances: new Set(wh.alliances), corporations: new Set(wh.corporations) };

  try {
    step(`Looking up ${unique.length} ${unique.length === 1 ? "name" : "names"}…`);
    for (const some of chunks(unique, 500)) {
      for (const c of (await esi("/universe/ids/", some, ask))?.characters ?? []) ids.set(c.name.toLowerCase(), c.id);
    }
    for (const some of chunks([...new Set(ids.values())], 500)) {
      for (const a of (await esi("/characters/affiliation/", some, ask)) ?? []) of.set(a.character_id, a);
    }

    const size = new Map();
    for (const a of of.values()) {
      for (const [kind, id] of [["corporations", a.corporation_id], ["alliances", a.alliance_id]]) {
        if (!id) continue;
        if (!orgs.has(id)) orgs.set(id, { id, kind, name: null, ticker: null, npc: kind === "corporations" && npcCorp(id) });
        size.set(id, (size.get(id) ?? 0) + 1);
      }
    }
    const queue = [...orgs.values()].filter((o) => !o.npc).sort((a, b) => size.get(b.id) - size.get(a.id)).slice(0, MAX_GROUPS);
    const all = queue.length;
    const work = async () => {
      for (let o = queue.shift(); o; o = queue.shift()) {
        step(`Corporations and alliances: ${all - queue.length} of ${all}…`);
        const info = await esi(`/${o.kind}/${o.id}/`, null, ask).catch((e) => {
          queue.length = 0;
          throw e;
        });
        if (info) [o.name, o.ticker] = [info.name ?? null, info.ticker ?? null];
      }
    };
    const done = await Promise.allSettled(Array.from({ length: AT_ONCE }, work));
    failed = done.some((d) => d.status === "rejected");
    // Names only, for NPC corporations and anything past the limit.
    if (!failed) await fillNames({ pilots: [], corps: [...orgs.values()], alliances: [] }, ask);
  } catch {
    failed = true;
  }

  const pilots = unique.map((name) => {
    const id = ids.get(name.toLowerCase()) ?? null;
    const a = of.get(id);
    return {
      name,
      id,
      corp: orgs.get(a?.corporation_id) ?? null,
      alliance: orgs.get(a?.alliance_id) ?? null,
      wh: !!a && (listed.corporations.has(a.corporation_id) || listed.alliances.has(a.alliance_id)),
    };
  });
  return { pilots, failed };
}
