// External Mapper window header (docs/design/EXTERNAL_MAPPER.md): Vigil's own page around the
// remote mapper page. Moves by the header and resizes by the frame while unlocked, remembers its
// place and size, back / reload / close. It never touches the mapper page: the Rust side lays it
// out and sends it back and reload.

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

// Move by the header (not its buttons), while unlocked.
el("head").addEventListener("mousedown", (e) => {
  if (e.button !== 0 || settings.locked || (e.target as Element).closest("button")) return;
  void win.startDragging();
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
    patch({ mapper_rect: [at.x, at.y, size.width, size.height] });
  }, 400);
};
void win.onMoved(saveRect);
void win.onResized(saveRect);
