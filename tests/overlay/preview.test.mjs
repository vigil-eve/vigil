// Client previews (src/preview.ts, docs/design/CLIENT_PREVIEW.md): the unit's geometry, the
// layout of units, per-pilot overrides, the zoom and the picture's opacity. Run: npm test.

import assert from "node:assert/strict";
import test from "node:test";

import {
  DOCKED, GAP, INSET, REST, TILE_H, aspectOf, freeSpot, overlaps, pictureOpacity, pilotChoice, pilotsChanged, radius, tileWidth, unit, zoomRect,
} from "../../src/preview.ts";

const W = tileWidth(true); // the main tile, 320 at 100%
const near = (a, b, msg) => assert.ok(Math.abs(a - b) < 1e-6, `${msg ?? ""} ${a} ≈ ${b}`);
const shape = (r) => r.w / r.h;

test("top and bottom: the tile's width times Size, the client's own shape, 4 px away, centred", () => {
  for (const size of [0.75, 1, 1.25, 1.5]) {
    for (const side of ["top", "bottom"]) {
      const u = unit(side, W, TILE_H, size, 16 / 9);
      near(u.frame.w, W * size, `${side} ${size}: width`);
      near(shape(u.picture), 16 / 9, "the picture keeps the client's shape");
      near(u.frame.x + u.frame.w / 2, W / 2, "centred on the tile");
      near(u.picture.x - u.frame.x, INSET, "the picture is inset in its frame");
      if (side === "top") near(u.frame.y + u.frame.h, -GAP, "4 px above the tile");
      else near(u.frame.y, TILE_H + GAP, "4 px below the tile");
    }
  }
  // A 4:3 client is taller than a 16:9 one at the same width.
  assert.ok(unit("top", W, TILE_H, 1, 4 / 3).frame.h > unit("top", W, TILE_H, 1, 16 / 9).frame.h);
  // An alt's tile is narrower: so is its preview.
  near(unit("top", tileWidth(false), TILE_H, 1, 16 / 9).frame.w, 260);
});

test("left and right: scaled to the tile's height, one flush strip, Size does not apply", () => {
  for (const side of ["left", "right"]) {
    const a = unit(side, W, TILE_H, 1, 16 / 9);
    const b = unit(side, W, TILE_H, 1.5, 16 / 9);
    assert.deepEqual(a.frame, b.frame, "Size does not apply");
    near(a.frame.h, TILE_H, "as tall as the tile");
    near(a.frame.y, 0);
    near(shape(a.picture), 16 / 9);
    if (side === "left") near(a.frame.x + a.frame.w, -GAP);
    else near(a.frame.x, W + GAP);
  }
});

test("corners facing the other piece are squared", () => {
  assert.deepEqual(unit("top", W, TILE_H, 1, 16 / 9).square, { tile: ["tl", "tr"], preview: ["bl", "br"] }, "top at 100%: one object");
  assert.deepEqual(unit("bottom", W, TILE_H, 1, 16 / 9).square, { tile: ["bl", "br"], preview: ["tl", "tr"] });
  assert.deepEqual(unit("top", W, TILE_H, 0.75, 16 / 9).square, { tile: [], preview: ["bl", "br"] }, "narrower: the tile's corners stay round");
  assert.deepEqual(unit("top", W, TILE_H, 1.25, 16 / 9).square, { tile: ["tl", "tr"], preview: [] }, "wider: the preview's corners stay round");
  assert.deepEqual(unit("left", W, TILE_H, 1, 16 / 9).square, { tile: ["tl", "bl"], preview: ["tr", "br"] });
  assert.deepEqual(unit("right", W, TILE_H, 1, 16 / 9).square, { tile: ["tr", "br"], preview: ["tl", "bl"] });
  assert.equal(radius(["tl", "tr"]), "2px 2px 6px 6px");
  assert.equal(radius([]), "6px 6px 6px 6px");
});

