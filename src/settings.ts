// Settings window, built to docs/design/SETTINGS.md: a menu of the sections on the left, one list
// on the right, every change applied at once. Rows that cannot work yet are real controls that
// save their value, marked COMING SOON. Changed from the spec at the owner's request (2026-12-12/13):
// EVE sign-in first, then Characters, then Overlay look; no placement mode, voice mode, quick
// mute or clipboard rows; your own hotkey; RESET TILE SIZES, the context text size and the
// exports folder kept. The window never takes focus, except while the pilot types into a list
// or records a hotkey; then the EVE client that was in front comes back.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mainName } from "./common";
import { markdownHtml } from "./markdown";
import { applyLook, panel, patch } from "./panel";
import { COLOURS, cleanLetters, rowHtml, siteHost, siteTabs, tabLetters, tabRow } from "./sitetabs";
import { SIZES, TILE_H, isSide, pilotsChanged, radius, tileWidth, unit } from "./preview";
import type { Settings, SsoView, TileState, Update, VoiceInfo, Website } from "./types";

const BAD_ADDRESS = "The address must start with https://";

interface FolderView {
  which: "logs" | "trips" | "exports";
  path: string;
  custom: boolean;
  restart: boolean;
  ok: boolean | null;
  status: string | null;
}

let settings: Settings = await invoke<Settings>("load_settings");
let sso: SsoView = await invoke<SsoView>("sso_view");
const version = await invoke<string>("app_version").catch(() => "");
/** "expo-catalog <commit> (<date>)", or null when the site guide is missing. */
const siteGuide = await invoke<string | null>("site_guide_version").catch(() => null);
const privacy = markdownHtml(await invoke<string>("privacy_text").catch(() => ""));
let voiceInfo: VoiceInfo = await invoke<VoiceInfo>("voice_info").catch(() => ({ voices: [], missing: ["voice pack missing"], clips: [], devices: [] }));
let tiles: TileState[] = [];
let front: string | null = null;
let folders: FolderView[] = [];
/** Messages under a row (errors in red, results in green), by row. */
const notes: Record<string, { cls: "err" | "okmsg"; text: string }> = {};
/** VIEW panels open (licences, Fenris Creations notice). */
const views = new Set<string>();
/** The list being added to ("+ add" turned into a text box). */
let adding: string | null = null;

const el = (id: string) => document.getElementById(id)!;
const esc = (s: unknown) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const win = getCurrentWindow();
const list = el("list");
const nav = el("nav");
const ddMenu = el("dd-menu");

const shell = panel({ openKey: "settings_open", rectKey: "settings_rect", locked: () => settings.locked, minSize: [480, 240] });

// ---- building blocks ----------------------------------------------------------------------------

const SOON = '<span class="soon" title="Saved now; Vigil does not use it yet">COMING SOON</span>';

function row(id: string, name: string, sub: string, control: string, soon = false): string {
  const note = notes[id] ? `<div class="${notes[id].cls}">${esc(notes[id].text)}</div>` : "";
  return `<div class="row" data-row="${id}"><div class="l"><div class="name">${name}${soon ? SOON : ""}</div>${sub ? `<div class="sub">${sub}</div>` : ""}${note}</div><div class="c">${control}</div></div>`;
}
const slider = (key: string, v: number, min = 0) =>
  `<input type="range" min="${min}" max="100" step="1" data-slider="${key}" value="${Math.round(v * 100)}"><span class="pct" data-pct="${key}">${Math.round(v * 100)}%</span>`;
/** Zoom on hover: Off (1×) to 10× in steps of 0.5× (the slider counts half steps). */
const zoomLabel = (v: number) => (v <= 1 ? "Off" : `${v}×`);
const zoomSlider = (v: number) =>
  `<input type="range" min="2" max="20" step="1" data-slider="preview_zoom" value="${Math.round(v * 2)}"><span class="pct" data-pct="preview_zoom">${zoomLabel(v)}</span>`;
const toggle = (attr: string, on: boolean, disabled = false, title = "") =>
  `<button type="button" class="tg${on ? " on" : ""}" ${attr}${disabled ? " disabled" : ""}${title ? ` title="${esc(title)}"` : ""} aria-pressed="${on}"></button>`;
const choice = (key: string, options: [string | number, string][], current: unknown) =>
  `<span class="choice">${options.map(([v, label]) => `<button type="button" data-choice="${key}" data-value="${v}" class="${String(v) === String(current) ? "on" : ""}">${label}</button>`).join("")}</span>`;
const button = (attr: string, label: string, cls = "", disabled = false) => `<button type="button" class="btn ${cls}" ${attr}${disabled ? " disabled" : ""}>${label}</button>`;
const dropdown = (id: string, label: string) => `<button type="button" class="dd" data-dd="${id}">${esc(label)}</button>`;

type ListKey = "intel_channels" | "clear_words" | "ignore_words" | "silenced_systems" | "friendly_tags";
/** Chat channels found in EVE's logs (file names only), for the intel channel picker. */
let channels: string[] = [];
function chips(key: ListKey, cls = "", extra = ""): string {
  const items = (settings[key] ?? []) as string[];
  const shown = items.map((v, i) => `<span class="chip ${cls}">${esc(v)}<button type="button" data-del="${key}" data-i="${i}" title="Remove">×</button></span>`).join("");
  const add = adding === key ? `<input class="chip-input" data-input="${key}" spellcheck="false" autocomplete="off">` : `<button type="button" class="add" data-add="${key}">+ add</button>`;
  return extra + shown + add;
}

// ---- the sections -----------------------------------------------------------------------------

const SECTIONS: [string, string][] = [
  ["sso", "1 · EVE sign-in"],
  ["chars", "2 · Characters"],
  ["look", "3 · Overlay look"],
  ["preview", "4 · Client Preview"],
  ["voice", "5 · Voice"],
  ["intel", "6 · Intel"],
  ["local", "7 · D-Scan"],
  ["mapper", "8 · External Mapper"],
  ["websites", "9 · External Websites"],
  ["fits", "10 · Fits"],
  ["files", "11 · Files and data"],
  ["about", "12 · About"],
];

