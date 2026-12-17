// Start-up screen: ready check, what's new, donation and Discord boxes, START (or auto-start after 15 s).

import { invoke } from "@tauri-apps/api/core";
import { markSvg } from "./mark";
import type { Ready } from "./types";

const AUTO_START_SECONDS = 15;
const DONATION_CHARACTER = "Flaille";

const $ = (id: string) => document.getElementById(id)!;

$("mark").innerHTML = markSvg(48);

let started = false;
async function start() {
  if (started) return;
  started = true;
  $("countdown").textContent = "starting…";
  try {
    await invoke("start_overlay");
  } catch (e) {
    started = false;
    $("countdown").textContent = `could not start: ${e}`;
  }
}

// Countdown: starts the overlay by itself after 15 seconds.
let left = AUTO_START_SECONDS;
const showLeft = () => ($("countdown").textContent = `starting in ${left} s`);
showLeft();
const timer = setInterval(() => {
  left -= 1;
  if (left <= 0) {
    clearInterval(timer);
    void start();
  } else if (!started) {
    showLeft();
  }
}, 1000);

$("start").addEventListener("click", () => {
  clearInterval(timer);
  void start();
});
$("quit").addEventListener("click", () => void invoke("quit"));

// Copies the donation character's name so it can be pasted in EVE. (When clipboard reading
// arrives, Vigil must ignore this write: CLAUDE.md rule 6.)
$("copy").addEventListener("click", async () => {
  const button = $("copy");
  try {
    await navigator.clipboard.writeText(DONATION_CHARACTER);
    button.textContent = "COPIED: PASTE IT IN EVE";
  } catch {
    button.textContent = `COULD NOT COPY: THE NAME IS ${DONATION_CHARACTER.toUpperCase()}`;
  }
});

// The Discord box shows only with an invite in config/links.json; without one, the support box
// takes the full width. The browser opens it, not Vigil.
void invoke<string | null>("discord_invite").then((url) => {
  $("discord").hidden = !url;
  $("news-discord").hidden = !url;
});
$("join").addEventListener("click", () => void invoke("open_discord"));

// Ready check.
interface Check {
  ok: boolean;
  text: string;
  detail: string;
}

function shortPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > 4 ? "…\\" + parts.slice(-4).join("\\") : path;
}

function renderChecks(checks: Check[]) {
  const list = $("checks");
  list.replaceChildren(
    ...checks.map((c) => {
      const li = document.createElement("li");
      li.className = `check ${c.ok ? "ok" : "warn"}`;
      const sign = document.createElement("span");
      sign.className = "sign";
      sign.textContent = c.ok ? "✓" : "!";
      const text = document.createElement("span");
      text.textContent = c.text;
      const detail = document.createElement("span");
      detail.className = "detail";
      detail.textContent = c.detail;
      li.append(sign, text, detail);
      return li;
    }),
  );
}

/** Running EVE clients and whether the overlay can show on top of them. */
function clientsCheck(r: Ready): Check {
  const n = r.clients;
  if (n === 0) {
    return r.at_selection > 0
      ? { ok: true, text: "EVE running at character selection", detail: "a tile appears when a character logs in" }
      : { ok: false, text: "No EVE client running", detail: "tiles appear as characters log in" };
  }
  const running = `${n} EVE client${n === 1 ? "" : "s"} running`;
  if (r.fill_screen > 0) {
    const which = r.fill_screen === n ? (n === 1 ? "it fills" : "they fill") : `${r.fill_screen} fill`;
    return { ok: false, text: running, detail: `${which} the screen: fine in Fixed Window mode, but Fullscreen hides the overlay` };
  }
  return { ok: true, text: running, detail: "windowed: the overlay can show on top" };
}

async function readyCheck() {
  try {
    const r = await invoke<Ready>("ready_check");
    $("version").textContent = `for EVE Online · version ${r.version}`;
    $("updated").hidden = !r.updated;
    $("updated").textContent = `Updated to ${r.updated}`;
    const n = r.characters.length;
    const checks: Check[] = [
      r.logs_found
        ? { ok: true, text: "EVE log folder found", detail: shortPath(r.logs_dir) }
        : { ok: false, text: "EVE log folder not found", detail: `looked in ${shortPath(r.logs_dir)}` },
      n > 0
        ? { ok: true, text: `${n} character${n === 1 ? "" : "s"} found`, detail: r.characters.join(" · ") }
        : { ok: false, text: "No characters in the last 26 hours", detail: "tiles appear as characters log in" },
    ];
    if (r.tracking) checks.push(clientsCheck(r));
    if (r.wh_groups_problem) checks.push({ ok: false, text: "Wormhole group list missing", detail: "no WH marks in Local; everything else works" });
    if (r.site_guide_problem) checks.push({ ok: false, text: "Site guide missing", detail: "no site details in known space; everything else works" });
    if (r.rykki_problem) checks.push({ ok: false, text: "Rykki's Guide data missing", detail: "wormhole site cards fall back to the site guide" });
    checks.push(
      r.voice_missing.length
        ? { ok: false, text: "Voice pack missing", detail: `${r.voice_missing.join("; ")}: nothing is spoken; every visual cue still works` }
        : { ok: true, text: "Voice pack found", detail: "Artaius and Odette" },
    );
    if (!r.online) checks.push({ ok: true, text: "Online features off (Settings › About)", detail: "Vigil works from your logs and copies only" });
    renderChecks(checks);
  } catch (e) {
    renderChecks([{ ok: false, text: "Could not read the logs", detail: String(e) }]);
  }
}

void readyCheck();
