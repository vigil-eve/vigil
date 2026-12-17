// Vigil's share viewer (docs/design/SHARE.md): everything it shows is in the address, after "#".
// Nothing is stored. The only place it asks is ESI: names a link leaves out, and the names of a
// pasted Local (make.js).

import { decode, LinkError } from "./decode.js";
import { wireMaker } from "./make.js";
import { fillNames } from "./names.js";
import { dscan, h, local, summary, when } from "./view.js";

const el = (id) => document.getElementById(id);
const MESSAGES = {
  empty: ["Nothing to show yet", "Open a share link to see a D-scan or Local analysis, or paste your own below."],
  broken: ["This link is incomplete or damaged", "Ask for it again: the whole address is needed, to its last character."],
  newer: ["This link was made with a newer Vigil", "Reload this page to get its latest version, then open the link again."],
  old: ["This browser is too old for this page", "Open the link in an up-to-date browser."],
};

const data = async (file) => {
  const r = await fetch(file);
  return r.ok ? r.json() : {};
};

function message(why) {
  const [title, text] = MESSAGES[why] ?? MESSAGES.broken;
  el("kind").textContent = "SHARE";
  el("where").textContent = "";
  el("when").textContent = "";
  el("bar").hidden = true;
  el("make").open = why === "empty";
  el("body").replaceChildren(h("div.message", h("b", title), h("p", text)));
}

/** Puts a link made here in the address bar and shows it. */
function open(link) {
  history.replaceState(null, "", link.slice(link.indexOf("#")));
  void show();
}
const maker = wireMaker(open);

/** The summary line of what is on the page. */
let line = "";
let cueTimer;
async function copy(text, done) {
  let word = done;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    word = "NOT COPIED";
  }
  el("cue").textContent = word;
  clearTimeout(cueTimer);
  cueTimer = setTimeout(() => (el("cue").textContent = ""), 4000);
}
el("share").addEventListener("click", () => void copy(location.href, "✓ LINK COPIED"));
el("summary").addEventListener("click", () => void copy(line, "✓ SUMMARY COPIED"));

let shown = 0;
let clock;

async function show() {
  const mine = ++shown;
  clearInterval(clock);
  if (typeof DecompressionStream === "undefined") return message("old");
  let a;
  try {
    a = await decode(location.hash);
  } catch (e) {
    if (mine === shown) message(e instanceof LinkError ? e.why : "broken");
    return;
  }
  const [ships, systems] = await Promise.all([
    a.kind === "dscan" ? data("ships.json").catch(() => ({})) : {},
    a.system !== null ? data("systems.json").catch(() => ({})) : {},
  ]);
  if (mine !== shown) return;

  el("kind").textContent = a.kind === "dscan" ? "D-SCAN" : "LOCAL";
  el("where").textContent = a.system === null ? "" : `· ${(systems[a.system] ?? `System ${a.system}`).toUpperCase()}`;
  const tick = () => (el("when").textContent = when(a.at, Date.now()));
  tick();
  clock = setInterval(tick, 20_000);

  // Wormhole systems have their own range of IDs.
  const jspace = a.system >= 31_000_000 && a.system < 32_000_000;
  const draw = () => el("body").replaceChildren(...(a.kind === "dscan" ? dscan(a, ships) : local(a, jspace, maker.mine() ? maker.remove : null)));
  draw();
  line = summary(a, ships);
  el("bar").hidden = false;
  if (a.kind === "local" && (await fillNames(a)) && mine === shown) draw();
}

addEventListener("hashchange", () => {
  maker.forget();
  void show();
});
void show().catch(() => message("broken"));