const HOTKEYS: [string, string][] = [
  ["Ctrl+Shift+V", "Ctrl + Shift + V"],
  ["Ctrl+Shift+H", "Ctrl + Shift + H"],
  ["Ctrl+Alt+V", "Ctrl + Alt + V"],
  ["Ctrl+Shift+F12", "Ctrl + Shift + F12"],
  ["off", "Off"],
];
/** "Ctrl+Alt+KeyK" → "Ctrl + Alt + K". */
const hotkeyLabel = (k: string) =>
  HOTKEYS.find(([v]) => v === k)?.[1] ??
  k
    .split("+")
    .map((p) => p.replace(/^(Key|Digit)(?=.)/, ""))
    .join(" + ");
/** A key pressed while recording a hotkey, as the shortcut library writes it: modifiers, then
 *  the key's code. Needs Ctrl or Alt (else it would block typing), except F1-F24 alone. */
function recordedHotkey(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  const fKey = /^F\d{1,2}$/.test(e.code);
  if (!e.ctrlKey && !e.altKey && !fKey) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.code].filter(Boolean).join("+");
}

function lookHtml(): string {
  const resized = Object.values(settings.tile_scale ?? {}).filter((s) => s !== 1).length;
  const zoom = Math.round((settings.context_zoom || 1) * 100);
  return [
    row("tiles_opacity", "Tiles opacity", "", slider("tiles_opacity", settings.tiles_opacity)),
    row("travel_opacity", "Travel window opacity", "", slider("travel_opacity", settings.travel_opacity)),
    row("context_opacity", "Context window opacity", "", slider("context_opacity", settings.context_opacity)),
    row("no_flashing", "No flashing", "Stops blinking outlines and pulses (photosensitivity)", toggle('data-toggle="no_flashing"', settings.no_flashing)),
    row(
      "hotkey",
      "Show / hide overlay",
      adding === "hotkey" ? "Press the keys: Ctrl or Alt with a key, or an F key. Esc cancels." : "",
      adding === "hotkey"
        ? '<input class="keybox" data-input="hotkey" readonly placeholder="press the keys…">'
        : dropdown("hotkey", hotkeyLabel(settings.hotkey)),
    ),
    row("hide_unless_front", "Hide when EVE is not in front", "", toggle('data-toggle="hide_unless_front"', settings.hide_unless_front)),
    row("sizes", "Tile sizes", resized ? `${resized} resized` : "All at 100%", button('data-act="reset-sizes"', "RESET TILE SIZES", "", !resized)),
    row("zoom", "Context window text size", `${zoom}%`, button('data-act="reset-zoom"', "RESET TO 100%", "", zoom === 100)),
  ].join("");
}

// 4 · Client Preview (docs/design/CLIENT_PREVIEW.md): live pictures of the EVE clients, drawn by
// Windows, docked to their tiles.

/** A half-size sample of a unit (a main tile and its preview) that follows the choices. */
function previewSample(): string {
  const side = isSide(settings.preview_side) ? settings.preview_side : "top";
  const sideways = side === "left" || side === "right";
  const u = unit(side, tileWidth(true), TILE_H, sideways ? 1 : settings.preview_size ?? 1, 16 / 9);
  const k = 0.5;
  const minX = Math.min(0, u.frame.x);
  const minY = Math.min(0, u.frame.y);
  const w = Math.max(tileWidth(true), u.frame.x + u.frame.w) - minX;
  const h = Math.max(TILE_H, u.frame.y + u.frame.h) - minY;
  const at = (x: number, y: number, bw: number, bh: number) =>
    `left:${(x - minX) * k}px;top:${(y - minY) * k}px;width:${bw * k}px;height:${bh * k}px`;
  const opacity = Math.max(0.4, Math.min(1, settings.preview_opacity ?? 1));
  return `<div class="pv-sample" aria-hidden="true" style="width:${w * k}px;height:${h * k}px">
    <span class="s-tile" style="${at(0, 0, tileWidth(true), TILE_H)};border-radius:${radius(u.square.tile)}"></span>
    <span class="s-frame" style="${at(u.frame.x, u.frame.y, u.frame.w, u.frame.h)};border-radius:${radius(u.square.preview)}"><span class="s-pic" style="opacity:${opacity}"></span></span>
  </div>`;
}

function previewHtml(): string {
  const on = !!settings.preview_on;
  const side = isSide(settings.preview_side) ? settings.preview_side : "top";
  const sideways = side === "left" || side === "right";
  const changed = pilotsChanged(settings);
  const sizes = SIZES.map((v): [number, string] => [v, `${Math.round(v * 100)}%`]);
  const sizeChoice = sideways
    ? `<span class="choice">${sizes.map(([v, label]) => `<button type="button" disabled class="${v === settings.preview_size ? "on" : ""}">${label}</button>`).join("")}</span>`
    : choice("preview_size", sizes, settings.preview_size);
  return [
    '<div class="foot">Live pictures of your EVE clients, docked to their tiles.</div>',
    `<div class="pv-section">`,
    `<div class="pv-rows">`,
    row("preview_on", "Client previews", "A live picture of each EVE client next to its tile.", toggle('data-toggle="preview_on"', on)),
    `<div class="${on ? "" : "dimmed"}">`,
    row("preview_side", "Dock side", "For every pilot. Unlocked, a pilot's own arrows can override it.", choice("preview_side", [["top", "TOP"], ["bottom", "BOTTOM"], ["left", "LEFT"], ["right", "RIGHT"]], side)),
    `<div class="${sideways ? "dimmed" : ""}">${row("preview_size", "Size", "Top and bottom: width as a share of the tile's. Left and right: always the tile's height. Scales with the tile.", sizeChoice)}</div>`,
    row("preview_opacity", "Opacity", "Of the preview only; the tile keeps its own look.", slider("preview_opacity", settings.preview_opacity ?? 1, 40)),
    row("preview_zoom", "Zoom on hover", "Hover a preview to see it bigger, from Off up to 10×. It grows away from the tile, over its neighbours; nothing else moves.", zoomSlider(settings.preview_zoom ?? 3)),
    row(
      "preview_pilots",
      "Per-pilot changes",
      `Sides and sizes set on the tiles while unlocked. Reset puts every pilot back on the settings above.${changed ? ` ${changed} pilot${changed === 1 ? "" : "s"} changed.` : ""}`,
      button('data-act="reset-previews"', "RESET", "", !changed),
    ),
    "</div></div>",
    `<div class="${on ? "" : "dimmed"}">${previewSample()}</div>`,
    "</div>",
  ].join("");
}

