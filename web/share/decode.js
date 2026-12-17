// Reads a Vigil share link (docs/design/SHARE.md; made by crates/share). A link is untrusted
// input: every count and length is checked, and anything odd is refused with a LinkError.

const MAX_PACKED = 8 * 1024;
const MAX_UNPACKED = 64 * 1024;
/** 2026-01-01T00:00Z in minutes since 1970: times are counted from here. */
const EPOCH_MIN = 1767225600 / 60;

/** `why`: "empty" (no data in the address), "newer" (a later format) or "broken". */
export class LinkError extends Error {
  constructor(why) {
    super(why);
    this.why = why;
  }
}
const broken = () => new LinkError("broken");

class Reader {
  constructor(bytes) {
    this.b = bytes;
    this.i = 0;
  }
  byte() {
    if (this.i >= this.b.length) throw broken();
    return this.b[this.i++];
  }
  /** A varint of at most 32 bits. */
  num() {
    let n = 0;
    for (let k = 0; k < 5; k++) {
      const b = this.byte();
      n += (b & 0x7f) * 2 ** (7 * k);
      if (!(b & 0x80)) {
        if (n > 0xffffffff) throw broken();
        return n;
      }
    }
    throw broken();
  }
  text() {
    const n = this.num();
    if (n > this.b.length - this.i) throw broken();
    const s = this.b.subarray(this.i, this.i + n);
    this.i += n;
    try {
      return new TextDecoder("utf-8", { fatal: true }).decode(s);
    } catch {
      throw broken();
    }
  }
  list(each) {
    const n = this.num();
    if (n > this.b.length - this.i) throw broken();
    return Array.from({ length: n }, () => each());
  }
  done() {
    if (this.i !== this.b.length) throw broken();
  }
}

function unbase64url(s) {
  if (!/^[A-Za-z0-9_-]+$/.test(s) || s.length > MAX_PACKED) throw broken();
  let bin;
  try {
    bin = atob(s.replace(/-/g, "+").replace(/_/g, "/"));
  } catch {
    throw broken();
  }
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

async function inflate(packed) {
  const reader = new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  const parts = [];
  let size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > MAX_UNPACKED) {
        void reader.cancel().catch(() => {});
        throw broken();
      }
      parts.push(value);
    }
  } catch {
    throw broken();
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

function readDscan(r) {
  const d = { kind: "dscan" };
  for (const k of ["ships", "others", "drones", "fighters", "structures", "wrecks", "npcs"]) d[k] = r.num();
  const pair = () => ({ code: r.byte(), n: r.num() });
  d.roles = r.list(() => r.num());
  d.signals = r.list(() => ({ code: r.byte(), hulls: r.list(() => ({ id: r.num(), n: r.num() })), more: r.num() }));
  d.conditions = r.list(pair);
  d.fleet = r.byte();
  d.lines = r.list(pair);
  d.threat = r.byte();
  return d;
}

function readLocal(r) {
  const l = { kind: "local" };
  for (const k of ["total", "dangerous", "wh", "unknown", "withStats", "restNpc", "rest"]) l[k] = r.num();
  const failed = r.byte();
  l.esiFailed = !!(failed & 1);
  l.zkillFailed = !!(failed & 2);
  const name = () => r.text() || null;
  l.corps = r.list(() => {
    const id = r.num();
    const flags = r.byte();
    return { id, npc: !!(flags & 1), wh: !!(flags & 2), count: r.num(), ticker: r.text(), name: name() };
  });
  l.alliances = r.list(() => ({ id: r.num(), ticker: r.text(), name: name() }));
  const place = (list) => {
    const i = r.num();
    if (i > list.length) throw broken();
    return i ? list[i - 1] : null;
  };
  l.pilots = r.list(() => ({ id: r.num() }));
  for (const p of l.pilots) p.corp = place(l.corps);
  for (const p of l.pilots) p.alliance = place(l.alliances);
  for (const p of l.pilots) {
    const flags = r.byte();
    p.dangerous = !!(flags & 1);
    p.wh = !!(flags & 2);
    p.stats = flags & 4 ? {} : null;
  }
  for (const p of l.pilots) if (p.stats) p.stats = { kills: r.num(), danger: r.num() };
  for (const p of l.pilots) p.name = name();
  return l;
}

/** The analysis in an address's "#…" part: `{ kind, at (ms), system (ID or null), … }`. */
export async function decode(hash) {
  const text = hash.replace(/^#/, "");
  if (!text) throw new LinkError("empty");
  const [version, kind, data, ...more] = text.split(".");
  if (/^v\d+$/.test(version) && Number(version.slice(1)) > 1) throw new LinkError("newer");
  if (version !== "v1" || !data || more.length || !["d", "l"].includes(kind)) throw broken();
  const r = new Reader(await inflate(unbase64url(data)));
  const hasSystem = r.byte() & 1;
  const at = (EPOCH_MIN + r.num()) * 60_000;
  const system = hasSystem ? r.num() : null;
  const body = kind === "d" ? readDscan(r) : readLocal(r);
  r.done();
  return { at, system, ...body };
}
