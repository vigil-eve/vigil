// Context window: where a character is, and what Vigil made of the last thing it copied in EVE.
//
// Tabs HERE / D-SCAN / LOCAL / PROBES, each with its latest copy and its age (tabs.ts). The
// full views come in the next steps; for now each tab gives a one-line summary.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { detail, mainName } from "./common";
import { destLabel } from "./jspace";
import { applyLook, panel, patch } from "./panel";
import { age, FIRST, next, TAB_NAME, tabStates, type Tab, type TabState, type View } from "./tabs";
import type { Assessment, Bookmark, Brief, Copied, DscanReport, Friends, GuideSite, IntelReport, LiveView, LocalView, Presence, Role, Settings, Sig, SiteCard, SiteCards, ThreatReason, ThreatView, Update, Wave } from "./types";

let settings: Settings = await invoke<Settings>("load_settings");
let update: Update | null = null;
let copies: Copied[] = [];
let view: View = FIRST;

const el = (id: string) => document.getElementById(id)!;
const who = el("who");
const cue = el("cue");
const tabsBox = el("tabs");
const body = el("body");
const foot = el("foot");

const shell = panel({
  openKey: "context_open",
  rectKey: "context_rect",
  locked: () => settings.locked,
  minSize: [220, 200],
});

void listen<Settings>("vigil-settings", ({ payload }) => {
  const marks = JSON.stringify(settings?.friendly_tags);
  settings = payload;
  applyLook(settings, "context_opacity");
  applyZoom();
  if (marks !== JSON.stringify(settings.friendly_tags)) reloadLocal();
  draw();
});

// ---- zoom: −, %, + in the header, or Ctrl + mouse wheel; 100% is the design size -------------