function charsHtml(): string {
  const names = tiles.map((t) => t.character);
  const main = mainName(names, settings.main);
  const hidden = new Set(settings.hidden_tiles ?? []);
  const rows = names.map((n) => {
    const isMain = n === main;
    const role = isMain ? '<span class="badge-main">MAIN</span>' : `<button type="button" class="setmain" data-main="${esc(n)}">set main</button>`;
    const on = isMain || !hidden.has(n);
    return `<div class="crow"><span class="l">${esc(n)}</span><span class="r">${role}</span><span class="t">${toggle(`data-tile="${esc(n)}"`, on, isMain, isMain ? "The main tile always shows: it carries the buttons" : "")}</span></div>`;
  });
  return `<div class="thead"><span class="l">CHARACTER (FROM THE LOGS)</span><span class="r">ROLE</span><span class="t">TILE</span></div>${
    rows.join("") || '<div class="foot">No character yet: log in a character in EVE.</div>'
  }`;
}

/** A clip's switch for the main or alts; a clip missing from the settings is on for the
 *  main and off for alts (voice.rs keeps the spec's defaults for the clips it knows). */
const clipOn = (id: string, alts: boolean) => (alts ? settings.voice_alts : settings.voice_main)?.[id] ?? !alts;
const play = (attr: string, title: string, disabled = false) =>
  `<button type="button" class="play" ${attr} title="${esc(title)}"${disabled ? " disabled" : ""}>▶</button>`;

function voiceHtml(): string {
  const muted = !settings.voice;
  const voices = voiceInfo.voices
    .map(([id, name, ok]) => {
      const on = settings.voice_name === id;
      return `<span class="vpick"><button type="button" data-choice="voice_name" data-value="${esc(id)}" class="${on ? "on" : ""}"${ok ? "" : ' title="Missing from the voice pack"'}>${esc(name)}</button>${play(`data-play-voice="${esc(id)}"`, `Hear ${name}`, !ok)}</span>`;
    })
    .join("");
  const rows = voiceInfo.clips.map(
    (c) =>
      `<div class="crow vrow"><span class="l">${esc(c.text)}</span><span class="t">${toggle(`data-clip="${esc(c.id)}" data-side="main"`, clipOn(c.id, false))}</span><span class="t">${toggle(`data-clip="${esc(c.id)}" data-side="alts"`, clipOn(c.id, true))}</span><span class="p">${play(`data-play-clip="${esc(c.id)}"`, `Hear "${c.text}"`)}</span></div>`,
  );
  const missing = voiceInfo.missing.length
    ? `<div class="err">Voice pack missing: ${esc(voiceInfo.missing.join("; "))}. Nothing is spoken; every visual cue still works.</div>`
    : "";
  return [
    row("voice_name", "Voice", "Both voices say the same lines", `<span class="vpicks">${voices}</span>`),
    row("spoken", "Spoken alerts", "", ""),
    missing,
    muted ? '<div class="err">Sound is muted (sound icon on the main tile): nothing plays, ▶ included.</div>' : "",
    rows.length ? `<div class="thead vrow"><span class="l">ALERT</span><span class="t">MAIN</span><span class="t">ALTS</span><span class="p"></span></div>${rows.join("")}` : "",
    row("audio_device", "Output device", "", dropdown("audio_device", settings.audio_device ?? "System default")),
    row("volume", "Volume", "", slider("volume", settings.volume)),
    row("ear", "Ear", "Keep Vigil apart from comms in your headset", choice("ear", [["left", "LEFT"], ["both", "BOTH"], ["right", "RIGHT"]], settings.ear)),
  ].join("");
}

/** The chosen channels (× removes) and "+ add channel": a menu of the channels in the logs. */
function intelChannels(): string {
  const shown = (settings.intel_channels ?? [])
    .map((v, i) => `<span class="chip hl">${esc(v)}<button type="button" data-del="intel_channels" data-i="${i}" title="Remove">×</button></span>`)
    .join("");
  return `${shown}<button type="button" class="add" data-dd="intel_channels">+ add channel</button>`;
}

function intelHtml(): string {
  return [
    row("intel_channels", "Intel channels", "In-game chats whose messages count as intel reports, picked from your chat logs", intelChannels()),
    row("danger_zone", "Danger zone", "Reports farther than this from all your characters stay quiet", dropdown("danger_zone", `${settings.danger_zone} jump${settings.danger_zone === 1 ? "" : "s"}`)),
    row("clear_words", "Clear words", "", chips("clear_words")),
    row("ignore_words", "Ignore words", "", chips("ignore_words")),
    row("silenced_systems", "Silenced systems", "", chips("silenced_systems")),
  ].join("");
}

function localHtml(): string {
  return row("friendly_tags", "Friendly tags", "Never flagged as danger (corporation or alliance names or tickers)", chips("friendly_tags", "green"));
}

/** The Mapper URL as the Rust side takes it: https:// and a host. */
const mapperOk = (u: string) => /^https:\/\/[^\s/]+/.test(u.trim());

/** 8 External Mapper (EXTERNAL_MAPPER.md): the address (the main tile's edge tab opens it). */
function mapperHtml(): string {
  const url = settings.mapper_url ?? "";
  const control =
    adding === "mapper_url"
      ? `<input class="chip-input url-input" data-input="mapper_url" value="${esc(url)}" placeholder="https://…" spellcheck="false" autocomplete="off">`
      : `<span class="info url-text">${url ? esc(url) : "not set"}</span>${button('data-add="mapper_url"', url ? "CHANGE" : "SET")}`;
  return [
    row(
      "mapper_url",
      "Mapper URL",
      adding === "mapper_url" ? "Paste the address, then Enter. Esc cancels." : "Your chain mapper's address: your map's link on Wanderer, or your group's Pathfinder or Tripwire",
      control,
    ),
    row("mapper_info", "", "", '<span class="info">Vigil shows this page only; it reads nothing from it.</span>'),
  ].join("");
}

