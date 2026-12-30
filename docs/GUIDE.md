# The setup guide

`web/guide/index.html` is the setup guide on the website (https://vigil-eve.github.io/vigil/guide/).
Its pictures in `web/guide/img/` are Vigil's real windows, filled with invented data and taken by a
script. Nothing here ships in the installer.

Its Download section (no pictures) links straight to the latest installer,
`https://github.com/vigil-eve/vigil/releases/latest/download/Vigil-setup.exe` (every release since
0.1.5 has it), and to `releases/latest` for the notes and the checks, as the home page does
(`docs/WEBSITE.md`).

## Rebuild the pictures (after a UI change)

```
npm run demo:guide
```

Needs Microsoft Edge (already on Windows) and the Rust toolchain. It takes about a minute and prints
each picture's size. `GUIDE_ONLY=main-tile,context-local npm run demo:guide` rebuilds some pictures
only; `GUIDE_QUALITY` sets the WebP quality (default 88).

Then look at every changed picture, and update the guide's text where the window changed: names of
buttons and settings are written exactly as Vigil shows them. If a picture's size changed, update
its `width` and `height` in `web/guide/index.html` (half the file's pixels: pictures are made at 2x
and shown at their natural size). The script also writes `vigil-guide-shots.json` in the system's
temp folder with every picture's size, alt text and every word shown.

## How it works

- `crates/guide-demo` runs an invented d-scan and invented probe results through the real parsers
  and d-scan analysis (`crates/copies`), so the D-SCAN and PROBES tabs show what Vigil really makes
  of them.
- `tools/guide/scenes.mjs` builds each picture's answers: invented characters and pilots, and the
  repo's own data for the rest (SDE map and region layouts, wormhole systems and effects, Rykki's
  Guide and the site guide cards, the voice pack's clips, PRIVACY.md). Routes are worked out over
  the real gate map. The clock is fixed, so every run gives the same pictures.
- `tools/guide_shots.mjs` serves the real pages (`src/*.html`, their TypeScript and CSS) with Vite,
  opens each in headless Edge with a stub in place of Tauri (as `tools/tiles_gif.mjs` does), draws
  the numbered markers on a separate layer over the page, and saves a WebP shot at 2x of the whole
  view or of one element.
- The app's code is not changed for the pictures.

## Rules for the pictures

- **Invented names only** (CLAUDE.md rule 5): the characters are Your main, Your hauler and Your
  scout (as in the tiles GIF); other pilots are "Example Pilot NN" and "Example Scout NN";
  corporations and alliances are "Guide Example …" with made-up tickers; the intel channel is
  "Guide Intel"; paths use the user name "Pilot"; the mapper address is `mapper.example.org`.
  Systems, ship types, sites and NPC corporations come from the game data.
- **No real EVE or Windows screens.** Screens that only the owner can take (Edge and SmartScreen
  warnings, the installer) are the owner's screenshots, with names hidden.
- **Numbered markers**, not words, on pictures that need callouts; the words go in the text under
  the picture.
- The whole guide's pictures stay under about 4 MB (about 1 MB today).

## Pictures

| File | Shows |
|---|---|
| `startup-ready`, `startup-warnings` | the start-up screen, all ✓, and with three warnings |
| `overlay-tiles` | a main and two alts |
| `main-tile` | the main tile at 200% with markers 1-10 (six buttons, power, MAP tab first on the top edge, grip, website tabs after it) |
| `settings-*` | one per Settings section (sign-in, characters, look, voice, intel, d-scan, mapper, websites, fits, files, about) |
| `context-here`, `-dscan`, `-local`, `-probes`, `-intel` | the context window's tabs |
| `share` | the top of the D-SCAN tab after SHARE, markers 1-3 |
| `travel-jspace`, `travel-kspace` | the travel window: a wormhole chain; a region with a route, a camp and a Thera shortcut |
