// The UPDATE READY tile word (src/updateword.ts). Run: npm test.

import assert from "node:assert/strict";
import test from "node:test";

import { busy, QUIET_MS, UPDATE_EVERY_MS, UPDATE_WORD_MS, UpdateWord } from "../../src/updateword.ts";

const tile = (extra = {}) => ({ in_fight: false, activity: [], ...extra });
const MIN = 60_000;

test("shows once when the update is ready, then every 4 hours while it waits", () => {
  const u = new UpdateWord();
  assert.equal(u.word(0), null, "nothing waits");
  u.set("0.2.0");
  const t0 = 10 * MIN;
  assert.deepEqual(u.word(t0), ["UPDATE READY", "0.2.0 · installs when you quit Vigil"]);
  assert.ok(u.word(t0 + UPDATE_WORD_MS - 1), "holds for 4 s");
  assert.equal(u.word(t0 + UPDATE_WORD_MS), null);
  assert.equal(u.word(t0 + UPDATE_EVERY_MS - 1), null, "not again before 4 hours");
  assert.ok(u.word(t0 + UPDATE_EVERY_MS), "again after 4 hours");
  u.set(null);
  assert.equal(u.word(t0 + 2 * UPDATE_EVERY_MS), null, "installed or gone: never again");
  assert.equal(u.waiting, null);
});

test("never during combat: it waits for 60 quiet seconds", () => {
  const u = new UpdateWord();
  u.set("0.2.0");
  u.note(0, true);
  assert.equal(u.word(1000), null, "in a fight");
  assert.equal(u.word(QUIET_MS - 1), null);
  assert.ok(u.word(QUIET_MS), "the first quiet moment");
  u.note(QUIET_MS + 1000, true);
  assert.equal(u.word(QUIET_MS + 1000), null, "a fight takes the tile back at once");
});

test("a newer version shows again at once", () => {
  const u = new UpdateWord();
  u.set("0.2.0");
  assert.ok(u.word(10 * MIN));
  u.set("0.2.0");
  assert.equal(u.word(10 * MIN + UPDATE_WORD_MS), null, "the same version keeps its timer");
  u.set("0.2.1");
  assert.deepEqual(u.word(11 * MIN)?.[1], "0.2.1 · installs when you quit Vigil");
});

test("busy: a fight, or combat lines of the character's own", () => {
  assert.equal(busy([]), false);
  assert.equal(busy([tile(), tile({ activity: [{ kind: "mining", value: 1 }] })]), false);
  assert.equal(busy([tile(), tile({ in_fight: true })]), true, "any character");
  for (const kind of ["shooting", "drones", "repping", "repped", "cap_chain"]) {
    assert.equal(busy([tile({ activity: [{ kind, value: 1 }] })]), true, kind);
  }
});