// 9 · External Websites (docs/design/EXTERNAL_WEBSITES.md): four websites, each with an address,
// tab letters and a tab colour; saved one at a time through update_website (checked in Rust).

/** The preview of the main tile's top edge with the tabs that will show (slid out): the MAP tab
 *  first while a Mapper URL is set, then the websites. */
function sitesPreview(): string {
  const tabs = rowHtml(tabRow(mapperOk(settings.mapper_url ?? ""), false, siteTabs(settings.websites).map((t) => ({ ...t, open: false })))).replace(
    /class="site-tab/g,
    'tabindex="-1" class="site-tab out',
  );
  return `<div class="tab-preview" aria-hidden="true"><div class="pv-tile"><div class="site-tabs">${tabs}</div><span class="pv-power"></span>${tabs ? "" : '<span class="pv-none">No tabs yet</span>'}</div></div>`;
}

function websiteStatus(i: number, w: Website): string {
  if (notes[`site-url-${i}`]?.cls === "err") return `<span class="err">${BAD_ADDRESS}</span>`;
  if (!siteHost(w.url)) return '<span class="dim">No address: no tab on the main tile</span>';
  if (!w.letters) return '<span class="warnmsg">Tab shown, letters from the address until set</span>';
  return '<span class="okmsg">Tab shown</span>';
}

function websiteHtml(i: number): string {
  const w = settings.websites[i];
  const urlKey = `site-url-${i}`;
  const lettersKey = `site-letters-${i}`;
  const address =
    adding === urlKey
      ? `<input class="chip-input url-input" data-input="${urlKey}" value="${esc(w.url)}" placeholder="https://…" spellcheck="false" autocomplete="off">`
      : `<span class="info url-text">${w.url ? esc(w.url) : "not set"}</span>${button(`data-add="${urlKey}"`, w.url ? "CHANGE" : "SET")}`;
  const shown = tabLetters(w);
  const letters =
    adding === lettersKey
      ? `<input class="chip-input letters-input" data-input="${lettersKey}" value="${esc(w.letters)}" maxlength="3" spellcheck="false" autocomplete="off">`
      : `<span class="info">${w.letters ? esc(w.letters) : shown ? `${esc(shown)} <span class="dim">(from the address)</span>` : "not set"}</span>${button(`data-add="${lettersKey}"`, w.letters ? "CHANGE" : "SET")}`;
  const swatches = COLOURS.map(
    ([name, border, fill]) =>
      `<button type="button" class="swatch${w.colour === name ? " on" : ""}" data-swatch="${i}" data-value="${name}" style="--tab:${border};--tab-fill:${fill}" title="${name}" aria-label="${name}" aria-pressed="${w.colour === name}"></button>`,
  ).join("");
  return [
    `<div class="site-head">Website ${i + 1}</div>`,
    row(urlKey, "Address", adding === urlKey ? "Paste the address, then Enter. Esc cancels." : "", address),
    row(lettersKey, "Tab letters", adding === lettersKey ? "Up to 3 letters or digits, then Enter. Esc cancels." : "3 letters or digits; blank: from the address", letters),
    row(`site-colour-${i}`, "Tab colour", "", `<span class="swatches">${swatches}</span>`),
    `<div class="site-status">${websiteStatus(i, w)}</div>`,
  ].join("");
}

function websitesHtml(): string {
  return [
    `<div class="foot">Up to four websites, each opened by its own tab on top of the main tile, in a window like the External Mapper. A website with no address has no tab. Vigil shows these pages only; it reads nothing from them.</div>`,
    sitesPreview(),
    ...[0, 1, 2, 3].map(websiteHtml),
  ].join("");
}

/** Saves one website; the Rust side checks it and answers with the settings. */
function setWebsite(index: number, fields: Partial<Website>): Promise<void> {
  return invoke<Settings>("update_website", { index, patch: fields }).then((s) => {
    settings = s;
    draw();
  });
}

function fitsHtml(): string {
  return row(
    "fit_skills",
    "Assumed skill level",
    "Used for shield, armor and hull estimates from a copied fit (applies to the next fit copied)",
    choice("fit_skills", [[3, "III"], [4, "IV"], [5, "V"]], settings.fit_skills),
  );
}

function folderRow(f: FolderView, name: string): string {
  const status = f.status ? `<div class="${f.ok ? "okmsg" : "warnmsg"}">${esc(f.status)}</div>` : "";
  const restart = f.restart ? '<div class="warnmsg">Used from the next start of Vigil.</div>' : "";
  const controls = `<span class="path" title="${esc(f.path)}"><bdi>${esc(f.path)}</bdi></span>${button(`data-folder="${f.which}" data-act="change"`, "CHANGE")}${
    f.custom ? button(`data-folder="${f.which}" data-act="default"`, "DEFAULT") : ""
  }`;
  return row(`folder-${f.which}`, name, status + restart, controls);
}

function filesHtml(): string {
  const f = (w: FolderView["which"]) => folders.find((x) => x.which === w);
  const logs = f("logs");
  const trips = f("trips");
  const exports = f("exports");
  return [
    logs ? folderRow(logs, "EVE log folder") : "",
    trips ? folderRow(trips, "Trip log folder") : "",
    exports ? folderRow(exports, "Exports folder") : "",
    row(
      "clear",
      "Clear data",
      "Asks for confirmation; cannot be undone. The trip in progress stays.",
      button('data-act="clear-trips"', "CLEAR TRIP LOG", "warn"),
    ),
    row(
      "clear-sites",
      "Website sign-ins",
      "Closes the External Websites windows and deletes their sign-ins and cookies. Asks for confirmation; cannot be undone. The External Mapper and zKillboard keep theirs.",
      button('data-act="clear-sites"', "CLEAR WEBSITE SIGN-INS", "warn"),
    ),
  ].join("");
}

