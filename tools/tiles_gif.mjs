// Builds web/assets/vigil-tiles.gif (and the still vigil-tiles.png) from Vigil's real tiles.
//
//     npm run demo:tiles
//
// 1. crates/tiles-demo runs invented log lines through the real rules and threat code and writes
//    one tile state per frame (a timeline).
// 2. The real overlay page (src/overlay.html, its TypeScript and CSS) is served by Vite and opened
//    in headless Microsoft Edge. Tauri is replaced by a stub that answers with the timeline; the
//    page's clock (Date.now and the CSS animations) is stepped frame by frame, so every run gives
//    the same frames.
// 3. gifski encodes the frames.
//
// Developer tool only (docs/TILES_GIF.md). Needs Microsoft Edge and gifski
// (cargo install gifski --locked). Nothing here is part of the app.

import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dirname, "..");
const FPS = Number(process.env.TILES_FPS ?? 20);
/** Display size on the website; frames are made at 2x. */
const WIDTH = Number(process.env.TILES_WIDTH ?? 520);
const HEIGHT = Math.round((WIDTH * 340) / 520);
/** Tile size (Settings: the resize grip), so the stack fills the width. */
const SCALE = Number(process.env.TILES_SCALE ?? 1.5);
const PORT = 1441;
const DEBUG_PORT = 9341;
const EDGE = [
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
].find((p) => { try { return statSync(p).isFile(); } catch { return false; } });
if (!EDGE) throw new Error("Microsoft Edge not found");

