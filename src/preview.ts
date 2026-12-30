// Client previews (docs/design/CLIENT_PREVIEW.md): the geometry of a "unit" (a tile and the live
// picture of its EVE client docked to it), the zoom on hover, and the picture's opacity. Pure
// functions, so the overlay, the settings sample and the tests share them.
//
// Windows draws the picture itself (a DWM thumbnail, src-tauri/src/preview.rs): always the whole
// client, scaled. Nothing here ever picks a part of it.

export type Side = "top" | "bottom" | "left" | "right";
export const SIDES: readonly Side[] = ["top", "bottom", "left", "right"];

/** Between the tile and its preview (CSS px, scaled with the tile). */
export const GAP = 4;
/** The frame around the picture: 1 px border and 2 px of frame (the picture is inset by this). */
export const INSET = 3;
/** The Size setting's steps (top and bottom docking). */
export const SIZES: readonly number[] = [0.75, 1, 1.25, 1.5];
/** A pilot's own size, set with the corner grip while unlocked. */
export const MIN_SIZE = 0.5;
export const MAX_SIZE = 2;
/** The main tile's preview docked on top carries the tab row (MAP and up to four websites) and
 *  the power button on its top edge: from 75% of the tile's width the full row clears the button
 *  (owner, 2026-12-30). */
export const MAIN_TOP_MIN = 0.75;
/** The tile's height (CSS px at 100%) and widths: the main tile is wider. */
export const TILE_H = 64;
export const tileWidth = (main: boolean) => (main ? 320 : 260);
/** Hover waits this long before zooming, so passing over does not flicker. */
export const ZOOM_DELAY_MS = 300;
/** The picture at rest, before the pointer is on it (Windows can only dim a thumbnail, never
 *  brighten it: hover is full brightness). */
export const REST = 0.88;
/** A docked tile is dimmed to this (overlay.css .tile.docked), and its preview with it. */
export const DOCKED = 0.55;
/** A client's shape when it is not known yet. */
export const DEFAULT_ASPECT = 16 / 9;

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}
export type Corner = "tl" | "tr" | "bl" | "br";

/** One pilot's own preview, set on its tile while unlocked (missing: the settings). */
export interface PilotPreview {
  side?: Side;
  size?: number;
}

/** The settings that place previews (Settings › 4 · Client Preview). */
export interface PreviewSettings {
  preview_on?: boolean;
  preview_side?: string;
  preview_size?: number;
  preview_opacity?: number;
  preview_zoom?: number;
  preview_pilots?: Record<string, PilotPreview>;
}

export const isSide = (v: unknown): v is Side => SIDES.includes(v as Side);
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Where and how big one pilot's preview is: the pilot's own choice, else the settings. */
export function pilotChoice(s: PreviewSettings, name: string): { side: Side; size: number } {
  const own = s.preview_pilots?.[name];
  const side = isSide(own?.side) ? own.side : isSide(s.preview_side) ? s.preview_side : "top";
  const size = Number.isFinite(own?.size) ? clamp(own!.size!, MIN_SIZE, MAX_SIZE) : Number.isFinite(s.preview_size) ? clamp(s.preview_size!, MIN_SIZE, MAX_SIZE) : 1;
  return { side, size };
}

/** How many pilots have their own side or size (Settings: Per-pilot changes). */
/** The smallest size a preview is drawn at: 75% for the main's on top, else MIN_SIZE. */
export const smallestSize = (side: Side, main: boolean): number => (main && side === "top" ? MAIN_TOP_MIN : MIN_SIZE);

export const pilotsChanged = (s: PreviewSettings) =>
  Object.values(s.preview_pilots ?? {}).filter((p) => isSide(p?.side) || Number.isFinite(p?.size)).length;

/** A client's width / height, or the default while it is not known or makes no sense. */
export function aspectOf(size: readonly [number, number] | undefined | null): number {
  if (!size) return DEFAULT_ASPECT;
  const a = size[0] / size[1];
  return Number.isFinite(a) && a > 0.2 && a < 10 ? a : DEFAULT_ASPECT;
}

/** A tile and its preview. Every number is in CSS px at the tile's 100%, from the tile's
 *  top-left outer corner; the tile's own size (its zoom) scales all of it. */
export interface Unit {
  side: Side;
  /** The preview's frame, and the picture inside it (the whole client, its own shape). */
  frame: Rect;
  picture: Rect;
  /** How far the unit reaches past the tile on each side (the layout's room for it). */
  room: { top: number; right: number; bottom: number; left: number };
  /** Corners squared (2 px) because they face the other piece. */
  square: { tile: Corner[]; preview: Corner[] };
  /** The tab row (the MAP tab first, then the website tabs): it starts at the unit's top edge,
   *  from its left. */
  sites: { x: number; y: number };
  /** The power button: centred on the unit's top-right corner. */
  power: { x: number; y: number };
  /** The tile's sides with no preview: the unlocked arrows that move the preview there. */
  free: Side[];
}

const EPS = 0.5;

/** The unit for a preview docked on `side` of a tile `tileW` × `tileH`, `size` the share of the
 *  tile's width (top and bottom only), `aspect` the client's width / height. */
