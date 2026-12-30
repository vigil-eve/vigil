// The tab row on top of the main tile (src/sitetabs.ts, TILES.md items 9 and 11): the External
// Mapper's MAP tab first, then the External Websites tabs; the room kept for them; their click
// areas; and where the row goes with a client preview docked. Run: npm test. Invented addresses only.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import {
  CORNER_ROOM, MAP_COLOURS, TAB_GAP, TAB_LEFT, TAB_OPEN, TAB_WIDTH, mapTabHtml, roomAbove, roomRight, rowEnd, rowHtml, siteTabs, tabHitRect, tabLeft, tabRow,
} from "../../src/sitetabs.ts";
import { MAIN_TOP_MIN, MAX_SIZE, MIN_SIZE, TILE_H, smallestSize, tileWidth, unit } from "../../src/preview.ts";

const read = (path) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const site = (url, extra = {}) => ({ url, letters: "", colour: "violet", open: false, ...extra });
const FOUR = siteTabs([site("https://maps.example.org"), site("https://intel.example.org"), site("https://fits.example.org"), site("https://wiki.example.org")]);
/** The tabs in a row's HTML, in order: "MAP" or the website's number. */
const order = (html) => [...html.matchAll(/data-(map|site)="(\d)"/g)].map((m) => (m[1] === "map" ? "MAP" : Number(m[2])));
const W = tileWidth(true);
const HALF_BUTTON = 9; // the power button is 18 px, centred on the corner

test("MAP comes first, the websites follow in Settings order, with no gaps", () => {
  const sites = siteTabs([site(""), site("https://maps.example.org"), site("ftp://x.example.org"), site("https://wiki.example.org")]);
  const row = tabRow(true, false, sites);
  assert.deepEqual(row.map((t) => (t.kind === "map" ? "MAP" : t.index)), ["MAP", 1, 3], "a website with no usable address leaves no gap");
  assert.deepEqual(order(rowHtml(row)), ["MAP", 1, 3]);
  // Positions: MAP at 12, then 54, 96, 138, 180 (36 px wide, 6 px apart).
  assert.deepEqual([0, 1, 2, 3, 4].map(tabLeft), [12, 54, 96, 138, 180]);
  assert.equal(rowEnd(5), 216, "MAP and four websites end at 216 px");
  assert.equal(rowEnd(0), 0);
});

test("no Mapper URL: no MAP tab, and the websites start in its place", () => {
  const row = tabRow(false, true, FOUR);
  assert.deepEqual(order(rowHtml(row)), [0, 1, 2, 3]);
  assert.equal(tabRow(false, false, []).length, 0, "no tabs at all");
  assert.deepEqual(order(rowHtml(tabRow(true, false, []))), ["MAP"], "MAP alone");
});