test("the main tile's controls stay on the unit's outside edges", () => {
  const top = unit("top", W, TILE_H, 1, 16 / 9);
  assert.deepEqual(top.sites, { x: top.frame.x, y: top.frame.y }, "the tab row rides the preview's top edge, from its left");
  assert.deepEqual(top.power, { x: top.frame.x + top.frame.w, y: top.frame.y }, "power on the unit's top-right corner");
  assert.equal("map" in top, false, "no MAP tab on the right edge any more: it is first in the tab row");

  const narrow = unit("top", W, TILE_H, 0.75, 16 / 9);
  assert.deepEqual(narrow.power, { x: narrow.frame.x + narrow.frame.w, y: narrow.frame.y });
  assert.equal(narrow.sites.x, narrow.frame.x);

  const right = unit("right", W, TILE_H, 1, 16 / 9);
  assert.deepEqual(right.power, { x: right.frame.x + right.frame.w, y: 0 });
  assert.deepEqual(right.sites, { x: 0, y: 0 });

  const left = unit("left", W, TILE_H, 1, 16 / 9);
  assert.deepEqual(left.sites, { x: left.frame.x, y: 0 }, "docked left: tabs from the preview's left");
  assert.deepEqual(left.power, { x: W, y: 0 });

  const bottom = unit("bottom", W, TILE_H, 1, 16 / 9);
  assert.deepEqual([bottom.sites, bottom.power], [{ x: 0, y: 0 }, { x: W, y: 0 }], "docked below: nothing moves");

  assert.deepEqual(top.free, ["bottom", "left", "right"], "unlocked arrows on the tile's free sides");
});

test("the layout's room is exactly the unit beyond the tile", () => {
  const top = unit("top", W, TILE_H, 1, 16 / 9);
  assert.deepEqual(top.room, { top: top.frame.h + GAP, right: 0, bottom: 0, left: 0 });
  const wide = unit("bottom", W, TILE_H, 1.5, 16 / 9);
  near(wide.room.left, (W * 1.5 - W) / 2, "a wider preview needs room on both sides");
  near(wide.room.right, wide.room.left);
  near(wide.room.bottom, wide.frame.h + GAP);
  const right = unit("right", W, TILE_H, 1, 16 / 9);
  near(right.room.right, right.frame.w + GAP);
  assert.equal(right.room.top + right.room.bottom + right.room.left, 0);
});

/** A unit's box on the screen: a tile at (x, y) and its preview. */
const unitBox = (x, y, u, w = W) => ({ x: x - u.room.left, y: y - u.room.top, w: w + u.room.left + u.room.right, h: TILE_H + u.room.top + u.room.bottom });

test("units are spaced whole: horizontally, then the next row, never covering a neighbour", () => {
  const EDGE = 8;
  for (const side of ["top", "bottom", "left", "right"]) {
    const u = unit(side, W, TILE_H, 1.25, 16 / 9);
    const box = unitBox(0, 0, u);
    const placed = [];
    for (let i = 0; i < 7; i++) {
      const spot = freeSpot(placed, box.w, box.h, { x: EDGE, y: EDGE }, EDGE, 1600);
      for (const p of placed) assert.ok(!overlaps(spot, p, EDGE - 0.001), `${side}: unit ${i} keeps the gap`);
      assert.ok(spot.x + spot.w <= 1600, "stays on the screen's width");
      placed.push(spot);
    }
    assert.equal(placed[1].y, placed[0].y, "side by side first");
    assert.equal(placed[1].x, placed[0].x + box.w + EDGE, "the gap between units is the gap between tiles");
    assert.ok(placed.some((p) => p.y === EDGE + box.h + EDGE), "then a new row under the first");
  }
});

test("previews off: the free layout is exactly as before (no room, tiles placed as today)", () => {
  const spot = freeSpot([{ x: 8, y: 8, w: 330, h: 64 }], 270, 64, { x: 8, y: 8 }, 8, 1600);
  assert.deepEqual(spot, { x: 346, y: 8, w: 270, h: 64 });
});

