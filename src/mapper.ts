// The site windows' header (site.rs): the External Mapper (mapper.html,
// docs/design/EXTERNAL_MAPPER.md), the zKillboard window (zkill.html,
// docs/design/ZKILL_WINDOW.md) and the External Websites windows (website.html,
// docs/design/EXTERNAL_WEBSITES.md: the tab's letters in its colour), Vigil's own page around the
// remote page. Moves by the header and
// resizes by the frame while unlocked, folds to the header on a double click, remembers its place
// and size, back / reload / close (and, for zKillboard, open in the browser). It never touches the
// remote page: the Rust side lays it out, hides it while folded and sends it back and reload. The
// Rust commands know which window from this page's web view label.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { applyLook, patch } from "./panel";
import type { Settings } from "./types";

type Direction = "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";

let settings: Settings = await invoke<Settings>("load_settings");
const win = getCurrentWindow();
const el = (id: string) => document.getElementById(id)!;
const zkill = document.body.dataset.site === "zkill";
const website = document.body.dataset.site === "website";

function show(): void {
  document.body.classList.toggle("locked", settings.locked);
  applyLook(settings);
  if (website) {
    void invoke<{ letters: string; host: string; border: string }>("website_header").then((h) => {
      el("chip").textContent = h.letters;
      el("host").textContent = h.host;
      document.body.style.setProperty("--tab", h.border);
    });
  } else void invoke<string>("site_host").then((h) => (el("host").textContent = h));
}
show();
void listen<Settings>("vigil-settings", ({ payload }) => {
  settings = payload;
  show();
});

/** Folded to its header: the full height (physical px) to come back to, and the one saved.
 *  For this window only; it opens unfolded. */
let foldedFrom: number | null = null;

const fold = async () => {
  const size = await win.outerSize();
  const folding = foldedFrom === null;
  foldedFrom = folding ? size.height : null;
  document.body.classList.toggle("folded", folding);
  await invoke("site_fold", { folded: folding });
};
// A click on a zKillboard link unfolds the window (zkill.rs).
void listen("vigil-site-unfolded", () => {
  foldedFrom = null;
  document.body.classList.remove("folded");
});

// A double click on the header (not its buttons) folds the window to it, or unfolds it, locked or
// not, as in the other windows (panel.ts). Detected by hand: a press that starts a window drag
// never gives the page a dblclick. A single press moves the window, while unlocked.
let lastPress = { t: 0, x: 0, y: 0 };
el("head").addEventListener("mousedown", (e) => {
  if (e.button !== 0 || (e.target as Element).closest("button")) return;
  const double = e.timeStamp - lastPress.t < 400 && Math.hypot(e.screenX - lastPress.x, e.screenY - lastPress.y) < 6;
  lastPress = double ? { t: 0, x: 0, y: 0 } : { t: e.timeStamp, x: e.screenX, y: e.screenY };
  if (double) {
    void fold();
    return;
  }
  if (!settings.locked) void win.startDragging();
});
// Resize by the frame's edges and corners, while unlocked.
for (const edge of document.querySelectorAll<HTMLElement>(".edge")) {
  edge.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || settings.locked) return;
    e.preventDefault();
    void win.startResizeDragging(edge.dataset.dir as Direction);
  });
}

el("back").addEventListener("click", () => void invoke("site_back"));
el("reload").addEventListener("click", () => void invoke("site_reload"));
el("close").addEventListener("click", () =>
  website ? void invoke("website_window", { patch: { open: false } }) : zkill ? void invoke("zkill_close") : patch({ mapper_open: false }),
);
document.getElementById("browser")?.addEventListener("click", () => void invoke("zkill_in_browser"));

// Remember the place and size (physical pixels), a moment after the last move or resize.
let rectTimer: number | undefined;
const saveRect = () => {
  clearTimeout(rectTimer);
  rectTimer = window.setTimeout(async () => {
    if (!(await win.isVisible())) return;
    const at = await win.outerPosition();
    const size = await win.outerSize();
    const rect: [number, number, number, number] = [at.x, at.y, size.width, foldedFrom ?? size.height];
    if (website) void invoke("website_window", { patch: { rect } });
    else patch(zkill ? { zkill_rect: rect } : { mapper_rect: rect });
  }, 400);
};
void win.onMoved(saveRect);
void win.onResized(saveRect);