test("the MAP tab: a real button in its own cyan, lit while the External Mapper is open", () => {
  const rest = mapTabHtml(false);
  assert.match(rest, /^<button type="button" class="site-tab map-tab" /, "built like a website tab (same size, slide and click area)");
  assert.match(rest, /title="External mapper" aria-label="External mapper"/);
  assert.match(rest, /<span class="letters">MAP<\/span>/);
  assert.deepEqual(MAP_COLOURS, ["#3fc6d8", "#0e3b44"], "cyan border, dark cyan fill, as before");
  assert.match(rest, /--tab:#3fc6d8;--tab-fill:#0e3b44/);
  assert.match(mapTabHtml(true), /class="site-tab map-tab lit"/);
  const css = read("src/sitetabs.css");
  assert.match(css, /\.site-tab\.map-tab\.lit \{ border-color: #9cf2ff; background: #2fa9bb; box-shadow: 0 0 6px rgba\(63, 198, 216, 0\.55\); \}/, "lit: brighter cyan, soft glow");
});

test("the row's sizes in sitetabs.css match the numbers the overlay uses", () => {
  const css = read("src/sitetabs.css");
  assert.match(css, /left: 11px; \/\* 12 px from the tile's outer left edge \(1 px border\) \*\//);
  assert.equal(TAB_LEFT, 12);
  assert.match(css, /\.site-tab \{[^}]*width: 36px;[^}]*height: 8px;/s);
  assert.equal(TAB_WIDTH, 36);
  assert.match(css, /\.site-tabs \{[^}]*gap: 6px;/s);
  assert.equal(TAB_GAP, 6);
  assert.match(css, /\.site-tab\.out \{ height: 15px;/);
  assert.equal(TAB_OPEN, 15);
});

test("room: above for the tabs (MAP or a website), only the power button's on the right, in the three layouts", () => {
  assert.equal(roomAbove(0), CORNER_ROOM, "no tabs: the power button's 10 px");
  assert.equal(roomAbove(1), 17, "MAP alone keeps the room for the slide");
  assert.equal(roomAbove(5), 17);
  assert.equal(roomRight(), 10, "the old strip's 20 px is gone");
  const css = read("src/overlay.css");
  // Horizontal and vertical.
  assert.match(css, /#tiles\.has-tabs:not\(\.free\) \{ padding-top: max\(10px, calc\(1px \+ 17px \* var\(--main-zoom, 1\)\)\); \}/);
  assert.match(css, /#tiles:not\(\.free\):not\(\.column\) \.tile\.main \{ margin-right: calc\(10px \+ var\(--pv-r, 0px\)\); \}/);
  assert.match(css, /#tiles\.column \{ padding-right: max\(10px, calc\(1px \+ 10px \* var\(--main-zoom, 1\)\)\); \}/);
  assert.doesNotMatch(css, /has-mapper|mapper-tab|has-sites/, "nothing left of the right-edge strip");
  // Anywhere: the overlay keeps the same room around the main tile.
  const ts = read("src/overlay.ts");
  assert.match(ts, /return roomRight\(\) \* \(settings\.tile_scale\[name\] \?\? 1\);/);
  assert.match(ts, /return roomAbove\(shownTabs\(\)\) \* \(settings\.tile_scale\[name\] \?\? 1\);/);
  assert.match(ts, /box\.classList\.toggle\("has-tabs", shownTabs\(\) > 0\);/);
  assert.match(ts, /const shownTabs = \(\) => tabRow\(mapperReady\(\), false, shownSites\(\)\)\.length;/);
  assert.doesNotMatch(ts, /mapper-tab|has-mapper|TAB_ROOM/);
});

test("a tab's click area follows its slide, and shrinks back", () => {
  const rest = { left: 100.4, bottom: 50, width: 36, height: 8 };
  assert.deepEqual(tabHitRect(rest, false, 1), [100, 42, 36, 8], "at rest: the 8 px strip");
  assert.deepEqual(tabHitRect(rest, true, 1), [100, 35, 36, 15], "under the pointer: 15 px up from the tile's edge at once");
  assert.deepEqual(tabHitRect({ ...rest, width: 72, height: 16 }, true, 2), [100, 20, 72, 30], "scaled with the tile");
  assert.deepEqual(tabHitRect({ ...rest, height: 15 }, true, 1), [100, 35, 36, 15], "already out");
  assert.match(read("src/overlay.ts"), /if \(el\.classList\.contains\("site-tab"\)\) \{/, "MAP is a .site-tab: it uses the same rule");
});

test("with a preview, MAP rides the unit's top edge, first in the row, for each dock side", () => {
  const where = (side) => {
    const u = unit(side, W, TILE_H, 1, 16 / 9);
    return { x: u.sites.x + tabLeft(0), edge: u.sites.y, u };
  };
  const top = where("top");
  assert.deepEqual([top.x, top.edge], [top.u.frame.x + 12, top.u.frame.y], "docked top: on the preview's top edge");
  const left = where("left");
  assert.deepEqual([left.x, left.edge], [left.u.frame.x + 12, 0], "docked left: from the unit's left");
  for (const side of ["right", "bottom"]) {
    const o = where(side);
    assert.deepEqual([o.x, o.edge], [12, 0], `docked ${side}: on the tile`);
  }
});

test("the full row never reaches the power button", () => {
  // On the tile: the tile's size scales the row and the button together.
  assert.ok(rowEnd(5) <= W - HALF_BUTTON - 6, "on the main tile, at any tile size");
  // The main's preview on top carries both: from 75% of the tile's width the row clears it.
  assert.equal(MAIN_TOP_MIN, 0.75);
  assert.equal(smallestSize("top", true), 0.75);
  for (const [side, main] of [["top", false], ["bottom", true], ["left", true], ["right", true]]) {
    assert.equal(smallestSize(side, main), MIN_SIZE, `${side}, ${main ? "main" : "alt"}: unchanged`);
  }
  for (let size = MAIN_TOP_MIN; size <= MAX_SIZE + 1e-9; size += 0.05) {
    const u = unit("top", W, TILE_H, size, 16 / 9);
    const clear = u.power.x - HALF_BUTTON - (u.sites.x + rowEnd(5));
    assert.ok(clear >= 6, `size ${size.toFixed(2)}: ${clear} px clear`);
  }
  for (const side of ["left", "right", "bottom"]) {
    const u = unit(side, W, TILE_H, MIN_SIZE, 16 / 9);
    assert.ok(u.power.x - HALF_BUTTON - (u.sites.x + rowEnd(5)) >= 6, `docked ${side}`);
  }
  // The overlay applies the floor to the main's preview and the grip stops there.
  assert.match(read("src/overlay.ts"), /Math\.max\(choice\.size, smallestSize\(choice\.side, main\)\)/);
  assert.match(read("src/tile.ts"), /Math\.max\(smallestSize\(this\.side \?\? "top", main\), s\)/);
});