/** A link in the licences text; its address is in src-tauri/src/credits.rs. */
const link = (name: string, text: string) => `<button type="button" class="link" data-link="${name}">${text}</button>`;
/** The owner's licence and credits text (2026-12-13); THIRD_PARTY_NOTICES.md has the full notices. */
const LICENCES = [
  '<p class="vh">Vigil</p>',
  `<p>© 2026 Flaille. Vigil is free and open source under the GNU Affero General Public License, version 3 only (AGPL-3.0-only). The full licence and source code are at ${link("vigil", "github.com/vigil-eve/vigil")}.</p>`,
  '<p class="vh">Code adapted from other projects (MIT licence)</p>',
  `<p>${link("haruspex", "Haruspex")} by mogglemoss (Cormorant Fell). D-scan and Local analysis.</p>`,
  `<p>${link("eveshipfit", "EVEShipFit dogma engine")} by the EVEShipFit Team. Shield, armor and hull from a copied fit.</p>`,
  "<p>Their full licence notices are in THIRD_PARTY_NOTICES.md, which comes with Vigil.</p>",
  '<p class="vh">Inspiration</p>',
  `<p>Thanks to ${link("eve-o-preview", "EVE-O Preview")} and ${link("eve-x-preview", "EVE-X-Preview")}, whose projects inspired Vigil's client previews. No code from either project is used in Vigil.</p>`,
  '<p class="vh">Game data</p>',
  `<p>Ship, system and map data comes from CCP's ${link("sde", "Static Data Export")} and EVE's public ${link("esi", "ESI service")}. It is used under the ${link("dla", "Developer License Agreement")}. See the Fenris Creations notice.</p>`,
  '<p class="vh">Data and services Vigil uses</p>',
  `<p>${link("zkillboard", "zKillboard (zkillboard.com)")}. Kills, killboard stats and pilot danger ratings.</p>`,
  `<p>${link("eve-scout", "EVE-Scout (eve-scout.com)")}. Thera and Turnur connections.</p>`,
  `<p>${link("eveapex", "EVE Apex (eveapex.com)")}. Vigil's built-in list of known wormhole groups comes from its wormhole leaderboards, which are built from zKillboard data.</p>`,
  `<p>${link("rykki", "Rykki's Guide")} by Rykki Atruin, modified by Karr, updated by Nolak, maintained by Grubu. The wormhole site details in the PROBES tab, for the sites it covers.</p>`,
  `<p>${link("eveuni", "EVE University wiki")} by its contributors, via ${link("expo-catalog", "expo-catalog")} by grimmy0. Site details in the PROBES tab for known space and for wormhole sites not in Rykki's Guide. CC BY-SA 4.0, reorganised for Vigil, no ISK estimates. This data is not covered by the AGPL; its licence comes with Vigil (sites/LICENSE-DATA).</p>`,
  `<p>${link("anoikis", "anoik.is")}. Wormhole statics, effects and their strengths.</p>`,
  `<p>${link("wanderer", "Wanderer")} by Wanderer Industries (MIT licence). Wormhole statics and where each wormhole type can appear.</p>`,
  "<p>Vigil is not affiliated with or endorsed by any of these projects. Thanks to everyone who keeps them running.</p>",
  '<p class="vh">Voice clips</p>',
  `<p>The Artaius and Odette voice clips were made with ${link("elevenlabs", "ElevenLabs")} and are part of Vigil, under the same AGPL-3.0 licence as the code.</p>`,
  '<p class="vh">Font</p>',
  `<p>${link("barlow", "Barlow Semi Condensed")} by The Barlow Project Authors. SIL Open Font License 1.1; the full licence is in THIRD_PARTY_NOTICES.md.</p>`,
  '<p class="vh">Discord</p>',
  "<p>Discord and the Discord logo are trademarks of Discord Inc. Vigil is not affiliated with Discord.</p>",
  '<p class="vh">Other libraries</p>',
  `<p>Vigil is built with ${link("tauri", "Tauri")} and other open-source libraries. Their licences are listed in the licences file that comes with Vigil: <button type="button" class="link" data-licences>THIRD_PARTY_LICENSES.html</button>.</p>`,
].join("");
const FENRIS =
  "<p>© 2026 Fenris Creations (formerly CCP hf.). All rights reserved.</p>" +
  '<p>EVE Online® and Fenris Creations™ and all related logos and other elements are trademarks of Fenris Creations. "EVE", "EVE Online", "CCP", and all related logos and images are trademarks or registered trademarks of CCP hf., now Fenris Creations.</p>' +
  "<p>Vigil uses EVE Online game data under the Developer License Agreement of CCP hf. (Fenris Creations). Vigil is an independent, fan-made tool. It is not affiliated with, endorsed by or supported by Fenris Creations.</p>";

/** Vigil's Discord invite (config/links.json), or null: no row. */
/** The version of a downloaded update waiting to install (SETTINGS.md "Updates"); null: none. */
let updateReady: string | null = await invoke<string | null>("update_waiting").catch(() => null);
void listen<string | null>("vigil-update-ready", ({ payload }) => {
  updateReady = payload ?? null;
  draw();
});

let discord: string | null = null;
void invoke<string | null>("discord_invite").then((url) => {
  discord = url;
  draw();
});

function aboutHtml(): string {
  return [
    row("version", "Version", siteGuide ? `Site guide: ${esc(siteGuide)}` : "", `<span class="info">${esc(version)}</span>`),
    // A failed RESTART NOW keeps the row for its error (nothing waits any more).
    updateReady || notes.update
      ? row(
          "update",
          "Update",
          updateReady ? `<span class="ready">${esc(updateReady)} is ready. It installs when you quit Vigil.</span>` : "",
          updateReady ? button('data-act="restart-update"', "RESTART NOW") : "",
        )
      : "",
    row(
      "online_features",
      "Online features",
      "Looks up pilots, kills and Thera connections online, and checks for updates. Off: Vigil works only from your logs and copies, and nothing leaves your PC.",
      toggle('data-toggle="online_features"', settings.online_features),
    ),
    row("privacy", "Privacy", "What stays on your PC, what is sent where, and when", button('data-view="privacy"', views.has("privacy") ? "HIDE" : "VIEW")),
    views.has("privacy") ? `<div class="view privacy">${privacy}</div>` : "",
    row("guide", "Setup guide", "Installing, the settings and everyday use, on Vigil's website", `${link("guide", "vigil-eve.github.io/vigil/guide")}`),
    discord ? row("discord", "Discord", "Tips, updates, bug reports and ideas", `<button type="button" class="link" data-discord="1" title="Open in your browser">${esc(discord.replace("https://", ""))}</button>`) : "",
    row("licences", "Licences and acknowledgements", "Vigil and its voice clips AGPL-3.0 · adapted code MIT · site guide CC BY-SA 4.0 · data and services credited", button('data-view="licences"', views.has("licences") ? "HIDE" : "VIEW")),
    views.has("licences") ? `<div class="view">${LICENCES}</div>` : "",
    row("fenris", "Fenris Creations notice", "© Fenris Creations (formerly CCP hf.)", button('data-view="fenris"', views.has("fenris") ? "HIDE" : "VIEW")),
    views.has("fenris") ? `<div class="view">${FENRIS}</div>` : "",
  ].join("");
}