const ZOOM_MIN = 0.6;
const ZOOM_MAX = 2;
function applyZoom(): void {
  const z = settings.context_zoom || 1;
  for (const id of ["tabs", "body", "foot"]) (el(id).style as CSSStyleDeclaration & { zoom: string }).zoom = String(z);
  el("pct").textContent = `${Math.round(z * 100)}%`;
}
function setZoom(z: number): void {
  z = Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) * 100) / 100;
  if (z === settings.context_zoom) return;
  settings.context_zoom = z;
  applyZoom();
  patch({ context_zoom: z });
}
el("zin").addEventListener("click", () => setZoom((settings.context_zoom || 1) * 1.1));
el("zout").addEventListener("click", () => setZoom((settings.context_zoom || 1) / 1.1));
el("pct").addEventListener("click", () => setZoom(1));
document.addEventListener(
  "wheel",
  (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    setZoom((settings.context_zoom || 1) * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
  },
  { passive: false },
);
applyZoom();
applyLook(settings, "context_opacity");

// ---- intel (milestone 6): reports within the danger zone, newest first --------------------------

let intel: IntelReport[] = [];
void invoke<IntelReport[]>("intel_now").then((list) => {
  intel = list;
  draw();
});
void listen<IntelReport[]>("vigil-intel", ({ payload }) => {
  intel = payload;
  draw();
});

/** How long a report shows (as the Rust side). */
const INTEL_LIFE = 10 * 60_000;

/** INTEL: one block per report. Fades over its 10 minutes. */
function intelHtml(now: number): string {
  const channels = settings.intel_channels ?? [];
  if (!channels.length) return `<p class="note">Pick your intel channels in Settings › Intel.</p>`;
  if (!intel.length) {
    return `<p class="note">No reports within ${plural(settings.danger_zone, "jump")} of your characters in the last 10 minutes.</p>`;
  }
  return intel
    .map((r) => {
      const fade = Math.max(0.35, 1 - (0.65 * Math.max(0, now - r.at)) / INTEL_LIFE);
      const where = r.spots
        .map((s) => {
          const far = s.jumps === 0 ? "IN SYSTEM" : `${s.jumps} J`;
          const who = s.main ? "" : ` <span class="dim">· ${esc(s.character)}</span>`;
          return `<span class="isys"><b>${esc(s.system)}</b> <span class="ij${s.jumps <= 1 ? " near" : ""}">${far}</span>${who}</span>`;
        })
        .join("");
      const chips = [
        r.clear ? `<span class="chip low">CLEAR</span>` : "",
        r.count !== null && !r.clear ? `<span class="chip hot">+${r.count}</span>` : "",
        ...r.ships.map(([s, n]) => `<span class="chip">${esc(s)}${n > 1 ? ` ×${n}` : ""}</span>`),
        ...r.tags.map((t) => `<span class="chip medium">${esc(t.toUpperCase())}</span>`),
      ].join("");
      return `<div class="intel${r.clear ? " clear" : ""}" style="opacity:${fade.toFixed(2)}">
        <div class="ihead">${where}<span class="spacer"></span><span class="dim iage">${ago(now - r.at)}</span></div>
        ${chips ? `<div class="chips">${chips}</div>` : ""}
        <div class="itext"><span class="dim">${esc(r.reporter)} ›</span> ${esc(r.text)}</div>
      </div>`;
    })
    .join("");
}

// ---- copies -------------------------------------------------------------------------------------

/** Keeps one copy per character and kind, as the Rust side does. */
function keep(c: Copied): void {
  copies = copies.filter((x) => !(x.character === c.character && x.copy.kind === c.copy.kind)).concat(c);
}

let cueTimer: number | undefined;
void invoke<Copied[]>("latest_copies").then((list) => {
  list.forEach(keep);
  draw();
});
/** A few words in the header for a moment. */
function showCue(text: string, bad = false, ms = 4000): void {
  cue.textContent = text;
  cue.classList.toggle("bad", bad);
  cue.hidden = false;
  clearTimeout(cueTimer);
  cueTimer = window.setTimeout(() => (cue.hidden = true), ms);
}
void listen<Copied>("vigil-copy", ({ payload }) => {
  keep(payload);
  // "✓ D-SCAN READ" for a few seconds, so the pilot knows the copy was picked up. A fit opens
  // no tab: it goes to the character's tile ("✓ FIT → CHARACTER · SHIP", about 3 s).
  const k = payload.copy.kind;
  const f = payload.fit;
  showCue(
    k === "locations" ? "✓ LOCATIONS READ" : k !== "fit" ? `✓ ${TAB_NAME[k]} READ` : f ? `✓ FIT → ${payload.character.toUpperCase()} · ${f.ship.toUpperCase()}` : "FIT NOT RECOGNISED",
    k === "fit" && !f,
    k === "fit" ? 3000 : 4000,
  );
  draw();
});

// ---- live numbers and system briefings ------------------------------------------------------------

let live: LiveView = { k: {}, j: {} };
void invoke<LiveView>("live_now").then((v) => {
  live = v;
  draw();
});
void listen<LiveView>("vigil-live", ({ payload }) => {
  live = payload;
  draw();
});

/** System name → its briefing (null: unknown system), fetched once. */
const briefs = new Map<string, Brief | null>();
function brief(system: string): Brief | null | undefined {
  if (!briefs.has(system)) {
    briefs.set(system, null);
    void invoke<Brief | null>("system_brief", { name: system }).then((b) => {
      briefs.set(system, b);
      draw();
    });
  }
  return briefs.get(system);
}

// A click on the kills line: the system on zKillboard, in the zKillboard window. On a corporation or a
// kill under THREAT: its zKillboard page.
body.addEventListener("click", (e) => {
  const link = (e.target as Element).closest<HTMLElement>("[data-zk]");
  if (link) void invoke("open_zkill", { systemId: Number(link.dataset.zk) });
  const corp = (e.target as Element).closest<HTMLElement>("[data-zkcorp]");
  if (corp) void invoke("open_zkill_corp", { corpId: Number(corp.dataset.zkcorp) });
  const kill = (e.target as Element).closest<HTMLElement>("[data-zkkill]");
  if (kill) void invoke("open_zkill_kill", { killId: Number(kill.dataset.zkkill) });
});

// ---- Local lookups ------------------------------------------------------------------------------

/** The latest lookup per character. */
const locals = new Map<string, LocalView>();
const takeLocal = (v: LocalView) => {
  locals.set(v.character, v);
  draw();
};
/** All Local views again: their WH marks follow the settings and who is blue. */
const reloadLocal = () => void invoke<LocalView[]>("local_views").then((list) => list.forEach(takeLocal));
reloadLocal();
void listen<LocalView>("vigil-local", ({ payload }) => takeLocal(payload));

// ---- signed-in characters (optional EVE sign-in) -----------------------------------------------

/** Who each signed-in character counts as friendly, by character name. */
let friends: Record<string, Friends> = {};
/** What ESI says about signed-in characters, by character ID (docked, where). */
let presence: Record<string, Presence> = {};
void invoke<Record<string, Friends>>("friends_now").then((f) => {
  friends = f;
  draw();
});
void invoke<Record<string, Presence>>("presence_now").then((p) => {
  presence = p;
  draw();
});
void listen<Record<string, Friends>>("vigil-friends", ({ payload }) => {
  friends = payload;
  reloadLocal();
  draw();
});
void listen<Record<string, Presence>>("vigil-presence", ({ payload }) => {
  presence = payload;
  draw();
});

/** Threat level per system (zKillboard last 2 h, Local; crates/threat). */
let threat: ThreatView = { systems: {}, groups: {}, ships: {} };
void invoke<ThreatView>("threat_now").then((t) => {
  threat = t;
  draw();
});
void listen<ThreatView>("vigil-threat", ({ payload }) => {
  threat = payload;
  draw();
});

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** One reason, in plain words. */
function reasonText(r: ThreatReason): string {
  switch (r.kind) {
    case "last_kill": {
      const ship = r.victim_ship !== null ? threat.ships[r.victim_ship] : undefined;
      const g = r.corp !== null ? threat.groups[r.corp] : undefined;
      const by = g?.ticker ? ` of [${g.ticker}]` : "";
      return `Last kill ${ago(r.ago)}: ${ship ? `a ${ship}` : "a kill"}, by ${plural(r.pilots, "pilot")}${by}.`;
    }
    case "kills":
      return `${plural(r.n, "kill")} in the last 2 h.`;
    case "dangerous_in_local":
      return `${plural(r.n, "dangerous pilot")} in Local${r.from_killers ? `, ${r.from_killers} from groups that killed here` : ""}.`;
    case "no_recent_local":
      return "No recent Local copy (copy Local to include it).";
    case "no_kill_data":
      return r.failed ? "zKillboard not reachable." : "Asking zKillboard…";
  }
}

const groupTag = (id: number | null) => {
  const t = id !== null ? threat.groups[id]?.ticker : undefined;
  return t ? `[${t}]` : "";
};

/** CORPS SEEN HERE (last 2 h) and LAST KILLS, under the threat box. A click opens zKillboard. */
function threatDetailHtml(a: Assessment | undefined): string {
  if (!a) return "";
  const parts: string[] = [];
  if (a.corps.length) {
    const rows = a.corps.map((c) => {
      const g = threat.groups[c.corp];
      const name = g?.name ?? `Corporation ${c.corp}`;
      const alliance = c.alliance !== null ? groupTag(c.alliance) : "";
      const danger = g?.danger != null ? `<span class="${g.danger >= 50 ? "danger" : g.danger >= 30 ? "warn" : ""}">${g.danger}% danger</span>` : "";
      const total = g?.kills != null ? `${g.kills.toLocaleString("en-US")} kills` : "";
      const stats = [danger, esc(total)].filter(Boolean).join(" · ");
      const local = c.in_local ? `<span class="chip hot">IN LOCAL ${c.in_local}</span>` : "";
      return `<div class="corpseen link" data-zkcorp="${c.corp}" title="Open on zKillboard"><span class="cname">${esc(groupTag(c.corp))} ${esc(name)}${alliance ? ` <span class="dim">${esc(alliance)}</span>` : ""}</span><span>${esc(plural(c.kills, "kill"))} here</span><span class="dim">${stats}</span>${local}</div>`;
    });
    parts.push(section("CORPS SEEN HERE · LAST 2 H"), ...rows);
  }
  if (a.recent.length) {
    const rows = a.recent.map((k) => {
      const ship = k.victim_ship !== null ? threat.ships[k.victim_ship] : undefined;
      const text = [ago(k.ago), ship ?? "a kill", plural(k.pilots, "pilot"), groupTag(k.corp)].filter(Boolean).join(" · ");
      return `<div class="lastkill link" data-zkkill="${k.id}" title="Open this kill on zKillboard">${esc(text)}</div>`;
    });
    parts.push(section("LAST KILLS"), ...rows);
  }
  return parts.join("");
}

/** THREAT: the level and its reasons, at the top of HERE. */
function threatHtml(a: Assessment | undefined): string {
  if (!a) return "";
  const word = a.level === "unknown" ? "UNKNOWN" : a.level.toUpperCase();
  const reasons = a.reasons.map((r) => `<div class="why">${esc(reasonText(r))}</div>`).join("");
  return `<div class="threatbox ${a.level}"><div class="tword">THREAT · <b>${word}</b></div>${reasons}</div>`;
}

/** The friendly test for a Local copy: the copier's own contacts when it is signed in, else
 *  every signed-in character's together. Null when nobody is signed in. */
function friendTest(copier: string): ((p: { id: number | null; corp: { id: number } | null; alliance: { id: number } | null }) => boolean) | null {
  const lists = friends[copier] ? [friends[copier]] : Object.values(friends);
  if (!lists.length) return null;
  const pilots = new Set(lists.flatMap((f) => f.pilots));
  const corps = new Set(lists.flatMap((f) => f.corps));
  const alliances = new Set(lists.flatMap((f) => f.alliances));
  return (p) => (p.id !== null && pilots.has(p.id)) || (!!p.corp && corps.has(p.corp.id)) || (!!p.alliance && alliances.has(p.alliance.id));
}

/** "docked in X" for a signed-in character that ESI shows docked. */
function dockedText(characterId: string | null): string | null {
  const p = characterId ? presence[characterId] : undefined;
  return p?.docked ? `docked in ${p.place ?? "a station"}` : null;
}

// A click on a pilot: their zKillboard page, in the zKillboard window.
body.addEventListener("click", (e) => {
  const row = (e.target as Element).closest<HTMLElement>("[data-pilot]");
  if (row) void invoke("open_zkill_pilot", { characterId: Number(row.dataset.pilot) });
});

// ---- sharing (docs/design/SHARE.md): the Rust side builds the link or the line and copies it ---

/** SHARE, "hide system" and COPY SUMMARY, at the top of D-SCAN and LOCAL. */
function shareHtml(c: Copied): string {
  const v = locals.get(c.character);
  const ready = c.copy.kind === "dscan" ? !!c.dscan : !!v && v.at === c.at && !v.busy;
  const off = ready ? "" : " disabled";
  const tip = (text: string) => `title="${ready ? text : "Looking up names…"}"`;
  const hide = settings.share_hide_system;
  return `<div class="share" data-who="${esc(c.character)}" data-at="${c.at}"><button type="button" data-share="link"${off} ${tip("Copy a link that anyone can open in a browser. Your own characters and who is blue are never in it")}>SHARE</button><button type="button" data-share="hide" class="hide${hide ? " on" : ""}" aria-pressed="${hide}" title="Leave the system out of the link"><span class="box"></span>hide system</button><button type="button" data-share="summary"${off} ${tip("Copy one line for EVE or Discord chat")}>COPY SUMMARY</button></div>`;
}

body.addEventListener("click", (e) => {
  const b = (e.target as Element).closest<HTMLButtonElement>("button[data-share]");
  const at = b?.closest<HTMLElement>(".share")?.dataset;
  if (!b || !at) return;
  if (b.dataset.share === "hide") {
    settings.share_hide_system = !settings.share_hide_system;
    patch({ share_hide_system: settings.share_hide_system });
    draw();
    return;
  }
  const summary = b.dataset.share === "summary";
  invoke("share_copy", { character: at.who, at: Number(at.at), summary }).then(
    () => showCue(summary ? "✓ SUMMARY COPIED" : "✓ LINK COPIED"),
    () => showCue("NOT COPIED, TRY AGAIN", true),
  );
});

// ---- tabs ---------------------------------------------------------------------------------------

tabsBox.addEventListener("click", (e) => {
  const b = (e.target as Element).closest<HTMLButtonElement>("button[data-tab]");
  if (!b) return;
  view = { ...view, active: b.dataset.tab as Tab };
  draw();
});

// ---- drawing ------------------------------------------------------------------------------------

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** What to copy in EVE to fill an empty tab. */
const HOW: Record<Exclude<Tab, "here" | "intel">, string> = {
  dscan: "No d-scan yet. In EVE, click the d-scan results and copy them (Ctrl+A, Ctrl+C).",
  local: "No Local list yet. In EVE, click the Local member list and copy it (Ctrl+A, Ctrl+C).",
  probes: "No probe results yet. In EVE, click the probe scanner results and copy them (Ctrl+A, Ctrl+C).",
};

const ROLE_NAME: Record<Role, string> = { combat: "COMBAT", recon: "RECON", logi: "LOGI", hauler: "HAULER", other: "OTHER" };

/** D-SCAN (canvas board "Context window — draft", 2; rules adapted from Haruspex). */
function dscanHtml(r: DscanReport): string {
  const plural = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`;
  const parts = [
    `<div class="big"><b>${r.ships}</b><span>${r.ships === 1 ? "ship" : "ships"} on scan</span><span class="dim">· ${plural(r.others, "other object")}</span></div>`,
  ];
  const extra = [
    r.drones && plural(r.drones, "drone"),
    r.fighters && plural(r.fighters, "fighter"),
    r.structures && plural(r.structures, "structure"),
    r.wrecks && plural(r.wrecks, "wreck"),
    r.npcs && plural(r.npcs, "NPC"),
  ].filter(Boolean);
  if (extra.length) parts.push(`<div class="also">${extra.join(" · ")}</div>`);

  if (r.ships > 0) {
    parts.push(
      `<div class="roles">${r.roles
        .map(([role, n]) => {
          const pct = Math.round((n / r.ships) * 100);
          return `<div class="role"><span class="rname">${ROLE_NAME[role]}</span><span class="bar"><span class="fill ${role}" style="width:${pct}%"></span></span><span class="rnum">${n} · ${pct}%</span></div>`;
        })
        .join("")}</div>`,
    );
  }
  if (r.signals.length) {
    parts.push(
      section("SIGNALS OF INTEREST"),
      `<div class="signals">${r.signals
        .map(
          (s) =>
            `<div class="signal"><span class="chip ${s.level}">${esc(s.chip)}</span><span><b>${esc(s.label)}</b> <span class="dim">${s.hulls.map(([h, n]) => `${esc(h)} ×${n}`).join(" · ")}</span></span></div>`,
        )
        .join("")}</div>`,
    );
  }
  if (r.conditions.length) {
    parts.push(
      section("FIELD CONDITIONS"),
      ...r.conditions.map((c) => `<div class="cond"><b class="${c.level}">${esc(c.what)}</b> <span class="dim">· ${esc(c.why)}</span></div>`),
    );
  }
  const threat = r.threat === "none" ? "" : ` Threat ${r.threat.toUpperCase()}.`;
  parts.push(
    section("ASSESSMENT"),
    `<div class="assess ${r.threat}"><b>${esc(r.fleet ?? (r.ships ? "No clear pattern" : "Nothing to worry about on scan"))}</b><br><span>${esc(r.lines.join(" ") + threat)}</span></div>`,
  );
  return parts.join("");
}

// ---- PROBES -------------------------------------------------------------------------------------

/** Site cards per probe copy ("character|at"), asked once. */
const siteCards = new Map<string, SiteCards | null>();
/** The site whose card is open (copy key and signature ID). */
let openSite: string | null = null;

body.addEventListener("click", (e) => {
  const wiki = (e.target as Element).closest<HTMLElement>("[data-wiki]");
  if (wiki) void invoke("open_wiki_page", { site: wiki.dataset.wiki });
  const row = (e.target as Element).closest<HTMLElement>("[data-site]");
  if (!row || (e.target as Element).closest(".card")) return;
  openSite = openSite === row.dataset.site ? null : row.dataset.site!;
  draw();
});

/** Group as EVE writes it → short name and colour class. */
function groupOf(s: { group: string | null }): { name: string; cls: string } {
  const g = (s.group ?? "").toLowerCase();
  for (const [word, name] of [["combat", "Combat"], ["relic", "Relic"], ["data", "Data"], ["gas", "Gas"], ["ore", "Ore"], ["wormhole", "Wormhole"]] as const)
    if (g.includes(word)) return { name, cls: word };
  return { name: s.group ?? "?", cls: s.group ? "other" : "unknown" };
}

/** 41100000 → "41.1M", 1004775700 → "1.00B", 75600 → "75.6k". */
function short(n: number): string {
  const a = Math.abs(n);
  if (a >= 1e9) return `${(n / 1e9).toFixed(2)}B`;
  if (a >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (a >= 1e3) return `${(n / 1e3).toFixed(1)}k`;
  return String(Math.round(n));
}

function effectsText(w: Wave): string {
  const e = w.effects;
  return [e.scram && `scram ${e.scram}`, e.web && `web ${e.web}`, e.neut && `neut ${Math.abs(e.neut)}`, e.rrep && `remote rep ${e.rrep}`].filter(Boolean).join(" · ");
}

/** Wormhole space with Rykki's Guide first (Thera's sites come from the site guide). */
function rykkiSpace(system: string | null): boolean {
  const s = system ? update?.systems[system] : undefined;
  return s?.space === "j" && s.class !== "thera";
}

const DANGER: Record<string, string> = { safe: "safe", low: "mid", medium: "mid", high: "bad", deadly: "bad" };
/** What the wiki writes when a site has no gate limit. */
const NO_LIMIT = /^(unrestricted|not gated|ungated|(none|no limits?|tbc)$)/i;
const EWAR_RED = ["scram", "point", "neut"];

function ewarHtml(ewar: string[]): string {
  return ewar.map((e) => `<span class="chip ${EWAR_RED.includes(e) ? "d-bad" : "d-mid"}">${esc(e.toUpperCase())}</span>`).join("");
}

/** The line under a site guide site: danger, ship, gate limit, EWAR, escalation. */
function guideLine(s: GuideSite): string {
  const limit = s.shipLimit && !NO_LIMIT.test(s.shipLimit) ? `Gate: ${s.shipLimit}` : null;
  const text = [s.minShip, limit].filter((t): t is string => !!t).map((t) => `<span>${esc(t)}</span>`);
  return [
    `<span class="chip d-${DANGER[s.dangerLabel.toLowerCase()] ?? "na"}">${esc(s.dangerLabel.toUpperCase())}</span>`,
    text.join('<span class="faint">·</span>'),
    ewarHtml(s.ewar),
    s.escalation ? `<span class="esc">→ ${esc(s.escalation.toUpperCase())}</span>` : "",
  ].join("");
}

/** A site guide site's full card. No ISK (the Rust side leaves those sentences out). */
function guideHtml(s: GuideSite): string {
  const spawn = (p: GuideSite["waves"][number]["spawns"][number]) => {
    const n = p.min === null ? "" : p.max === null || p.max === p.min ? `${p.min}× ` : `${p.min}–${p.max}× `;
    const trigger = p.trigger && /^(yes|trigger)$/i.test(p.trigger) ? "" : p.trigger;
    return `<div>${n}${esc(p.name)} <span class="dim">· ${esc(p.shipClass)}</span>${p.tier ? ` <b class="flag">${esc(p.tier.toUpperCase())}</b>` : ""}${p.ewar.length ? ` ${ewarHtml(p.ewar)}` : ""}${p.trigger ? ` <b class="flag">TRIGGER</b>${trigger ? ` ${esc(trigger)}` : ""}` : ""}${p.note ? ` <span class="dim">${esc(p.note)}</span>` : ""}</div>`;
  };
  const about = [`Found in ${s.space}`, s.faction, s.rating, s.signature ? "Signature · scan with probes" : "Anomaly"].filter((t): t is string => !!t);
  const labelled = (label: string, text: string | null) => (text ? `<div><b class="lab">${label}</b> ${esc(text)}</div>` : "");
  const wiki = s.source.startsWith("https://wiki.eveuniversity.org/");
  return `<div class="card guide">${[
    s.description ? `<div>${esc(s.description)}</div>` : "",
    `<div class="dim">${about.map(esc).join(" · ")}</div>`,
    s.waves.map((w) => `<div class="wave"><b>${esc(w.wave)}</b><div class="spawns">${w.spawns.map(spawn).join("")}</div></div>`).join(""),
    s.waves.length ? "" : labelled("Enemies", s.enemies),
    labelled("Loot", s.loot),
    labelled("Escalation", s.escalation),
    s.status === "unverified" ? '<div class="flag">Not yet confirmed in game (wiki)</div>' : s.status === "event" ? '<div class="flag">Seasonal event site</div>' : "",
    `<div class="credit dim">From the EVE University wiki · CC BY-SA 4.0 · via expo-catalog${wiki ? ` <button class="wiki" data-wiki="${esc(s.name)}" title="Open this site's wiki page in the browser">OPEN WIKI PAGE</button>` : ""}</div>`,
  ].join("")}</div>`;
}

/** One line under a matched site (HTML). */
function siteLine(card: SiteCard): string {
  if (card.kind === "guide") return guideLine(card);
  return esc(rykkiLine(card));
}

function rykkiLine(card: Exclude<SiteCard, GuideSite>): string {
  if (card.kind === "combat") {
    return `C${card.wormhole_class} · ${card.waves.length} waves · peak DPS ${short(card.peak_dps)} · ${short(card.total_ehp)} EHP · blue loot ${short(card.blue_loot)}`;
  }
  return `${card.contents.map((c) => c.name).join(", ")} · about ${short(card.estimated_value)} ISK`;
}

function waveHtml(w: Wave): string {
  const fx = effectsText(w);
  const spawns = w.sleepers
    .map((s) => `${s.qty}× ${esc(s.sleeper)}${s.flag ? ` <b class="flag">${esc(s.flag.toUpperCase())}</b>` : ""}`)
    .join(", ");
  return `<div class="wave"><div><b>${esc(w.wave)}</b> <span class="dim">· DPS ${short(w.dps)} · alpha ${short(w.alpha)} · ${short(w.ehp)} EHP${fx ? ` · ${fx}` : ""}</span></div><div class="spawns">${spawns}</div>${w.note ? `<div class="dim">${esc(w.note)}</div>` : ""}</div>`;
}

/** The full card under a row. */
function cardHtml(card: SiteCard, pricesAsOf: string | null): string {
  const from = `from Rykki's Guide${pricesAsOf ? ` (prices as of ${esc(pricesAsOf)})` : ""}`;
  if (card.kind === "guide") return guideHtml(card);
  if (card.kind === "combat") {
    return `<div class="card">${card.waves.map(waveHtml).join("")}<div class="dim">Blue loot ${short(card.blue_loot)} · ${from}</div></div>`;
  }
  const rows = card.contents.map((c) => `<div class="row"><span class="dim">${esc(c.name)}</span><span>${short(c.m3)} m³ · ${short(c.isk)} ISK</span></div>`).join("");
  return `<div class="card">${card.defenders ? waveHtml({ ...card.defenders, wave: "Defenders" }) : ""}${rows}<div class="dim">About ${short(card.estimated_value)} ISK${card.blue_loot ? ` · blue loot ${short(card.blue_loot)}` : ""} · ${from}</div></div>`;
}

/** PROBES (canvas boards "Context window — draft", 4 and 5): signatures first, then anomalies. */
function probesHtml(copy: Copied, all: Sig[]): string {
  const key = `${copy.character}|${copy.at}`;
  if (!siteCards.has(key)) {
    siteCards.set(key, null);
    const names = [...new Set(all.map((s) => s.name).filter((n): n is string => !!n))];
    void invoke<SiteCards>("site_cards", { names, system: copy.system }).then((c) => {
      siteCards.set(key, c);
      draw();
    });
  }
  const found = siteCards.get(key);
  const isNew = new Set(copy.new_ids ?? []);
  const sigs = all.filter((s) => s.kind === "signature");
  const anoms = all.filter((s) => s.kind === "anomaly");
  const open = sigs.filter((s) => !s.group).length;
  const fresh = copy.new_ids ? sigs.filter((s) => isNew.has(s.id)).length : null;

  const parts = [
    `<div class="big"><b>${sigs.length}</b><span>${sigs.length === 1 ? "signature" : "signatures"}</span><span class="dim">${fresh !== null ? ` · ${fresh} new since your last scan` : ""} · ${open} not scanned down</span></div>`,
  ];
  const counts = new Map<string, { name: string; n: number }>();
  for (const s of sigs) {
    const g = groupOf(s);
    const c = counts.get(g.cls) ?? { name: g.name, n: 0 };
    c.n += 1;
    counts.set(g.cls, c);
  }
  if (counts.size) {
    parts.push(`<div class="chips groups">${[...counts.entries()].map(([cls, c]) => `<span class="chip g-${cls}">${esc((cls === "unknown" ? "UNKNOWN" : c.name).toUpperCase())} ${c.n}</span>`).join("")}</div>`);
  }

  const row = (s: Sig) => {
    const g = groupOf(s);
    const card = s.name ? found?.cards[s.name] : undefined;
    const id = `${key}|${s.id}`;
    const seen = copy.new_ids ? (isNew.has(s.id) ? `<span class="chip g-gas">NEW</span>` : `<span class="chip seen">SEEN</span>`) : "";
    const head = `<div class="sig"><span class="sid">${esc(s.id)}</span><span class="g-${g.cls} gname">${esc(g.name)}</span><span class="sname">${s.name ? esc(s.name) : `<span class="faint">—</span>`}</span><span class="dim sig-pct">${Math.round(s.signal)}%</span><span>${seen}</span></div>`;
    if (!card) return `<div class="sigrow">${head}</div>`;
    return `<div class="sigrow link" data-site="${esc(id)}" title="Show the site card">${head}<div class="sline">↳ ${siteLine(card)}</div>${openSite === id ? cardHtml(card, found?.prices_as_of ?? null) : ""}</div>`;
  };
  if (sigs.length) parts.push(section("SIGNATURES"), sigs.map(row).join(""));
  if (anoms.length) parts.push(section(`ANOMALIES · ${anoms.length}`), anoms.map(row).join(""));

  return parts.join("");
}

/** The systems a Locations copy's rows are in: each row's own, else where it was copied. */
function locationsSpaces(c: Copied): (string | null)[] {
  return c.copy.kind === "locations" ? [...new Set(c.copy.sites.map((b) => b.system ?? c.system))] : [];
}

/** PROBES from a Locations copy (saved bookmarks, LOCATIONS_COPY_PROMPT.md): the sites it names,
 *  with their group, line and card as for a scanner copy, from each row's own system's guide. No
 *  signal, distance or NEW/SEEN: bookmarks are not a scan. */
function locationsHtml(copy: Copied, sites: Bookmark[], others: number): string {
  const key = `${copy.character}|${copy.at}`;
  const systems = locationsSpaces(copy);
  for (const system of systems) {
    const k = `${key}|${system ?? ""}`;
    if (siteCards.has(k)) continue;
    siteCards.set(k, null);
    const names = [...new Set(sites.filter((b) => (b.system ?? copy.system) === system).map((b) => b.name))];
    void invoke<SiteCards>("site_cards", { names, system }).then((c) => {
      siteCards.set(k, c);
      draw();
    });
  }
  const named = systems.filter((s) => s !== null).length;
  const parts = [
    `<div class="big"><b>${sites.length}</b><span>${sites.length === 1 ? "site" : "sites"} from Locations</span><span class="dim">${others ? ` · + ${plural(others, "other bookmark")}` : ""}${named > 1 ? ` · ${named} systems` : ""}</span></div>`,
  ];
  const counts = new Map<string, { name: string; n: number }>();
  for (const b of sites) {
    const g = groupOf(b);
    const c = counts.get(g.cls) ?? { name: g.name, n: 0 };
    c.n += 1;
    counts.set(g.cls, c);
  }
  if (counts.size) {
    parts.push(`<div class="chips groups">${[...counts.entries()].map(([cls, c]) => `<span class="chip g-${cls}">${esc((cls === "unknown" ? "UNKNOWN" : c.name).toUpperCase())} ${c.n}</span>`).join("")}</div>`);
  }
  const row = (b: Bookmark, i: number) => {
    const g = groupOf(b);
    const system = b.system ?? copy.system;
    const found = siteCards.get(`${key}|${system ?? ""}`);
    const card = found?.cards[b.name];
    const id = `${key}|loc${i}`;
    const elsewhere = b.system && b.system !== copy.system ? ` <span class="dim">${esc(b.system)}</span>` : "";
    const head = `<div class="sig"><span class="sid">${b.id ? esc(b.id) : `<span class="faint">—</span>`}</span><span class="g-${g.cls} gname">${esc(g.name)}</span><span class="sname">${esc(b.name)}${elsewhere}</span><span></span><span></span></div>`;
    if (!card) return `<div class="sigrow">${head}</div>`;
    return `<div class="sigrow link" data-site="${esc(id)}" title="Show the site card">${head}<div class="sline">↳ ${siteLine(card)}</div>${openSite === id ? cardHtml(card, found?.prices_as_of ?? null) : ""}</div>`;
  };
  if (sites.length) parts.push(section("SITES"), sites.map(row).join(""));
  return parts.join("");
}

/** The corporation chip a click highlights in the pilot list (null: none); for which copy. */
let corpPick: { copy: string; key: string } | null = null;

body.addEventListener("click", (e) => {
  const chip = (e.target as Element).closest<HTMLElement>("[data-corp]");
  if (!chip) return;
  const key = chip.dataset.corp!;
  const copy = chip.dataset.copy!;
  corpPick = corpPick?.key === key && corpPick.copy === copy ? null : { copy, key };
  draw();
});

/** Why a pilot has no kill stats (local.rs `Skip`): the row's text, and its hover. */
const SKIP = {
  corp: ["same corp", "Not checked: in the same corporation as one of your characters."],
  alliance: ["same alliance", "Not checked: in the same alliance as one of your characters."],
  limit: ["not checked", "Not checked: Vigil asks zKillboard for the first 50 pilots only. Click to open their zKillboard page."],
} as const;

/** LOCAL (canvas board "Context window — draft", 3; danger rule from Haruspex). */
function localHtml(copy: Copied, names: string[]): string {
  const v = locals.get(copy.character);
  const off = !settings.online_features;
  // A lookup from before the switch changed is not shown.
  const look = v && v.at === copy.at && v.offline === off ? v : null;
  const pilots = look?.pilots ?? names.map((name) => ({ name, id: null, own: false, corp: null, alliance: null, stats: null, state: "waiting" as const, skip: null, wh: false }));
  // Known wormhole groups: marked on the Rust side (wh_groups.rs).
  const isWh = (p: (typeof pilots)[number]) => p.wh;
  const friendly = friendTest(copy.character);
  // Friendly tags (settings): corporation or alliance names or tickers, never danger.
  const tags = new Set((settings.friendly_tags ?? []).map((g) => g.trim().toLowerCase()).filter(Boolean));
  const tagged = (p: (typeof pilots)[number]) =>
    [p.corp?.name, p.corp?.ticker, p.alliance?.name, p.alliance?.ticker].some((x) => !!x && tags.has(x.toLowerCase()));
  const isBlue = (p: (typeof pilots)[number]) => !p.own && (!!friendly?.(p) || tagged(p));
  const dangerous = pilots.filter((p) => p.stats?.dangerous && !p.own && !isBlue(p)).length;
  const inWh = pilots.filter(isWh).length;
  const blues = pilots.filter(isBlue).length;

  const parts = [
    `<div class="big"><b>${pilots.length}</b><span>in Local</span>${dangerous ? `<span class="danger">· ${dangerous} dangerous</span>` : ""}${inWh ? `<span class="whc">· ${inWh} in wormhole groups</span>` : ""}${blues ? `<span class="bluec">· ${blues} blue</span>` : ""}</div>`,
  ];
  const info = copy.system ? update?.systems[copy.system] : undefined;
  if (info?.space === "j") parts.push(`<div class="also">In a wormhole, Local only lists pilots who have spoken.</div>`);
  if (off) parts.push(`<div class="also">Online features off: no corporations, kills or danger.</div>`);
  else if (!look || look.busy) parts.push(`<div class="also">Looking up ${pilots.length} ${pilots.length === 1 ? "name" : "names"}…</div>`);
  if (look?.esi_failed) parts.push(`<div class="moved">ESI not reachable: some names were not looked up.</div>`);
  if (look?.zkill_failed) parts.push(`<div class="moved">zKillboard not reachable for some pilots; corporations still shown.</div>`);
  const others = pilots.filter((p) => !p.own && p.id !== null).length;
  const mates = pilots.some((p) => p.skip === "corp" || p.skip === "alliance");
  if (look && look.stats_for < others)
    parts.push(`<div class="also">Kill stats for ${look.stats_for} of ${others}${mates ? " · your corp and alliance not checked" : ""}.</div>`);

  // By corporation: NPC corps together, the biggest first, small ones as Others. A click on
  // a chip highlights its pilots below.
  const copyKey = `${copy.character}|${copy.at}`;
  const corpOf = (p: (typeof pilots)[number]) => (!p.corp ? "Unknown" : p.corp.npc ? "NPC corps" : p.corp.name ?? `Corporation ${p.corp.id}`);
  const pick = corpPick?.copy === copyKey ? corpPick.key : null;
  let othersKeys = new Set<string>();
  if (look && !off) {
    const corps = new Map<string, { n: number; wh: boolean }>();
    for (const p of pilots) {
      if (p.own) continue;
      const key = corpOf(p);
      const c = corps.get(key) ?? { n: 0, wh: false };
      c.n += 1;
      c.wh ||= isWh(p);
      corps.set(key, c);
    }
    const sorted = [...corps.entries()].sort((a, b) => b[1].n - a[1].n || a[0].localeCompare(b[0]));
    const shown = sorted.slice(0, 8);
    const rest = sorted.slice(8).reduce((s, [, c]) => s + c.n, 0);
    othersKeys = new Set(sorted.slice(8).map(([k]) => k));
    const chip = (key: string, text: string, wh: boolean) =>
      `<button type="button" class="corp${wh ? " wh" : ""}${pick === key ? " on" : ""}" data-corp="${esc(key)}" data-copy="${esc(copyKey)}" title="Highlight these pilots">${esc(text)}</button>`;
    if (shown.length) {
      parts.push(
        section("BY CORPORATION"),
        `<div class="corps">${shown.map(([name, c]) => chip(name, `${name} ${c.n}`, c.wh)).join("")}${rest ? chip("__others__", `Others ${rest}`, false) : ""}</div>`,
      );
    }
  }
  const picked = (p: (typeof pilots)[number]) =>
    !!pick && !p.own && (pick === "__others__" ? othersKeys.has(corpOf(p)) : corpOf(p) === pick);

  // Pilots, most dangerous first; blues after the others, the pilot's own characters last.
  const rank = (p: (typeof pilots)[number]) => [p.own ? 2 : isBlue(p) ? 1 : 0, p.stats?.dangerous ? 0 : 1, -(p.stats?.danger ?? -1), -(p.stats?.kills ?? -1)];
  const sorted = [...pilots].sort((a, b) => {
    const ra = rank(a), rb = rank(b);
    for (let i = 0; i < ra.length; i++) if (ra[i] !== rb[i]) return ra[i] - rb[i];
    return a.name.localeCompare(b.name);
  });
  const rows = sorted.map((p) => {
    const tag = p.alliance?.ticker ?? p.corp?.ticker ?? (p.corp?.npc ? "NPC" : "");
    const s = p.stats;
    const kills = s ? `${s.kills} kills` : p.state === "waiting" && !off ? "…" : p.state === "failed" ? "—" : p.skip && !off ? SKIP[p.skip][0] : "";
    const danger = s ? `<span class="${s.dangerous ? "danger" : s.danger >= 30 ? "warn" : ""}">${s.danger}%</span>` : "";
    const blue = isBlue(p);
    const chips = [
      isWh(p) ? `<span class="chip whchip">WH</span>` : "",
      p.own ? `<span class="chip">YOU</span>` : "",
      blue ? `<span class="chip bluechip" title="In your contacts, or your corporation or alliance">BLUE</span>` : "",
      s?.dangerous && !p.own && !blue ? `<span class="chip hot">DANGER</span>` : "",
    ].join("");
    return `<div class="pilot${p.id !== null && !p.own ? " link" : ""}${pick ? (picked(p) ? " hl" : " faded") : ""}"${p.id !== null && !p.own ? ` data-pilot="${p.id}" title="Open on zKillboard"` : ""}><span class="pname${s?.dangerous && !p.own && !blue ? " danger" : ""}">${esc(p.name)}${tag ? ` <span class="dim">[${esc(tag)}]</span>` : ""}</span><span class="pk dim"${!s && p.skip && !off ? ` title="${SKIP[p.skip][1]}"` : ""}>${kills}</span><span class="pd">${danger}</span><span class="pc">${chips}</span></div>`;
  });
  parts.push(section(off ? "PILOTS" : "PILOTS · MOST DANGEROUS FIRST"), `<div class="pilots">${rows.join("")}</div>`);
  if (!off) parts.push(`<div class="note">Danger = zKillboard danger ratio of 50% or more and at least 10 kills. Kill history only: Vigil does not guess what anyone intends.</div>`);
  return parts.join("");
}

function summary(t: TabState): string {
  const c = t.copy?.copy;
  if (!c) return `<p class="note">${HOW[t.tab as Exclude<Tab, "here" | "intel">]}</p>`;
  switch (c.kind) {
    case "dscan":
      return t.copy?.dscan ? dscanHtml(t.copy.dscan) : `<div class="big"><b>${c.rows.length}</b><span>objects on scan</span></div>`;
    case "local":
      return localHtml(t.copy!, c.pilots);
    case "probes":
      return probesHtml(t.copy!, c.sigs);
    case "locations":
      return locationsHtml(t.copy!, c.sites, c.others);
    default:
      return "";
  }
}

/** "3 min ago", "1 h 20 min ago". */
function ago(ms: number): string {
  const min = Math.floor(Math.max(0, ms) / 60_000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  return `${Math.floor(min / 60)} h ${String(min % 60).padStart(2, "0")} min ago`;
}

const section = (title: string) => `<div class="sec">${esc(title)}</div>`;
const row = (label: string, value: string) => `<div class="row"><span class="dim">${esc(label)}</span><span>${value}</span></div>`;

/** HERE: the arrival briefing for `system` (canvas board "Context window — draft", 1). */
function hereHtml(character: string, system: string, tiles: Update["tiles"], now: number): string {
  const info = update?.systems[system];
  const b = brief(system);
  const parts = [`<div class="big"><b>${esc(system)}</b><span>${esc(detail(info))}</span></div>`];
  const off = !settings.online_features;
  if (off) parts.push(`<div class="kills dim">Online features off</div>`);
  else parts.push(threatHtml(threat.systems[system]), threatDetailHtml(threat.systems[system]));
  const me = tiles.find((t) => t.character === character);
  const docked = dockedText(me?.character_id ?? null);

  // Kills: zKillboard in J-space (red with kills in the last hour), ESI in known space.
  if (off) {
    // No kills: they come from zKillboard and ESI.
  } else if (info?.space === "j") {
    const k = live.j[system];
    if (!k) parts.push(`<div class="kills dim">Kills: asking zKillboard…</div>`);
    else {
      const hot = k.h1 > 0;
      parts.push(
        `<div class="kills">${hot ? `<span class="chip hot">HOT · KILLS IN LAST HOUR</span>` : ""}<button type="button" class="zk${hot ? " hot" : ""}" data-zk="${info.id}" title="Open on zKillboard">1H ${k.h1} · 6H ${k.h6} ↗ zKillboard</button></div>`,
      );
    }
  } else if (info) {
    const k = live.k[system];
    parts.push(
      k
        ? `<div class="kills">LAST HOUR · <b>DEATHS ${k.deaths}</b> · NPC ${k.npc} · JUMPS ${k.jumps}</div>`
        : `<div class="kills dim">No deaths, NPC kills or jumps in the last hour (ESI).</div>`,
    );
  }

  if (docked) parts.push(`<div class="also">${esc(character)} is ${esc(docked)}.</div>`);

  if (b?.statics.length) {
    parts.push(section("STATICS"), `<div class="chips">${b.statics.map((s) => `<span class="chip">${esc(`${s.code} → ${destLabel(s.destination)}`)}</span>`).join("")}</div>`);
  }
  if (b?.modifiers.length && info?.effect) {
    const known = b.modifiers.some((m) => m.value);
    parts.push(
      section(`EFFECT · ${info.effect.toUpperCase()}`),
      `<div class="mods">${b.modifiers
        .map((m) => `<div class="row"><span class="dim">${esc(m.name)}</span><span class="${m.value?.startsWith("-") ? "minus" : "plus"}">${esc(m.value ?? "?")}</span></div>`)
        .join("")}</div>`,
    );
    if (!known) parts.push(`<div class="note">Strength for this class is not known.</div>`);
  }

  if (b) {
    const rows: string[] = [];
    if (b.constellation) rows.push(row("Constellation", esc(b.constellation)));
    if (b.sun) rows.push(row("Sun", esc(b.sun)));
    const types = Object.entries(b.planet_types)
      .map(([t, n]) => `${n} ${t}`)
      .join(", ");
    rows.push(row("Planets", esc(types ? `${b.planets} · ${types}` : String(b.planets))));
    if (b.moons !== null) rows.push(row("Moons", String(b.moons)));
    parts.push(section("SYSTEM"), ...rows);
  }

  // Your other characters in this system, and when each arrived.
  const others = tiles
    .filter((t) => t.character !== character && t.system === system)
    .map((t) => {
      const at = update?.paths[t.character]?.at(-1)?.at;
      const where = [at ? `arrived ${ago(now - at)}` : "here", dockedText(t.character_id)].filter(Boolean).join(" · ");
      return row(t.character, esc(where));
    });
  if (others.length) parts.push(section("YOUR CHARACTERS HERE"), ...others);
  return parts.join("");
}

let lastHtml = "";
function draw(): void {
  document.body.classList.toggle("locked", settings.locked);
  const tiles = update?.tiles ?? [];
  const main = mainName(
    tiles.map((t) => t.character),
    settings.main,
  ) ?? null;
  const here: Record<string, string | null> = Object.fromEntries(tiles.map((t) => [t.character, t.system]));
  view = next(view, copies, main, here);
  const character = view.character;
  const system = character ? here[character] ?? null : null;
  const arrived = character ? update?.paths[character]?.at(-1)?.at ?? null : null;
  const states = tabStates(view, copies, here, arrived);
  const intelTab = states.find((s) => s.tab === "intel");
  if (intelTab) intelTab.at = intel[0]?.at ?? null;
  const now = Date.now();

  who.textContent = character ? `· ${character.toUpperCase()}${system ? ` · ${system.toUpperCase()}` : ""}` : "";

  const tabsHtml = states
    .map((s) => {
      const cls = [s.tab === view.active ? "on" : "", s.at === null ? "empty" : "", s.grey ? "grey" : ""].filter(Boolean).join(" ");
      const ageText = s.at === null ? "" : `<span class="age">${s.tab === "here" && now - s.at < 60_000 ? "NOW" : age(now - s.at)}</span>`;
      return `<button type="button" data-tab="${s.tab}" class="${cls}">${TAB_NAME[s.tab]}${ageText}</button>`;
    })
    .join("");

  const active = states.find((s) => s.tab === view.active)!;
  let bodyHtml: string;
  let footText = "";
  if (active.tab === "intel") {
    bodyHtml = intelHtml(now);
    const channels = settings.intel_channels ?? [];
    if (channels.length) footText = `From ${channels.join(", ")} · within ${plural(settings.danger_zone, "jump")} · each report shows 10 min`;
  } else if (!character) {
    bodyHtml = `<p class="note">No character yet.</p>`;
  } else if (active.tab === "here") {
    bodyHtml = system ? hereHtml(character, system, tiles, now) : `<p class="note">Waiting to see where ${esc(character)} is.</p>`;
    if (system) footText = "Arrival briefing · from the logs on every system change";
  } else {
    bodyHtml = summary(active);
    const c = active.copy;
    if (c) {
      if (c.copy.kind === "dscan" || c.copy.kind === "local") bodyHtml = shareHtml(c) + bodyHtml;
      if (active.grey) bodyHtml += `<p class="moved">Copied in ${esc(c.system ?? "another system")}: ${esc(character)} has jumped since.</p>`;
      footText = `Copied by ${c.character} ${age(now - c.at)} ago${c.system ? ` in ${c.system}` : ""}${c.copy.kind === "dscan" ? " · parsed on this PC, no network" : c.copy.kind === "local" ? (settings.online_features ? " · names checked through public ESI and zKillboard" : " · names not looked up") : c.copy.kind === "probes" ? (rykkiSpace(c.system) ? " · J-space sites from Rykki's Guide and the EVE University wiki" : " · Site details from the EVE University wiki (CC BY-SA 4.0)") : c.copy.kind === "locations" ? ` · from Locations, read on this PC, no network${locationsSpaces(c).some(rykkiSpace) ? " · J-space sites from Rykki's Guide and the EVE University wiki" : " · Site details from the EVE University wiki (CC BY-SA 4.0)"}` : ""}`;
    }
  }

  // Ages tick every update; only touch the page when something shows differently.
  const html = tabsHtml + "|" + bodyHtml + "|" + footText + "|" + active.grey;
  if (html === lastHtml) return;
  lastHtml = html;
  tabsBox.innerHTML = tabsHtml;
  body.innerHTML = bodyHtml;
  body.classList.toggle("grey", active.grey);
  foot.textContent = footText;
}

// ---- updates from the log loop ------------------------------------------------------------------

void listen<Update>("vigil-update", ({ payload }) => {
  update = payload;
  shell.stepAside(payload.step_aside);
  draw();
});

draw();
