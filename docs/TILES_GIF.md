# The tiles GIF for the website

`web/assets/vigil-tiles.gif` shows Vigil's real character tiles (one main, two alts) for the home
page's "Your alts, always in sight" section. `web/assets/vigil-tiles.png` is its first frame (all
clear), for visitors who turn motion off and for the user guide.

## Rebuild it (when the tiles change)

```
npm run demo:tiles
```

Needs Microsoft Edge (already on Windows) and gifski, a developer tool that is never part of the
app: `cargo install gifski --locked`. It takes about two minutes and prints the size, the frame
rate, every word shown and any text the tiles cut short.

Options (environment variables): `TILES_FPS` (default 20), `TILES_WIDTH` (display width, default
520; the GIF is made at 2x), `TILES_SCALE` (tile size, default 1.5), `TILES_QUALITY` (gifski, default
90), `TILES_KEEP=1` (keep the frames to look at).

## How it works

- `crates/tiles-demo` feeds invented log lines through the real patterns file and rules engine,
  and an invented kill through the real threat assessment, and writes one tile state per frame.
  The demo clock runs fast while the fight calms down, so the real hold times (red 10 s, lights
  20 s, DANGER 30 min, intel 10 min) fit in the loop; the app's code is not changed for it.
- `tools/tiles_gif.mjs` serves the real overlay page (`src/overlay.html`, its code and CSS) with
  Vite, opens it in headless Edge with a stub in place of Tauri, steps the page clock and the CSS
  pulse frame by frame (every run gives the same frames), and encodes the GIF with gifski.
- Nothing here ships in the installer; `web/` is the website.

## The sequence (14.4 s, nine beats of the main tile's pulse, so the loop joins up)

| Time | What shows |
|---|---|
| 0-2 s | All three tiles green, SYSTEM QUIET, CLEAR |
| 2-3.8 s | Your hauler: INTEL 2J (QUIET gives way to it); then the channel says "clr" and the tag goes |
| 4-9.5 s | Your hauler: red, UNDER FIRE, then SCRAMMED and NEUTED, the scram and neut lights, the shield arc drains to about a third, DANGER |
| 6-9 s | Your scout: CLOAK DROPPED in orange |
| 9.5-12 s | The hauler goes orange (still scrammed), then green and CLEAR; DANGER, then ACTIVE, then QUIET |
| 12-14.4 s | All clear, then the loop |

Only invented names: Your main (Astero), Your hauler (Epithal), Your scout (Heron); the systems are
invented and never shown. While the hauler is red, its status line is cut short as in the app
(owner's choice, 2026-12-17).