function ssoHtml(): string {
  const chars = tiles.map((t) => ({ name: t.character, id: t.character_id }));
  for (const [id, name] of Object.entries(settings.signed_in ?? {})) {
    if (!chars.some((c) => c.id === id)) chars.push({ name, id });
  }
  const rows: string[] = [];
  if (!sso.available) rows.push('<div class="foot">Sign-in is not set up in this build. Everything else works without it.</div>');
  else if (!chars.length) rows.push('<div class="foot">Log in a character in EVE first.</div>');
  if (sso.available) {
    for (const c of chars) {
      const signed = c.id !== null && c.id in (settings.signed_in ?? {});
      let right: string;
      if (signed) right = `<span class="okmsg">✓ SIGNED IN</span>${button(`data-act="sign-out" data-id="${esc(c.id)}"`, "SIGN OUT")}`;
      else if (sso.waiting_for === c.name) right = `<span class="info">Waiting for the browser…</span>${button('data-act="cancel"', "CANCEL")}`;
      else right = button(`data-act="sign-in" data-who="${esc(c.name)}"`, "SIGN IN", "", sso.waiting_for !== null);
      rows.push(row(`sso-${c.name}`, esc(c.name), "", right));
    }
  }
  if (sso.message) rows.push(`<div class="warnmsg">${esc(sso.message)}</div>`);
  rows.push('<div class="foot">Optional, per character: Vigil can see where a character is, set routes in EVE and read your contacts (blue).</div>');
  return rows.join("");
}

const BODY: Record<string, () => string> = {
  look: lookHtml,
  preview: previewHtml,
  chars: charsHtml,
  voice: voiceHtml,
  intel: intelHtml,
  local: localHtml,
  mapper: mapperHtml,
  websites: websitesHtml,
  fits: fitsHtml,
  files: filesHtml,
  about: aboutHtml,
  sso: ssoHtml,
};

// ---- drawing ----------------------------------------------------------------------------------

/** A slider is being dragged or a list is being typed in: no redraw under the pilot's hand. */
let busy = false;
/** Inside draw (a text box removed by a redraw is not the pilot leaving it). */
let drawing = false;
let lastKey = "";

function draw(force = false): void {
  document.body.classList.toggle("locked", settings.locked);
  applyLook(settings);
  if (busy && !force) return;
  const key = JSON.stringify([settings, sso, tiles.map((t) => [t.character, t.character_id]), folders, notes, [...views], adding, voiceInfo]);
  if (key === lastKey && !force) return;
  lastKey = key;
  const top = list.scrollTop;
  drawing = true;
  list.innerHTML = SECTIONS.map(([id, title]) => `<section id="s-${id}"><h2>${esc(title.toUpperCase())}</h2>${BODY[id]()}</section>`).join("");
  drawing = false;
  list.scrollTop = top;
  markNav();
  const input = list.querySelector<HTMLInputElement>("[data-input]");
  if (input) startTyping(input);
}

nav.innerHTML =
  SECTIONS.map(([id, title]) => `<a data-go="${id}">${esc(title)}</a>`).join("") + '<div class="navnote">Changes apply at once.</div>';
nav.addEventListener("click", (e) => {
  const id = (e.target as HTMLElement).closest<HTMLElement>("[data-go]")?.dataset.go;
  if (id) el(`s-${id}`).scrollIntoView({ block: "start" });
});
function markNav(): void {
  const top = list.getBoundingClientRect().top;
  let current = SECTIONS[0][0];
  for (const [id] of SECTIONS) {
    const s = document.getElementById(`s-${id}`);
    if (s && s.getBoundingClientRect().top - top <= 24) current = id;
  }
  if (list.scrollTop + list.clientHeight >= list.scrollHeight - 2) current = SECTIONS.at(-1)![0];
  for (const a of nav.querySelectorAll<HTMLElement>("[data-go]")) a.classList.toggle("on", a.dataset.go === current);
}
list.addEventListener("scroll", markNav);

// ---- controls ---------------------------------------------------------------------------------

/** Saves fields, keeping a copy here so the next redraw shows them at once. */
function set(fields: Partial<Settings>): void {
  Object.assign(settings, fields);
  patch(fields);
  draw();
}

// Sliders: the value shows while dragging; saved as it moves (throttled).
let pendingSlide: Partial<Settings> = {};
let slideTimer: number | undefined;
list.addEventListener("pointerdown", (e) => {
  if ((e.target as HTMLElement).matches("[data-slider]")) busy = true;
});
list.addEventListener("input", (e) => {
  const t = e.target as HTMLInputElement;
  // Tab letters: capitals, letters and digits only, at most 3, as they are typed.
  if (/^site-letters-/.test(t.dataset.input ?? "")) {
    const clean = cleanLetters(t.value);
    if (t.value !== clean) t.value = clean;
    return;
  }
  const key = t.dataset.slider as "tiles_opacity" | "travel_opacity" | "context_opacity" | "volume" | "preview_opacity" | "preview_zoom" | undefined;
  if (!key) return;
  // Zoom counts half steps (2 = Off, 20 = 10×); the others are percentages.
  const v = key === "preview_zoom" ? Number(t.value) / 2 : Number(t.value) / 100;
  list.querySelector<HTMLElement>(`[data-pct="${key}"]`)!.textContent = key === "preview_zoom" ? zoomLabel(v) : `${t.value}%`;
  settings[key] = v;
  // Other windows follow while dragging, at most every 100 ms.
  pendingSlide = { ...pendingSlide, [key]: v };
  slideTimer ??= window.setTimeout(() => {
    patch(pendingSlide);
    pendingSlide = {};
    slideTimer = undefined;
  }, 100);
});
list.addEventListener("change", (e) => {
  if ((e.target as HTMLElement).matches("[data-slider]")) {
    busy = false;
    draw();
  }
});
window.addEventListener("pointerup", () => {
  if (busy && !list.querySelector("[data-input]")) {
    busy = false;
    draw();
  }
});

