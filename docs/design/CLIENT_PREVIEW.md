# Vigil — Client previews spec

Owner's request and decisions, 2026-12-30 (from the design canvas "Vigil: client previews",
private). Built 2026-12-30: **what is built is the decision**, and this file follows it.

A live picture of each running EVE client, joined to that character's tile so the two read as one
piece of Vigil: a **unit**. Like EVE-O Preview or EVE-X-Preview, but designed into the tiles.
Settings › 4 · Client Preview (`SETTINGS.md`); off by default.

## The rule (CLAUDE.md rule 4)
The owner changed rule 4 for this feature only (2026-12-30), replacing the decision of 2026-11-29
that tiles show no video, thumbnails or images from any client. CCP FoxFour, on EVE-O Preview:
overlays which contain a full, unchanged EVE client in a view-only mode, however large or small
they are scaled, are fine; showing only part of a client (just its overview or Local) is not.
- **Windows draws the picture** (DWM thumbnails: `DwmRegisterThumbnail`,
  `DwmUpdateThumbnailProperties`, `DwmQueryThumbnailSourceSize`, `DwmUnregisterThumbnail`). The GPU
  composes it; Vigil never touches a pixel: it never reads, stores, logs or sends them.
- **Always the whole client area**, scaled (`fSourceClientAreaOnly`, no Windows frame). There is no
  source rectangle anywhere in the code (`whole_client` in `src-tauri/src/preview.rs`, with a test),
  so the picture can never be cropped or zoomed to a part of the EVE interface. The zoom on hover is
  the whole client too, only bigger.
- **The client's own shape** (`DwmQueryThumbnailSourceSize`; the client area's size before the
  first picture). Never stretched.
- **A click only brings that client to the front** (`clients::bring_to_front`, as a tile click).
  Nothing else is sent to the client.
- **No network**, so no Online features gate. `PRIVACY.md` says so. Nothing from the previews goes
  into Vigil's logs but errors.

## How it is built (Step 0 test, 2026-12-30)
Tested with stand-in windows (never EVE) before building:
- A thumbnail draws into Vigil's see-through overlay window, live, at the right place and scale,
  whether the overlay is click-through at that moment or not. Click-through is unchanged: the
  picture takes no clicks itself; the frame's button under it does.
- **The picture draws over the window's own content**, so no web markup can sit on it. The frame
  is drawn around the picture (inset 3 px: 1 px border and 2 px of frame), with the SWITCH chip and
  the glow outside it.
- It is cut off at the window's edge: the zoom has **its own window** (`preview-zoom`, a Vigil page
  that only draws the frame; no capability beyond Vigil's own windows', never a remote address). It
  is click-through and never takes focus; nothing in the layout moves.
- Windows can only make a thumbnail more transparent, never brighter: the picture rests at 88% and
  hover is full brightness (owner, 2026-12-30, instead of "about 1.18").
- A minimized client: Windows keeps showing its **last frame, frozen**; no special state and no
  setting (owner). A click restores it and switches, as a tile click.
- A closed client, or one logged out to character selection (window title "EVE"): its picture goes;
  the tile follows today's rules.
- Five live previews cost Vigil nothing measurable (CPU 0.2% with 0 or 5); Windows composes them.

