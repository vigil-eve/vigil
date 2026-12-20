// External Mapper window header (docs/design/EXTERNAL_MAPPER.md): Vigil's own page around the
// remote mapper page. Moves by the header and resizes by the frame while unlocked, folds to the
// header on a double click, remembers its place and size, back / reload / close. It never touches
// the mapper page: the Rust side lays it out, hides it while folded and sends it back and reload.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { applyLook, patch } from "./panel";
import type { Settings } from "./types";

type Direction = "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";

let settings: Settings = await invoke<Settings>("load_settings");
const win = getCurrentWindow();
const el = (id: string) => document.getElementById(id)!;

function show(): void {
  document.body.classList.toggle("locked", settings.locked);
  applyLook(settings);
  void invoke<string>("mapper_host").then((h) => (el("host").textContent = h));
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
  await invoke("mapper_fold", { folded: folding });
};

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

el("back").addEventListener("click", () => void invoke("mapper_back"));
el("reload").addEventListener("click", () => void invoke("mapper_reload"));
el("close").addEventListener("click", () => patch({ mapper_open: false }));

// Remember the place and size (physical pixels), a moment after the last move or resize.
let rectTimer: number | undefined;
const saveRect = () => {
  clearTimeout(rectTimer);
  rectTimer = window.setTimeout(async () => {
    if (!(await win.isVisible())) return;
    const at = await win.outerPosition();
    const size = await win.outerSize();
    patch({ mapper_rect: [at.x, at.y, size.width, foldedFrom ?? size.height] });
  }, 400);
};
void win.onMoved(saveRect);
void win.onResized(saveRect);