test("per-pilot side and size override the settings; RESET puts every pilot back", () => {
  const s = { preview_side: "bottom", preview_size: 1.25, preview_pilots: { "Test Pilot Alpha": { side: "left" }, "Test Pilot Bravo": { size: 0.6 } } };
  assert.deepEqual(pilotChoice(s, "Test Pilot Alpha"), { side: "left", size: 1.25 });
  assert.deepEqual(pilotChoice(s, "Test Pilot Bravo"), { side: "bottom", size: 0.6 });
  assert.deepEqual(pilotChoice(s, "Test Pilot Charlie"), { side: "bottom", size: 1.25 });
  assert.equal(pilotsChanged(s), 2);
  const reset = { ...s, preview_pilots: {} };
  assert.deepEqual(pilotChoice(reset, "Test Pilot Alpha"), { side: "bottom", size: 1.25 });
  assert.equal(pilotsChanged(reset), 0);
  // Defaults, an old settings file, and nonsense.
  assert.deepEqual(pilotChoice({}, "Test Pilot Alpha"), { side: "top", size: 1 });
  assert.deepEqual(pilotChoice({ preview_side: "middle", preview_pilots: { X: { side: "up", size: 9 } } }, "X"), { side: "top", size: 2 });
  assert.equal(pilotsChanged({ preview_pilots: { X: {} } }), 0);
});

test("a client's shape, or 16:9 while it is not known", () => {
  near(aspectOf([2560, 1440]), 16 / 9);
  near(aspectOf([1024, 768]), 4 / 3);
  near(aspectOf(null), 16 / 9);
  near(aspectOf([0, 0]), 16 / 9);
  near(aspectOf([100, 0]), 16 / 9);
});

test("zoom grows away from the tile, stays on the monitor, keeps the shape, and moves nothing else", () => {
  const work = { x: 0, y: 0, w: 2560, h: 1400 };
  const pic = { x: 1000, y: 500, w: 320, h: 180 };
  assert.equal(zoomRect(pic, "top", 1, work, 3), null, "Off (1×)");
  const top = zoomRect(pic, "top", 3, work, 3);
  assert.deepEqual(top, { x: 677, y: 137, w: 966, h: 546 }, "3×: anchored at the edge facing the tile, centred");
  near(top.y + top.h, pic.y + pic.h + 3, "its bottom stays at the preview's bottom (the tile side)");
  const bottom = zoomRect(pic, "bottom", 3, work, 3);
  assert.equal(bottom.y, pic.y - 3);
  const left = zoomRect(pic, "left", 2, work, 3);
  assert.equal(left.x + left.w, pic.x + pic.w + 3);
  const right = zoomRect(pic, "right", 2, work, 3);
  assert.equal(right.x, pic.x - 3);
  // At the screen's edge: shifted in.
  const edge = zoomRect({ x: 2400, y: 10, w: 150, h: 84 }, "bottom", 4, work, 3);
  assert.ok(edge.x >= 0 && edge.x + edge.w <= 2560 && edge.y >= 0 && edge.y + edge.h <= 1400);
  // 10× of a big preview: capped to the work area, the client's shape kept.
  const big = zoomRect(pic, "top", 10, work, 3);
  assert.ok(big.w <= 2560 && big.h <= 1400);
  near(Math.round(((big.w - 6) / (big.h - 6)) * 100) / 100, Math.round((16 / 9) * 100) / 100, "shape kept");
  // The layout does not depend on the zoom: the units' boxes are the same before and after.
  const u = unit("top", W, TILE_H, 1, 16 / 9);
  const before = JSON.stringify([unitBox(10, 300, u), unitBox(400, 300, u)]);
  zoomRect(pic, "top", 10, work, 3);
  assert.equal(JSON.stringify([unitBox(10, 300, u), unitBox(400, 300, u)]), before);
});

test("the picture's opacity: the setting, dimmed at rest, brighter on hover, docked dims it", () => {
  near(pictureOpacity(1, true, false), 1);
  near(pictureOpacity(1, false, false), REST);
  near(pictureOpacity(0.6, true, false), 0.6);
  near(pictureOpacity(1, true, true), DOCKED);
  near(pictureOpacity(0.1, true, false), 0.4, "never below 40%");
  near(pictureOpacity(undefined, true, false), 1);
});