**Code:** `src/preview.ts` (the unit's geometry, the zoom's place, the opacity: pure, tested in
`tests/overlay/preview.test.mjs`), `src/tile.ts` (the frame, the arrows and grip, the main tile's
controls on the unit's edges), `src/overlay.ts` (the layout of units, where each picture goes,
hover and zoom), `src-tauri/src/preview.rs` (every DWM call, on one thread; the clients' sizes every
500 ms; the zoom window), `src/zoom.ts` (the zoom window's frame).

## 1. The unit (tile + preview)
- The preview sits **4 px** from the tile, scaled with the tile.
- It **follows the tile's look exactly**, with no preview-only colours or options: border colour
  and glow (green, orange, red); the blinking white outline of the client in front (the same
  animation, started with the tile's); dimming when docked (the frame with the tile, the picture to
  55% too); the No flashing setting.
- Corners: 6 px radius, except corners that face the other piece, squared (2 px). At 100%, top or
  bottom, both pieces' facing corners are squared, so they read as one object; a narrower preview
  leaves the tile's corners round, a wider one its own.
- **No name or label on the picture.** The tile is the caption.

**Sizes** (CSS px at the tile's 100%; everything scales with that tile's own size, 60% to 200%):
- **Top / bottom:** the frame's width = the tile's width × Size (75%, 100%, 125%, 150%; default
  100%): 320 for the main tile, 260 for an alt at 100%. Its height follows the client's shape
  (16:9 on the main tile at 100%: picture 314 × 177, frame 320 × 183). Centred on the tile.
- **Left / right (owner):** as tall as the tile (64 px at 100%: a 16:9 picture 103 × 58, frame
  109 × 64). Tile and preview make one flush strip. The Size setting does not apply.

**Controls stay on the unit's outside edges** (main unit); docking never traps a control between
tile and preview:
- **The tab row** (the MAP tab first, then the website tabs; owner, 2026-12-30): rides the unit's
  top edge, from its left: the preview's top edge when docked on top, from the preview's left
  when docked left, otherwise the tile's top edge. Nothing sits on the unit's right edge any more.
- **Power button** (and its question): on the unit's top-right corner.
- **The main's preview on top is never smaller than 75%** of the tile's width (its corner grip
  stops there; the other sides and the alts keep 50%), so MAP and four website tabs (216 px) clear
  the power button on the preview's corner.

## 2. States
| State | Look |
|---|---|
| Background client | Live picture at 88%, in the tile's border colour |
| Hover | Full brightness, the frame 1.18× brighter, a **SWITCH** chip (small, dark, cyan arrow) just outside the frame's outer edge (above it; below for a preview docked below). Tooltip "Switch to NAME". After 300 ms, the zoom |
| Client in front | No option of its own (owner): the tile's white outline, blinking to the tile colour, runs round tile and preview together. No flashing stops it |
| Tile colour | Border and glow follow the tile |
| Docked (signed in) | Dimmed with the tile |
| Minimized client | Its last frame, frozen (Windows); a click restores and switches |
| Client closed or at character selection | Preview gone |
| Unlocked | Amber `#f5b94e` round arrow buttons (20 px) on the tile's free sides move **this pilot's** preview there. A corner grip at the preview's outer left corner resizes this pilot's preview (top/bottom only; 50% to 200% in steps of 5%, the main's on top from 75%). Remembered per pilot (`preview_pilots`); the same as the settings is no override |
| Overlay steps aside, hidden | The previews go with it ("Hide when EVE is not in front", the show/hide hotkey, every client minimized) |

- **Click** a preview: that client comes to the front. Only the preview's own area is clickable;
  around it stays click-through.
- **Accessibility:** the preview is a real button, aria-label "Switch to NAME", a white focus
  outline; no flashing beyond what the tiles already do.

## 3. Zoom on hover (owner, 2026-12-30)
- After 300 ms on a preview it shows bigger (so passing over does not flicker): Settings › Zoom on
  hover, Off (1×) to 10×, default 3×.
- **Nothing else moves:** it is its own window, over the neighbours; the layout, tiles and other
  previews stay put.
- It grows away from the tile (its edge on the tile's side stays), stays on the screen (shifted in
  at the monitor's edges), and is **never larger than the monitor's work area** (the client's shape
  kept). It shrinks back as soon as the pointer leaves the preview (the cursor thread checks it too,
  in case the page misses the leave).
- Its frame copies the tile's colour and the client-in-front outline. It takes no clicks: a click
  on the preview under it switches.

## 4. Layouts
- Horizontal and vertical space whole **units** (the tile's margins make room for its preview), so
  a preview never covers a neighbour. The gap between units is the gap between tiles.
- **Anywhere:** places units; a new character's unit goes in the first free spot. Saved positions
  stay the tile's own; a unit is kept whole on the screen.
- The overlay window's size and click areas include the previews; the zoom has its own window.
- A pilot's own side or size makes the layout make room.
- **Previews off:** everything is exactly as before.

## 5. Settings
`SETTINGS.md` › 4 · Client Preview: Client previews (off), Dock side (Top), Size (100%), Opacity
(100%), Zoom on hover (3×), Per-pilot changes (RESET) and a half-size live sample (the ALWAYS
box was removed, owner, 2027-01-01).

## What must not change
The previews only add a picture next to each tile. They read the tile's state to copy its look and
feed nothing back: logs, the rules, the combat model, fits, words, intel, Local, D-Scan, the
clipboard, ESI, zKillboard, EVE-Scout, updates, Online features, the tiles' colours, words, status
lines, voice and click-to-switch are unchanged.

## Not in this feature
Hotkeys and cycle groups (a separate future idea), Ctrl+click to minimize, auto-minimizing or moving
EVE's windows, a name overlay, per-character border colours.

## References (read for ideas only; no code copied)
EVE-O Preview (github.com/Proopai/eve-o-preview, MIT, C#) and EVE-X-Preview
(github.com/g0nzo83/EVE-X-Preview, MIT, AutoHotkey) use the same Windows calls. Nothing was adapted
from them, so no notice is needed. deletexiumu/eve-o-preview (Rust, GPL-3.0-or-later) was not used.