list.addEventListener("click", (e) => {
  const t = e.target as HTMLElement;
  const b = t.closest<HTMLButtonElement>("button");
  if (!b || b.disabled) return;
  const d = b.dataset;
  if (d.discord) return void invoke("open_discord");
  if (d.link) return void invoke("open_credit", { name: d.link });
  if (d.licences !== undefined) return void invoke("open_licences");
  if (d.toggle) return set({ [d.toggle]: !settings[d.toggle as "no_flashing" | "hide_unless_front" | "preview_on"] });
  if (d.clip) {
    const key = d.side === "alts" ? "voice_alts" : "voice_main";
    return set({ [key]: { ...settings[key], [d.clip]: !clipOn(d.clip, d.side === "alts") } });
  }
  if (d.playVoice) return void invoke("voice_preview", { voice: d.playVoice, clip: null });
  if (d.playClip) return void invoke("voice_preview", { voice: settings.voice_name, clip: d.playClip });
  if (d.choice) {
    const v = d.choice === "fit_skills" || d.choice === "preview_size" ? Number(d.value) : d.value;
    set({ [d.choice]: v } as Partial<Settings>);
    // Another voice: its own list of clips.
    if (d.choice === "voice_name")
      void invoke<VoiceInfo>("voice_info").then((info) => {
        voiceInfo = info;
        draw();
      });
    return;
  }
  if (d.swatch) return void setWebsite(Number(d.swatch), { colour: d.value }).catch(() => {});
  if (d.main) return set({ main: d.main });
  if (d.tile) {
    const hidden = new Set(settings.hidden_tiles ?? []);
    if (hidden.has(d.tile)) hidden.delete(d.tile);
    else hidden.add(d.tile);
    return set({ hidden_tiles: [...hidden] });
  }
  if (d.del) {
    const key = d.del as ListKey;
    return set({ [key]: (settings[key] as string[]).filter((_, i) => i !== Number(d.i)) });
  }
  if (d.add) {
    adding = d.add;
    busy = false;
    return draw();
  }
  if (d.view) {
    if (views.has(d.view)) views.delete(d.view);
    else views.add(d.view);
    return draw();
  }
  if (d.dd === "intel_channels") {
    // The channels in the logs right now (new ones appear as EVE writes their logs).
    if (ddFor === d.dd) return closeDropdown();
    void invoke<string[]>("chat_channels")
      .catch(() => [])
      .then((list) => {
        channels = list;
        openDropdown(b, "intel_channels");
      });
    return;
  }
  if (d.dd) return openDropdown(b, d.dd);
  if (d.folder) return folderAction(d.folder as FolderView["which"], d.act!);
  switch (d.act) {
    case "reset-sizes":
      return set({ tile_scale: {} });
    case "reset-zoom":
      return set({ context_zoom: 1 });
    case "reset-previews":
      return set({ preview_pilots: {} });
    case "restart-update":
      // Vigil closes, installs and starts again; only an error comes back.
      delete notes.update;
      void invoke("restart_to_update")
        .catch((err) => (notes.update = { cls: "err", text: String(err) }))
        .finally(() => {
          void invoke<string | null>("update_waiting").then((v) => (updateReady = v ?? null)).finally(() => draw());
        });
      return;
    case "clear-sites":
      delete notes["clear-sites"];
      void invoke<number>("clear_websites")
        .then((n) => n && (notes["clear-sites"] = { cls: "okmsg", text: "Website sign-ins deleted." }))
        .catch((err) => (notes["clear-sites"] = { cls: "err", text: String(err) }))
        .finally(() => draw());
      return;
    case "clear-trips":
      void invoke<number>("clear_trips")
        .then((n) => n && (notes.clear = { cls: "okmsg", text: `${n} trip${n === 1 ? "" : "s"} deleted.` }))
        .catch((err) => (notes.clear = { cls: "err", text: String(err) }))
        .finally(() => draw());
      return;
    case "sign-in":
      invoke("sso_sign_in", { character: d.who }).catch(() => {});
      return;
    case "cancel":
      void invoke("sso_cancel");
      return;
    case "sign-out":
      void invoke("sso_sign_out", { characterId: d.id });
      return;
  }
});

