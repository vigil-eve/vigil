// "Paste your d-scan or Local": makes a share without Vigil (docs/design/SHARE.md, level 2).
// The pasted text stays on this page: a d-scan is worked out here, and for a Local only the
// names go to ESI, once the person presses the button.

import { engine } from "./engine.js";
import { lookUp } from "./lookup.js";
import { h } from "./view.js";

const el = (id) => document.getElementById(id);
const box = el("make");
const paste = el("paste");
const go = el("go");
const said = el("said");
const systemBox = el("system");
const spaces = el("spaces");

const NOT_READ = {
  probes: "That is a probe scan. This page reads d-scans and Local lists.",
  fit: "That is a ship fitting. This page reads d-scans and Local lists.",
  null: "Not a d-scan or a Local list. In EVE, click the d-scan results or the Local member list, then Ctrl+A and Ctrl+C.",
};

/** What was pasted: { kind, n, names? }, or null. */
let read = null;
/** The Local being shared (its pilots can be removed), or null. */
let local = null;
let systems;

const say = (text, bad = false) => {
  said.textContent = text;
  said.classList.toggle("bad", bad);
};
const viewer = () => location.origin + location.pathname;

/** System names, for the box: name in lower case → [ID, name]. */
function allSystems() {
  systems ??= fetch("systems.json")
    .then((r) => r.json())
    .then((all) => new Map(Object.entries(all).map(([id, name]) => [name.toLowerCase(), [Number(id), name]])))
    .catch(() => {
      systems = undefined;
      return new Map();
    });
  return systems;
}
const isWormhole = (id) => id >= 31_000_000 && id < 32_000_000;

async function look() {
  const text = paste.value;
  read = null;
  go.disabled = true;
  if (!text.trim()) return say("");
  let found;
  try {
    found = (await engine())({ op: "read", text });
  } catch {
    return say("This page could not load its analysis. Reload it and try again.", true);
  }
  // Something else was typed meanwhile.
  if (paste.value !== text) return;
  const ok = found.kind === "dscan" || found.kind === "local";
  spaces.hidden = found.kind !== "dscan";
  if (!ok) return say(NOT_READ[found.kind] ?? NOT_READ.null, true);
  read = found;
  go.disabled = false;
  go.textContent = found.kind === "dscan" ? "ANALYSE" : "LOOK UP AND ANALYSE";
  say(
    found.kind === "dscan"
      ? `D-scan, ${found.n} ${found.n === 1 ? "line" : "lines"}. It is worked out in this browser and sent nowhere.`
      : `Local, ${found.n} ${found.n === 1 ? "name" : "names"}. The names are sent to ESI, EVE's public service, to find corporations.`,
  );
}

async function pickSystem() {
  const typed = systemBox.value.trim().toLowerCase();
  if (!typed) return { system: null };
  const s = (await allSystems()).get(typed);
  return s ? { system: s[0] } : { unknown: true };
}

async function run(show) {
  if (!read) return;
  const { kind, names } = read;
  const text = paste.value;
  const at = Date.now();
  go.disabled = true;
  try {
    const { system, unknown } = await pickSystem();
    if (unknown) {
      go.disabled = false;
      return say("That system is not known. Check its name, or leave it empty.", true);
    }
    const ask = await engine();
    const to = { viewer: viewer(), at, system };
    if (kind === "dscan") {
      const jspace = system === null ? el("wormhole").checked : isWormhole(system);
      local = null;
      show(ask({ op: "dscan", text, jspace, ...to }).link);
    } else {
      const wh = await fetch("wh_groups.json").then((r) => r.json()).catch(() => ({ alliances: [], corporations: [] }));
      const { pilots, failed } = await lookUp(names, wh, say);
      if (!pilots.some((p) => p.id !== null)) {
        go.disabled = false;
        return say(failed ? "ESI is not answering. Try again in a minute." : "ESI knows none of these names.", true);
      }
      local = { pilots, failed, to };
      show(localLink(ask));
    }
    // The text is not needed any more.
    paste.value = "";
    read = null;
    spaces.hidden = true;
    say("");
    box.open = false;
  } catch {
    go.disabled = false;
    say("That did not work. Reload the page and try again.", true);
  }
}

const localLink = (ask) => ask({ op: "local", pilots: local.pilots, esi_failed: local.failed, ...local.to }).link;

/** Sets the box up; `show(link)` puts a link on the page. */
export function wireMaker(show) {
  paste.addEventListener("input", () => void look());
  go.addEventListener("click", () => void run(show));
  systemBox.addEventListener("input", async () => {
    const typed = systemBox.value.trim().toLowerCase();
    const all = typed.length > 1 ? await allSystems() : new Map();
    const hits = [];
    for (const [low, [, name]] of all) {
      if (low.startsWith(typed)) hits.push(name);
      if (hits.length === 8) break;
    }
    el("systems").replaceChildren(...hits.map((name) => {
      const o = h("option");
      o.value = name;
      return o;
    }));
  });
  // Browsers keep what was typed across a reload: start empty.
  paste.value = "";
  return {
    /** Removes a pilot from the Local just made and shows it again. */
    remove: async (id) => {
      if (!local) return;
      local.pilots = local.pilots.filter((p) => p.id !== id);
      show(localLink(await engine()));
    },
    /** Another link was opened: it is not ours to change. */
    forget: () => (local = null),
    mine: () => !!local,
  };
}
