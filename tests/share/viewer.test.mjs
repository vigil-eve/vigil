// The share viewer reads the links Vigil makes (samples.json comes from crates/share's tests).
// Run: npm test. All names and IDs are invented.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { deflateRawSync } from "node:zlib";

import { decode, LinkError } from "../../web/share/decode.js";
import { fillNames } from "../../web/share/names.js";
import { start } from "../../web/share/engine.js";
import { lookUp } from "../../web/share/lookup.js";
import { groups, summary, when } from "../../web/share/view.js";
import { condition, FLEETS, line, SIGNALS } from "../../web/share/words.js";

const read = (p) => JSON.parse(readFileSync(new URL(p, import.meta.url), "utf8"));
const samples = read("samples.json");
const hash = (link) => link.slice(link.indexOf("#"));
const why = (w) => (e) => e instanceof LinkError && e.why === w;

test("a d-scan link says what Vigil said", async () => {
  const d = await decode(hash(samples.dscan.link));
  const ships = read("../../web/share/ships.json");
  const { words } = samples.dscan;
  assert.equal(d.kind, "dscan");
  assert.equal(new Date(d.at).toISOString(), "2026-12-16T19:42:00.000Z");
  assert.equal(d.system, 31000005);
  assert.deepEqual(d.lines.map(line), words.lines);
  assert.equal(FLEETS[d.fleet - 1], words.fleet);
  assert.deepEqual(d.conditions.map((c) => condition(c, d.wrecks)).map((c) => [c.what, c.why]), words.conditions);
  assert.deepEqual(d.signals.map((s) => [SIGNALS[s.code][0], SIGNALS[s.code][1], s.hulls.map((x) => [ships[x.id], x.n])]), words.signals);
});

test("the viewer knows every word Vigil can use", () => {
  assert.deepEqual(FLEETS, samples.all_words.fleets);
  assert.deepEqual(SIGNALS, samples.all_words.signals);
  assert.deepEqual(samples.all_words.lines.map((_, code) => line({ code, n: 9 })), samples.all_words.lines);
  assert.equal(line({ code: 99, n: 1 }), "");
  assert.equal(condition({ code: 99, n: 1 }, 0), null);
});

test("a hidden system is not in the link", async () => {
  assert.equal((await decode(hash(samples.dscan_hidden.link))).system, null);
});

test("a Local link says what Vigil said", async () => {
  const l = await decode(hash(samples.local.link));
  assert.deepEqual([l.total, l.dangerous, l.wh], [samples.local.total, samples.local.dangerous, samples.local.wh]);
  assert.deepEqual(l.pilots.map((p) => [p.id, p.name, p.stats && [p.stats.kills, p.stats.danger], p.dangerous, p.wh, p.corp?.ticker ?? null]), samples.local.pilots);
});

test("a big Local keeps its totals, and its groups add up", async () => {
  const l = await decode(hash(samples.local_big.link));
  assert.equal(l.total, samples.local_big.total);
  assert.ok(l.pilots.length < l.total);
  assert.equal(groups(l).reduce((n, g) => n + g.n, 0), l.total - l.unknown);
  assert.ok(groups(l).length <= 9);
});

test("broken, newer and empty links give a reason, never another error", async () => {
  const good = hash(samples.local.link);
  for (let i = 1; i < good.length; i++) await assert.rejects(decode(good.slice(0, i)), (e) => e instanceof LinkError, `cut at ${i}`);
  for (let i = 6; i < good.length; i++) {
    const changed = good.slice(0, i) + (good[i] === "A" ? "B" : "A") + good.slice(i + 1);
    await decode(changed).catch((e) => assert.ok(e instanceof LinkError, `changed at ${i}: ${e}`));
  }
  const raw = (kind, bytes) => `#v1.${kind}.${deflateRawSync(Buffer.from(bytes)).toString("base64url")}`;
  await assert.rejects(decode(raw("l", new Uint8Array(10_000_000))), why("broken"), "unpacks too large");
  await assert.rejects(decode(raw("d", [0, 0, 1, 1, 1, 1, 1, 1, 1, 255, 255, 255, 255, 15])), why("broken"), "a list longer than the data");
  await assert.rejects(decode("#v2.d.AAAA"), why("newer"));
  await assert.rejects(decode("#hello"), why("broken"));
  await assert.rejects(decode(""), why("empty"));
});

test("missing names come from ESI; one unknown ID does not lose the others", async () => {
  const l = await decode(hash(samples.local_big.link));
  assert.ok(l.pilots.every((p) => p.name === null));
  const bad = l.pilots[3].id;
  let calls = 0;
  const esi = async (url, { body, credentials }) => {
    calls++;
    assert.equal(url, "https://esi.evetech.net/universe/names/");
    assert.equal(credentials, "omit");
    const ids = JSON.parse(body);
    if (ids.includes(bad)) return { ok: false, status: 404 };
    return { ok: true, status: 200, json: async () => ids.map((id) => ({ id, name: `Name ${id}` })) };
  };
  assert.equal(await fillNames(l, esi), true);
  assert.ok(calls <= 12);
  assert.equal(l.pilots[3].name, null);
  assert.equal(l.pilots.at(-1).name, `Name ${l.pilots.at(-1).id}`);
  const down = await decode(hash(samples.local_big.link));
  assert.equal(await fillNames(down, async () => Promise.reject(new TypeError("offline"))), false);
});

