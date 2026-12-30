// The zoomed client preview's frame (docs/design/CLIENT_PREVIEW.md). Windows draws the picture
// inside it (src-tauri/src/preview.rs); this page only follows the tile's look: its colour, the
// client in front, and No flashing. The window takes no clicks.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { applyLook } from "./panel";
import type { Settings } from "./types";

interface Look {
  colour?: "green" | "orange" | "red";
  front?: boolean;
}

const frame = document.getElementById("frame")!;

void invoke<Settings>("load_settings").then((s) => applyLook(s));
void listen<Settings>("vigil-settings", ({ payload }) => applyLook(payload));
void listen<Look>("vigil-zoom", ({ payload }) => {
  frame.classList.toggle("orange", payload.colour === "orange");
  frame.classList.toggle("red", payload.colour === "red");
  frame.classList.toggle("front", !!payload.front);
});
