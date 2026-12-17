// The tile's name-line tags (src/tiletags.ts). Run: npm test.

import assert from "node:assert/strict";
import test from "node:test";

import { threatTag } from "../../src/tiletags.ts";

test("SYSTEM QUIET gives way to an INTEL tag; ACTIVE and DANGER always show", () => {
  assert.equal(threatTag("quiet", false), "quiet");
  assert.equal(threatTag("quiet", true), "");
  assert.equal(threatTag("active", true), "active");
  assert.equal(threatTag("danger", true), "danger");
});

test("no tag while the level is not known", () => {
  assert.equal(threatTag(undefined, false), "");
  assert.equal(threatTag("unknown", true), "");
});