test("a link with names asks ESI nothing", async () => {
  const l = await decode(hash(samples.local.link));
  await fillNames(l, () => assert.fail("no call"));
});

const VIEWER = "https://vigil-eve.github.io/vigil/share/";
const AT = Date.UTC(2026, 11, 16, 19, 42);
const engine = async () => start(readFileSync(new URL("../../web/share/vigil.wasm", import.meta.url)));

test("a d-scan pasted on the page gives the very link Vigil makes", async () => {
  const ask = await engine();
  const text = samples.dscan.text;
  assert.equal(ask({ op: "read", text }).kind, "dscan");
  // Wherever the text was copied from: plain line ends too.
  for (const t of [text, text.replaceAll("\r\n", "\n")]) {
    assert.equal(ask({ op: "dscan", text: t, jspace: true, viewer: VIEWER, at: AT, system: 31000005 }).link, samples.dscan.link);
  }
  assert.throws(() => ask({ op: "dscan", text: "hello", jspace: true, viewer: VIEWER, at: AT, system: null }));
  assert.equal(ask({ op: "read", text: "<b>no</b>" }).kind, null);
});

test("the summary line is the same as Vigil's", async () => {
  const ships = read("../../web/share/ships.json");
  assert.equal(summary(await decode(hash(samples.dscan.link)), ships), samples.dscan.summary);
  assert.equal(summary(await decode(hash(samples.local.link)), ships), samples.local.summary);
});

/** A pretend ESI: names → IDs, corporations and alliances, all invented. */
const pretend = (over = () => undefined) => async (url, { body }) => {
  const path = new URL(url).pathname;
  const json = (v) => ({ ok: true, status: 200, headers: new Headers(), json: async () => v });
  const other = over(path);
  if (other) return other;
  const sent = body && JSON.parse(body);
  if (path === "/universe/ids/") return json({ characters: sent.filter((n) => n !== "Nobody Here").map((name, i) => ({ id: 2112000001 + i, name })) });
  if (path === "/characters/affiliation/") return json(sent.map((id, i) => (i === 2 ? { character_id: id, corporation_id: 1000001 } : { character_id: id, corporation_id: 98000001, alliance_id: 99000001 })));
  if (path === "/corporations/98000001/") return json({ name: "Test Corp", ticker: "TSTC" });
  if (path === "/alliances/99000001/") return json({ name: "Test Alliance", ticker: "TSTA" });
  if (path === "/universe/names/") return json(sent.map((id) => ({ id, name: `Name ${id}` })));
  return { ok: false, status: 404, headers: new Headers() };
};
const NAMES = ["Test Pilot Alpha", "Test Pilot Bravo", "Test Pilot Charlie", "Nobody Here", "Test Pilot Alpha"];

test("a Local pasted on the page: corporations, WH tags, no danger stats", async () => {
  const { pilots, failed } = await lookUp(NAMES, { alliances: [99000001], corporations: [] }, () => {}, pretend());
  assert.equal(failed, false);
  const { link } = (await engine())({ op: "local", pilots, esi_failed: failed, viewer: VIEWER, at: AT, system: null });
  const l = await decode(hash(link));
  assert.deepEqual([l.total, l.unknown, l.wh, l.dangerous, l.withStats], [4, 1, 2, 0, 0]);
  assert.deepEqual(l.pilots.map((p) => [p.name, p.corp.name, p.alliance?.ticker ?? null, p.wh]), [
    ["Test Pilot Alpha", "Test Corp", "TSTA", true],
    ["Test Pilot Bravo", "Test Corp", "TSTA", true],
    ["Test Pilot Charlie", "Name 1000001", null, false],
  ]);
  assert.equal(summary(l, {}), "Vigil Local: 4 · 2 in WH groups · biggest: [TSTC] ×2");
});

test("ESI busy or gone: what is known still shows, and it stops asking", async () => {
  let asked = 0;
  const busy = pretend((path) => (path.startsWith("/corporations/") ? (asked++, { ok: false, status: 420, headers: new Headers() }) : undefined));
  const half = await lookUp(NAMES, { alliances: [], corporations: [] }, () => {}, busy);
  assert.deepEqual([half.failed, asked, half.pilots[0].id, half.pilots[0].corp.name], [true, 1, 2112000001, null]);
  const gone = await lookUp(NAMES, { alliances: [], corporations: [] }, () => {}, async () => Promise.reject(new TypeError("offline")));
  assert.deepEqual([gone.failed, gone.pilots.length, gone.pilots.every((p) => p.id === null)], [true, 4, true]);
});

test("the scan time and its age", () => {
  const at = Date.UTC(2026, 11, 16, 19, 42);
  assert.equal(when(at, at + 12 * 60_000), "Scanned 19:42 EVE · 12 min ago");
  assert.equal(when(at, at - 5000), "Scanned 19:42 EVE · just now");
  assert.equal(when(at, at + 125 * 60_000), "Scanned 19:42 EVE · 2 h 05 min ago");
  assert.equal(when(at, at + 3 * 86_400_000), "Scanned 2026-12-16 19:42 EVE · 3 days ago");
});
