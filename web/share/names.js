// Names a link leaves out to stay short: asked from ESI, IDs only.

import { esi } from "./esi.js";

/** ESI takes 1,000 IDs at once; a link never holds that many. */
const AT_ONCE = 500;
/** One unknown ID fails a whole request, so a refused list is split; never more calls than this. */
const MAX_CALLS = 12;

/** Fills in the missing names of a Local; true if any was found. */
export async function fillNames(l, ask = fetch) {
  const holders = new Map();
  for (const x of [...l.pilots, ...l.corps, ...l.alliances]) {
    if (x.name) continue;
    if (!holders.has(x.id)) holders.set(x.id, []);
    holders.get(x.id).push(x);
  }
  const queue = [];
  const ids = [...holders.keys()];
  for (let i = 0; i < ids.length; i += AT_ONCE) queue.push(ids.slice(i, i + AT_ONCE));
  let found = false;
  for (let calls = 0; queue.length && calls < MAX_CALLS; calls++) {
    const some = queue.shift();
    let list;
    try {
      list = await esi("/universe/names/", some, ask);
    } catch {
      // Busy or not reachable: leave it; the page shows IDs instead.
      break;
    }
    if (list === null && some.length > 1) {
      const half = Math.ceil(some.length / 2);
      queue.push(some.slice(0, half), some.slice(half));
    }
    for (const { id, name } of Array.isArray(list) ? list : []) {
      if (typeof name !== "string") continue;
      for (const x of holders.get(id) ?? []) {
        x.name = name;
        found = true;
      }
    }
  }
  return found;
}