// Dropdowns: a small menu under the button.
let ddFor: string | null = null;
function openDropdown(b: HTMLElement, id: string): void {
  if (ddFor === id) return closeDropdown();
  let options: [string, string][] = [];
  let current = "";
  if (id === "hotkey") {
    options = [...HOTKEYS, ["custom", "Your own keys…"]];
    if (!HOTKEYS.some(([v]) => v === settings.hotkey)) options.splice(HOTKEYS.length - 1, 0, [settings.hotkey, hotkeyLabel(settings.hotkey)]);
    current = settings.hotkey;
  } else if (id === "danger_zone") {
    options = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => [String(n), `${n} jump${n === 1 ? "" : "s"}`]);
    current = String(settings.danger_zone);
  } else if (id === "audio_device") {
    options = [["", "System default"], ...voiceInfo.devices.map((d): [string, string] => [d, d])];
    current = settings.audio_device ?? "";
  } else if (id === "intel_channels") {
    const chosen = new Set((settings.intel_channels ?? []).map((c) => c.toLowerCase()));
    options = channels.filter((c) => !chosen.has(c.toLowerCase())).map((c): [string, string] => [c, c]);
    if (!options.length) options = [["", channels.length ? "Every channel in your logs is picked" : "No chat logs in the last 30 days"]];
  }
  ddFor = id;
  ddMenu.innerHTML = options.map(([v, label]) => `<button type="button" data-pick="${esc(v)}" class="${v === current ? "on" : ""}">${esc(label)}</button>`).join("");
  ddMenu.hidden = false;
  const r = b.getBoundingClientRect();
  const p = el("panel").getBoundingClientRect();
  ddMenu.style.left = `${Math.max(4, Math.min(r.right - p.left - ddMenu.offsetWidth, p.width - ddMenu.offsetWidth - 4))}px`;
  const below = r.bottom - p.top + 2;
  ddMenu.style.top = `${below + ddMenu.offsetHeight > p.height ? r.top - p.top - ddMenu.offsetHeight - 2 : below}px`;
}
function closeDropdown(): void {
  ddFor = null;
  ddMenu.hidden = true;
}
ddMenu.addEventListener("click", (e) => {
  const v = (e.target as HTMLElement).closest<HTMLElement>("[data-pick]")?.dataset.pick;
  const id = ddFor;
  closeDropdown();
  if (v === undefined || !id) return;
  if (id === "hotkey") {
    delete notes.hotkey;
    if (v === "custom") {
      adding = "hotkey";
      return draw();
    }
    setHotkey(v);
  } else if (id === "danger_zone") set({ danger_zone: Number(v) });
  else if (id === "audio_device") set({ audio_device: v || null });
  else if (id === "intel_channels" && v) set({ intel_channels: [...(settings.intel_channels ?? []), v] });
});
window.addEventListener("mousedown", (e) => {
  if (!ddMenu.hidden && !(e.target as HTMLElement).closest("#dd-menu, [data-dd]")) closeDropdown();
});

/** Asks for a hotkey; a key another program holds is refused and the old one stays. */
function setHotkey(v: string): void {
  invoke("set_hotkey", { hotkey: v })
    .then(() => (settings.hotkey = v))
    .catch((err) => (notes.hotkey = { cls: "err", text: String(err) }))
    .finally(() => draw());
}

// Typing into a list: the window takes the keyboard only while the box is open.
let typing = false;
function startTyping(input: HTMLInputElement): void {
  busy = true;
  if (!typing) {
    typing = true;
    void win.setFocusable(true).then(() => win.setFocus()).then(() => input.focus());
  } else input.focus();
}
function stopTyping(): void {
  adding = null;
  busy = false;
  if (typing) {
    typing = false;
    void win.setFocusable(false);
    if (front) invoke("switch_to", { character: front }).catch(() => {});
  }
  draw(true);
}
list.addEventListener("keydown", (e) => {
  const input = (e.target as HTMLElement).closest<HTMLInputElement>("[data-input]");
  if (!input) return;
  if (input.dataset.input === "mapper_url") {
    if (e.key === "Escape") return stopTyping();
    if (e.key !== "Enter") return;
    const value = input.value.trim();
    if (value && !mapperOk(value)) {
      notes.mapper_url = { cls: "err", text: "The address must start with https://" };
      return draw(true);
    }
    delete notes.mapper_url;
    settings.mapper_url = value;
    patch({ mapper_url: value, ...(value ? {} : { mapper_open: false }) });
    return stopTyping();
  }
  const site = /^site-(url|letters)-(\d)$/.exec(input.dataset.input ?? "");
  if (site) {
    if (e.key === "Escape") return stopTyping();
    if (e.key !== "Enter") return;
    const key = input.dataset.input!;
    const index = Number(site[2]);
    const value = input.value.trim();
    if (site[1] === "url" && value && !siteHost(value)) {
      notes[key] = { cls: "err", text: BAD_ADDRESS };
      return draw(true);
    }
    delete notes[key];
    const fields = site[1] === "url" ? { url: value } : { letters: cleanLetters(value) };
    void setWebsite(index, fields).catch((err) => {
      notes[key] = { cls: "err", text: String(err) };
      draw(true);
    });
    return stopTyping();
  }
  if (input.dataset.input === "hotkey") {
    e.preventDefault();
    if (e.key === "Escape") return stopTyping();
    const keys = recordedHotkey(e);
    if (!keys) return;
    delete notes.hotkey;
    stopTyping();
    return setHotkey(keys);
  }
  if (e.key === "Escape") stopTyping();
  else if (e.key === "Enter") {
    const key = input.dataset.input as ListKey;
    const value = input.value.trim();
    input.value = "";
    const items = settings[key] as string[];
    if (value && !items.some((x) => x.toLowerCase() === value.toLowerCase())) {
      settings[key] = [...items, value] as never;
      patch({ [key]: settings[key] });
    }
    stopTyping();
  }
});
list.addEventListener("focusout", (e) => {
  if (!drawing && (e.target as HTMLElement).matches("[data-input]")) stopTyping();
});

// ---- folders ----------------------------------------------------------------------------------

async function loadFolders(): Promise<void> {
  folders = await invoke<FolderView[]>("folders").catch(() => folders);
  draw();
}

function folderAction(which: FolderView["which"], act: string): void {
  const id = `folder-${which}`;
  delete notes[id];
  if (act === "default") void invoke("folder_default", { which }).then(loadFolders);
  if (act === "change") {
    invoke<boolean>("pick_folder", { which })
      .catch((err) => void (notes[id] = { cls: "err", text: String(err) }))
      .finally(() => void loadFolders());
  }
}

// ---- events -----------------------------------------------------------------------------------

void listen<Settings>("vigil-settings", ({ payload }) => {
  const foldersChanged = payload.logs_dir !== settings.logs_dir || payload.trips_dir !== settings.trips_dir || payload.exports_dir !== settings.exports_dir;
  settings = payload;
  if (foldersChanged) void loadFolders();
  draw();
});
void listen<SsoView>("vigil-sso", ({ payload }) => {
  sso = payload;
  draw();
});
void listen<Update>("vigil-update", ({ payload }) => {
  shell.stepAside(payload.step_aside);
  tiles = payload.tiles;
  front = payload.front;
  draw();
});

void loadFolders();
draw();
