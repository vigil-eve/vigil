// Builds the setup guide's pictures (web/guide/img/*.webp) from Vigil's real windows.
//
//     npm run demo:guide            (GUIDE_ONLY=name1,name2 for some pictures only)
//
// 1. crates/guide-demo runs an invented d-scan and invented probe results through the real
//    parsers and d-scan analysis.
// 2. tools/guide/scenes.mjs builds each picture's answers from invented characters and the
//    repo's own data (SDE map, wormhole data, Rykki's Guide, the site guide, the voice pack).
// 3. Vite serves the real pages (src/*.html, their TypeScript and CSS); headless Microsoft Edge
//    opens each with a stub in place of Tauri, draws the numbered markers as a separate layer,
//    and saves a WebP shot at 2x.
//
// Developer tool only (docs/GUIDE.md). Needs Microsoft Edge. Nothing here is part of the app.

import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createServer } from "vite";
import { buildScenes } from "./guide/scenes.mjs";

const ROOT = resolve(import.meta.dirname, "..");
const OUT = join(ROOT, "web", "guide", "img");
const PORT = 1442;
const DEBUG_PORT = 9342;
const QUALITY = Number(process.env.GUIDE_QUALITY ?? 88);
const ONLY = process.env.GUIDE_ONLY ? new Set(process.env.GUIDE_ONLY.split(",")) : null;
const EDGE = [
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
].find((p) => { try { return statSync(p).isFile(); } catch { return false; } });
if (!EDGE) throw new Error("Microsoft Edge not found");

