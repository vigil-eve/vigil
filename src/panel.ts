// What the travel, context and trip windows share: move by the header, resize by the corner grip,
// close, remember place and size, and step aside while every EVE client is minimized.

import { invoke } from "@tauri-apps/api/core";
import { LogicalSize, PhysicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import type { Settings } from "./types";

/** The settings window's overlay look, in any Vigil window: background opacity (the window's
 *  own slider, if it has one), no flashing, and placement mode's bright frames. */
export function applyLook(s: Settings, alpha?: "tiles_opacity" | "travel_opacity" | "context_opacity"): void {
  const b = document.body;
  if (alpha) b.style.setProperty("--bg-alpha", String(s[alpha] ?? 0.18));
  b.classList.toggle("no-flash", !!s.no_flashing);
  b.classList.toggle("placing", !!s.placing);
}

/** Sends only the settings fields given (the Rust side keeps the one copy). */
export function patch(fields: Partial<Settings>): void {
  void invoke("update_settings", { patch: fields });
}

export interface PanelOptions {
  /** The setting that keeps this window open, and the one that keeps its place and size. */
  openKey: "travel_open" | "context_open" | "trips_open" | "settings_open";
  rectKey: "travel_rect" | "context_rect" | "trips_rect" | "settings_rect";
  /** The tile lock also locks this window's place and size. */
  locked: () => boolean;
  /** After the window was resized. */
  resized?: () => void;
  /** The window's smallest size (logical px), as in tauri.conf.json; folded, it is lifted. */
  minSize: [number, number];
}

export interface Panel {
  /** Every EVE client minimized: show nothing and let clicks through. */
  stepAside(on: boolean): void;
}

export function panel(o: PanelOptions): Panel {
  const win = getCurrentWindow();
  const el = (id: string) => document.getElementById(id)!;

  /** Folded to its header (a double click on the header): the full height to come back to.
   *  For this run only; the saved size stays the full one. */
  let foldedFrom: number | null = null;

  let rectTimer: number | undefined;
  const saveRect = () => {
    clearTimeout(rectTimer);
    rectTimer = window.setTimeout(async () => {
      if (!(await win.isVisible())) return;
      const at = await win.outerPosition();
      const size = await win.outerSize();
      patch({ [o.rectKey]: [at.x, at.y, size.width, foldedFrom ?? size.height] });
    }, 400);
  };

  const fold = async () => {
    const size = await win.outerSize();
    if (foldedFrom === null) {
      foldedFrom = size.height;
      document.body.classList.add("folded");
      const bottom = el("head").getBoundingClientRect().bottom + 2; // the panel's border
      await win.setMinSize(new LogicalSize(o.minSize[0], 1));
      await win.setSize(new PhysicalSize(size.width, Math.ceil(bottom * window.devicePixelRatio)));
    } else {
      const height = foldedFrom;
      foldedFrom = null;
      document.body.classList.remove("folded");
      await win.setSize(new PhysicalSize(size.width, height));
      await win.setMinSize(new LogicalSize(o.minSize[0], o.minSize[1]));
    }
  };

  // A double click on the header folds the window to it, or unfolds it. Detected by hand: a
  // press that starts a window drag never gives the page a dblclick.
  let lastPress = { t: 0, x: 0, y: 0 };
  el("head").addEventListener("mousedown", (e) => {
    if (e.button !== 0 || (e.target as Element).closest("button")) return;
    const double = e.timeStamp - lastPress.t < 400 && Math.hypot(e.screenX - lastPress.x, e.screenY - lastPress.y) < 6;
    lastPress = double ? { t: 0, x: 0, y: 0 } : { t: e.timeStamp, x: e.screenX, y: e.screenY };
    if (double) {
      void fold();
      return;
    }
    if (!o.locked()) void win.startDragging();
  });
  el("grip").addEventListener("mousedown", (e) => {
    if (e.button !== 0 || o.locked()) return;
    e.preventDefault();
    void win.startResizeDragging("SouthEast");
  });
  el("close").addEventListener("click", () => patch({ [o.openKey]: false }));
  void win.onMoved(saveRect);
  void win.onResized(() => {
    saveRect();
    o.resized?.();
  });

  let aside = false;
  return {
    stepAside(on) {
      if (on === aside) return;
      aside = on;
      document.body.classList.toggle("aside", on);
      void win.setIgnoreCursorEvents(on);
    },
  };
}