export function unit(side: Side, tileW: number, tileH: number, size: number, aspect: number): Unit {
  const a = aspectOf([aspect, 1]);
  let frame: Rect;
  if (side === "top" || side === "bottom") {
    const w = tileW * clamp(size, MIN_SIZE, MAX_SIZE);
    const h = (w - 2 * INSET) / a + 2 * INSET;
    frame = { x: (tileW - w) / 2, y: side === "top" ? -GAP - h : tileH + GAP, w, h };
  } else {
    // Left and right (owner): as tall as the tile, so the two make one flush strip.
    const h = tileH;
    const w = (h - 2 * INSET) * a + 2 * INSET;
    frame = { x: side === "left" ? -GAP - w : tileW + GAP, y: 0, w, h };
  }
  const picture = { x: frame.x + INSET, y: frame.y + INSET, w: frame.w - 2 * INSET, h: frame.h - 2 * INSET };
  const room = {
    top: Math.max(0, -frame.y),
    right: Math.max(0, frame.x + frame.w - tileW),
    bottom: Math.max(0, frame.y + frame.h - tileH),
    left: Math.max(0, -frame.x),
  };
  const covers = frame.w >= tileW - EPS; // the preview spans the tile's whole edge
  const within = frame.w <= tileW + EPS; // the preview's whole edge faces the tile
  const square: Unit["square"] =
    side === "top"
      ? { tile: covers ? ["tl", "tr"] : [], preview: within ? ["bl", "br"] : [] }
      : side === "bottom"
        ? { tile: covers ? ["bl", "br"] : [], preview: within ? ["tl", "tr"] : [] }
        : side === "left"
          ? { tile: ["tl", "bl"], preview: ["tr", "br"] }
          : { tile: ["tr", "br"], preview: ["tl", "bl"] };
  const sites = side === "top" ? { x: frame.x, y: frame.y } : side === "left" ? { x: frame.x, y: 0 } : { x: 0, y: 0 };
  const power = side === "top" ? { x: frame.x + frame.w, y: frame.y } : side === "right" ? { x: frame.x + frame.w, y: 0 } : { x: tileW, y: 0 };
  return { side, frame, picture, room, square, sites, power, free: SIDES.filter((s) => s !== side) };
}

/** A CSS border-radius with the given corners squared (6 px round, 2 px square). */
export function radius(square: readonly Corner[]): string {
  return (["tl", "tr", "br", "bl"] as Corner[]).map((c) => (square.includes(c) ? "2px" : "6px")).join(" ");
}

/** The picture's opacity: the Opacity setting (40-100%), dimmed at rest, and with a docked tile. */
export function pictureOpacity(setting: number | undefined, hover: boolean, dimmed: boolean): number {
  const base = clamp(Number.isFinite(setting) ? setting! : 1, 0.4, 1);
  return base * (hover ? 1 : REST) * (dimmed ? DOCKED : 1);
}

/** The zoomed preview's window: the picture `factor` times bigger, grown away from the tile from
 *  the docking edge, kept on the monitor's work area and never larger than it (the client's
 *  shape kept). `picture` and `work` in screen pixels, `inset` the frame around the picture.
 *  Null when zoom is off (1×). Only the zoom window moves: nothing in the layout does. */
export function zoomRect(picture: Rect, side: Side, factor: number, work: Rect, inset: number): Rect | null {
  if (!(factor > 1)) return null;
  let w = picture.w * factor;
  let h = picture.h * factor;
  const k = Math.min(1, (work.w - 2 * inset) / w, (work.h - 2 * inset) / h);
  w = w * k + 2 * inset;
  h = h * k + 2 * inset;
  const cx = picture.x + picture.w / 2;
  const cy = picture.y + picture.h / 2;
  let x: number;
  let y: number;
  if (side === "top") [x, y] = [cx - w / 2, picture.y + picture.h + inset - h];
  else if (side === "bottom") [x, y] = [cx - w / 2, picture.y - inset];
  else if (side === "left") [x, y] = [picture.x + picture.w + inset - w, cy - h / 2];
  else [x, y] = [picture.x - inset, cy - h / 2];
  x = clamp(x, work.x, work.x + work.w - w);
  y = clamp(y, work.y, work.y + work.h - h);
  return { x: Math.round(x), y: Math.round(y), w: Math.round(w), h: Math.round(h) };
}

// ---- the "anywhere" layout: units, not tiles, keep apart ----------------------------------------

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Two boxes closer than `gap`. */
export const overlaps = (a: Box, b: Box, gap: number) =>
  a.x < b.x + b.w + gap && b.x < a.x + a.w + gap && a.y < b.y + b.h + gap && b.y < a.y + a.h + gap;

/** The first free spot for a new box `w` × `h` along the top, then row by row (`width`: the
 *  screen's, when known), `gap` apart from the boxes already placed. */
export function freeSpot(placed: readonly Box[], w: number, h: number, start: { x: number; y: number }, gap: number, width: number | null): Box {
  const spot: Box = { x: start.x, y: start.y, w, h };
  for (let guard = 0; guard < 50; guard++) {
    const hit = placed.find((p) => overlaps(spot, p, gap));
    if (!hit) break;
    spot.x = hit.x + hit.w + gap;
    if (width !== null && spot.x + spot.w > width) {
      spot.x = start.x;
      spot.y += spot.h + gap;
    }
  }
  return spot;
}