const work = mkdtempSync(join(tmpdir(), "vigil-guide-"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 1. The invented copies, through the real parsers.
const demoPath = join(work, "demo.json");
const run = spawnSync("cargo", ["run", "--quiet", "--locked", "-p", "guide-demo", "--", demoPath], { cwd: ROOT, stdio: "inherit" });
if (run.status !== 0) throw new Error("guide-demo failed");
const { T0, shots, facts } = buildScenes(ROOT, JSON.parse(readFileSync(demoPath, "utf8")));
mkdirSync(OUT, { recursive: true });

// 2. Vite serves the real pages; Edge opens them.
const vite = await createServer({ configFile: join(ROOT, "vite.config.ts"), server: { port: PORT, strictPort: true }, logLevel: "error" });
await vite.listen();
const edge = spawn(EDGE, ["--headless=new", "--disable-gpu", "--disable-extensions", "--no-first-run", "--hide-scrollbars", "--mute-audio",
  `--remote-debugging-port=${DEBUG_PORT}`, `--user-data-dir=${join(work, "edge")}`, "about:blank"], { stdio: "ignore" });

/** Tauri's side for one picture: canned answers, events after load, a fixed clock. */
const stub = (label, answers, size) => `
  (() => {
    const answers = ${JSON.stringify(answers)};
    const handlers = {}, listeners = {};
    let n = 0;
    window.__demoNow = ${T0};
    Date.now = () => window.__demoNow;
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    const win = { "plugin:window|outer_size": { width: ${size[0] * 2}, height: ${size[1] * 2} }, "plugin:window|inner_size": { width: ${size[0] * 2}, height: ${size[1] * 2} },
      "plugin:window|outer_position": { x: 0, y: 0 }, "plugin:window|is_visible": true, "plugin:window|scale_factor": 2 };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "${label}" }, currentWebview: { label: "${label}", windowLabel: "${label}" } },
      transformCallback: (f) => { handlers[++n] = f; return n; },
      invoke: async (cmd, args) => {
        if (cmd === "plugin:event|listen") { (listeners[args.event] ??= []).push(handlers[args.handler]); return n; }
        if (cmd in win) return win[cmd];
        return cmd in answers ? structuredClone(answers[cmd]) : null;
      },
    };
    window.__demoEmit = (event, payload) => (listeners[event] ?? []).forEach((f) => f({ event, id: 0, payload }));
    // The website's page colour behind Vigil's see-through windows.
    document.addEventListener("DOMContentLoaded", () => {
      const s = document.createElement("style");
      s.textContent = "html, body { background: #05080a !important; }" +
        (${JSON.stringify(label)} === "overlay" ? "body { margin: 0; height: 100vh; overflow: hidden; display: flex; align-items: center; justify-content: center; }" : "");
      document.head.append(s);
    });
  })();`;

/** Numbered markers, drawn on their own layer over the page (no words in the picture). */
const markerLayer = (markers, d = 18) => `
  const layer = document.createElement("div");
  layer.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483647";
  const missing = [];
  for (const m of ${JSON.stringify(markers)}) {
    const el = document.querySelector(m.sel);
    if (!el) { missing.push(m.sel); continue; }
    const r = el.getBoundingClientRect();
    const d = ${d}, gap = 3;
    const pos = {
      left: [r.left - d - gap, r.top + r.height / 2 - d / 2],
      right: [r.right + gap, r.top + r.height / 2 - d / 2],
      top: [r.left + r.width / 2 - d / 2, r.top - d - gap],
      bottom: [r.left + r.width / 2 - d / 2, r.bottom + gap],
      corner: [r.left - d / 2 + 1, r.top - d / 2 + 1],
    }[m.at ?? "right"];
    const c = document.createElement("div");
    c.textContent = m.n;
    c.style.cssText = "position:absolute;left:" + pos[0] + "px;top:" + pos[1] + "px;width:" + d + "px;height:" + d + "px;border-radius:50%;" +
      "background:#7fffff;color:#05080a;border:1.5px solid #05080a;box-sizing:border-box;font:700 " + Math.round(d * 0.6) + "px/" + (d - 3) + "px 'Barlow Semi Condensed',system-ui,sans-serif;text-align:center";
    layer.append(c);
  }
  document.body.append(layer);
  return missing;`;

const report = [];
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
  let problems = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) waiting.get(m.id)?.(m.error ? { error: m.error.message } : m.result);
    if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
  };
  const cdp = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const js = async (code) => {
    const r = await cdp("Runtime.evaluate", { expression: `(async () => { ${code} })()`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "page error");
    return r.result?.value;
  };
  await cdp("Runtime.enable");
  await cdp("Page.enable");
  let script = null;

  for (const shot of shots) {
    if (ONLY && !ONLY.has(shot.name)) continue;
    problems = [];
    const [w, h] = shot.size;
    await cdp("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 2, mobile: false });
    if (script) await cdp("Page.removeScriptToEvaluateOnNewDocument", { identifier: script });
    script = (await cdp("Page.addScriptToEvaluateOnNewDocument", { source: stub(shot.page, shot.answers, shot.size) })).identifier;
    await cdp("Page.navigate", { url: `http://localhost:${PORT}/${shot.page}.html` });
    await sleep(1800);
    await js("await document.fonts.ready;");
    for (const [event, payload] of shot.events ?? []) await js(`window.__demoEmit(${JSON.stringify(event)}, ${JSON.stringify(payload)});`);
    await sleep(500);
    if (shot.actions) { await js(shot.actions); await sleep(500); }
    if (shot.freeze) await js("for (const a of document.getAnimations()) { a.pause(); a.currentTime = 0; }");
    const missing = shot.markers ? await js(markerLayer(shot.markers, shot.markerSize)) : [];
    await js("await new Promise(requestAnimationFrame); await new Promise(requestAnimationFrame);");
    if (problems.length) throw new Error(`${shot.name}: ${problems.join("\n")}`);
    if (missing.length) throw new Error(`${shot.name}: markers not found: ${missing.join(", ")}`);

    // The picture: the whole view, or one element (and the markers around it).
    let clip;
    if (shot.clip) {
      const r = await js(`const r = document.querySelector(${JSON.stringify(shot.clip)}).getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height };`);
      const pad = shot.pad ?? 0;
      clip = { x: Math.max(0, r.x - pad), y: Math.max(0, r.y - pad), width: r.width + 2 * pad, height: r.height + 2 * pad, scale: 1 };
      if (shot.crop) clip = { ...clip, y: clip.y + shot.crop.top, height: Math.min(clip.height - shot.crop.top, shot.crop.height) };
    }
    const img = await cdp("Page.captureScreenshot", { format: "webp", quality: QUALITY, ...(clip ? { clip } : {}) });
    if (img.error) throw new Error(`${shot.name}: ${img.error}`);
    const bytes = Buffer.from(img.data, "base64");
    writeFileSync(join(OUT, `${shot.name}.webp`), bytes);
    const size = clip ? [Math.round(clip.width), Math.round(clip.height)] : [w, h];
    // Every word shown, to check that only invented names appear.
    const text = await js(`return document.body.innerText;`);
    report.push({ name: shot.name, width: size[0], height: size[1], bytes: bytes.length, alt: shot.alt, text });
    console.log(`${shot.name}.webp  ${size[0] * 2} x ${size[1] * 2} px (shown ${size[0]} x ${size[1]})  ${(bytes.length / 1024).toFixed(0)} KB`);
  }
  // What the page needs: sizes and alt text (web/guide/index.html uses them).
  writeFileSync(join(work, "..", "vigil-guide-shots.json"), JSON.stringify({ facts, shots: report }, null, 2));
  const total = report.reduce((s, r) => s + r.bytes, 0);
  console.log(`${report.length} pictures, ${(total / 1048576).toFixed(2)} MB; details in ${join(work, "..", "vigil-guide-shots.json")}`);
} finally {
  edge.kill();
  await vite.close();
  await sleep(500);
  rmSync(work, { recursive: true, force: true });
}