const work = mkdtempSync(join(tmpdir(), "vigil-tiles-"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 1. The timeline, from the real rules engine.
// (TILES_TIMELINE: use a timeline file instead, for checking a single state by hand.)
const timelinePath = process.env.TILES_TIMELINE ?? join(work, "timeline.json");
if (!process.env.TILES_TIMELINE) {
  const run = spawnSync("cargo", ["run", "--quiet", "--locked", "-p", "tiles-demo", "--", timelinePath, String(FPS)], { cwd: ROOT, stdio: "inherit" });
  if (run.status !== 0) throw new Error("tiles-demo failed");
}
const timeline = JSON.parse(readFileSync(timelinePath, "utf8"));

// The settings the overlay reads: the main on top with its buttons, tiles stacked, locked,
// voice on, Online features on (threat shown), no Mapper URL (no edge tab).
const settings = {
  layout: "column", locked: true, voice: true, main: timeline.front, position: null, free_positions: {},
  // The tiles' own size setting (the resize grip), so the stack fills the website's column.
  tile_scale: Object.fromEntries(Object.keys(timeline.fits).map((name) => [name, SCALE])),
  travel_open: false, trips_open: false, trips_rect: null, settings_open: false, settings_rect: null,
  logs_dir: null, trips_dir: null, exports_dir: null, tiles_opacity: 1, travel_opacity: 1, context_opacity: 1,
  no_flashing: false, placing: false, hotkey: "", hide_unless_front: false, hidden_tiles: [],
  voice_mode: "tactical", voice_name: "artaius", voice_main: {}, voice_alts: {}, audio_device: null, volume: 1, ear: "both",
  intel_channels: [], danger_zone: 3, clear_words: [], ignore_words: [], silenced_systems: [], friendly_tags: [],
  mapper_url: "", mapper_open: false, mapper_rect: null, online_features: true, travel_rect: null, travel_mini: null,
  travel_stat: "npc", context_open: false, signed_in: {},
};

// 2. Vite serves the real page; Edge opens it.
const vite = await createServer({ configFile: join(ROOT, "vite.config.ts"), server: { port: PORT, strictPort: true }, logLevel: "error" });
await vite.listen();
const edge = spawn(EDGE, ["--headless=new", "--disable-gpu", "--disable-extensions", "--no-first-run", "--hide-scrollbars", "--mute-audio",
  `--remote-debugging-port=${DEBUG_PORT}`, `--user-data-dir=${join(work, "edge")}`, "about:blank"], { stdio: "ignore" });

try {
  let target;
  for (let i = 0; i < 60 && !target; i++) {
    await sleep(250);
    target = await fetch(`http://127.0.0.1:${DEBUG_PORT}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === "page")).catch(() => null);
  }
  if (!target) throw new Error("Edge did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const waiting = new Map();
  const problems = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) waiting.get(m.id)?.(m.error ? Promise.reject(new Error(m.error.message)) : m.result);
    if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? "error");
  };
  const cdp = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const js = async (code) => {
    const r = await cdp("Runtime.evaluate", { expression: `(async () => { ${code} })()`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "page error");
    return r.result?.value;
  };
  await cdp("Runtime.enable");
  await cdp("Page.enable");
  await cdp("Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: 2, mobile: false });
  const first = timeline.frames[0];
  // Tauri's side, answered from the timeline; the page clock is set per frame.
  await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `
    (() => {
      const answers = ${JSON.stringify({ load_settings: settings, fits_now: timeline.fits, presence_now: {}, threat_now: first.threat, intel_now: first.intel })};
      const handlers = {}, listeners = {};
      let n = 0;
      window.__demoNow = ${first.now};
      Date.now = () => window.__demoNow;
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "overlay" }, currentWebview: { label: "overlay", windowLabel: "overlay" } },
        transformCallback: (f) => { handlers[++n] = f; return n; },
        invoke: async (cmd, args) => {
          if (cmd === "plugin:event|listen") { listeners[args.event] = handlers[args.handler]; return n; }
          return cmd in answers ? answers[cmd] : null;
        },
      };
      window.__demoEmit = (event, payload) => listeners[event]?.({ event, id: 0, payload });
      // The website's page colour behind the tiles, and the stack centred.
      document.addEventListener("DOMContentLoaded", () => {
        const s = document.createElement("style");
        s.textContent = "html, body { background: #05080a !important; margin: 0; height: 100%; overflow: hidden; }" +
          "body { display: flex; align-items: center; justify-content: center; }";
        document.head.append(s);
      });
    })();` });
  await cdp("Page.navigate", { url: `http://localhost:${PORT}/overlay.html` });
  await sleep(2500);
  await js("await document.fonts.ready;");
  if (problems.length) throw new Error(problems.join("\n"));

  const frames = join(work, "frames");
  mkdirSync(frames);
  const pad = (i) => String(i).padStart(4, "0");
  const words = new Set();
  const cutFrames = [];
  for (const [i, f] of timeline.frames.entries()) {
    const update = { tiles: f.tiles, outputs: [], front: timeline.front, step_aside: false, paths: {}, systems: {} };
    await js(`
      window.__demoNow = ${f.now};
      window.__demoEmit("vigil-threat", ${JSON.stringify(f.threat)});
      window.__demoEmit("vigil-intel", ${JSON.stringify(f.intel)});
      window.__demoEmit("vigil-update", ${JSON.stringify(update)});
      await new Promise(requestAnimationFrame);
      // The CSS pulse follows the GIF's clock, so the loop joins up.
      for (const a of document.getAnimations()) { a.pause(); a.currentTime = ${Math.round(f.g * 1000)}; }
      await new Promise(requestAnimationFrame);
      await new Promise(requestAnimationFrame);`);
    // Checks: every word shown (only invented names may appear), and any text cut short.
    const seen = await js(`
      const box = document.getElementById("tiles");
      const cut = [...box.querySelectorAll(".name, .line2, .status, .move-word, .move-sub, .intel-tag, .threat")]
        .filter((e) => e.offsetParent && e.scrollWidth > e.clientWidth + 1).map((e) => e.className + ": " + e.textContent);
      return { text: box.innerText, cut };`);
    for (const w of seen.text.split(/\s+/)) if (w) words.add(w);
    if (seen.cut.length) cutFrames.push(`frame ${i} (${f.g.toFixed(2)} s): ${seen.cut.join(" | ")}`);
    const shot = await cdp("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(frames, `f${pad(i)}.png`), Buffer.from(shot.data, "base64"));
  }
  if (problems.length) throw new Error(problems.join("\n"));
  console.log(`Words shown: ${[...words].sort().join(" ")}`);
  console.log(cutFrames.length ? `Text cut short in ${cutFrames.length} frames:\n  ${cutFrames.join("\n  ")}` : "No text cut short.");

  // 3. Encode.
  const assets = join(ROOT, "web", "assets");
  mkdirSync(assets, { recursive: true });
  const gif = join(assets, "vigil-tiles.gif");
  const files = readdirSync(frames).sort().map((f) => join(frames, f));
  const enc = spawnSync("gifski", ["--fps", String(FPS), "--quality", process.env.TILES_QUALITY ?? "90", "--repeat", "0", "-o", gif, ...files], { stdio: "inherit" });
  if (enc.status !== 0) throw new Error("gifski failed");
  copyFileSync(files[0], join(assets, "vigil-tiles.png"));
  const mb = (statSync(gif).size / 1048576).toFixed(2);
  console.log(`vigil-tiles.gif: ${WIDTH * 2} x ${HEIGHT * 2} px, ${files.length} frames at ${FPS} fps (${timeline.length_ms / 1000} s), ${mb} MB`);
  if (process.env.TILES_KEEP) console.log(`frames kept in ${frames}`);
} finally {
  edge.kill();
  await vite.close();
  await sleep(500);
  if (!process.env.TILES_KEEP) rmSync(work, { recursive: true, force: true });
}
