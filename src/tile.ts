// One character tile: built once, then updated in place 4 times a second.

import { ICON, LIGHT } from "./icons";
import { gaugeSvg } from "./mark";
import { MAX_SIZE, TILE_H, radius, smallestSize, tileWidth, unit, type Side } from "./preview";
import { rowHtml, tabRow, type SiteTab } from "./sitetabs";
import type { UpdateWord } from "./updateword";
import { threatTag } from "./tiletags";
import type { ActivityState, Colour, FitStats, Layout, Presence, ThreatLevel, TileState } from "./types";

const CORE: Record<Colour, string> = { green: "#4fd08a", orange: "#f39a2b", red: "#ff5d50" };
const MIN_SCALE = 0.6;
const MAX_SCALE = 2;

export interface TileModel {
  state: TileState;
  main: boolean;
  /** This character's client is the window in front. */
  front: boolean;
  /** A click brings this character's client to the front. */
  switchable: boolean;
  locked: boolean;
  layout: Layout;
  voice: boolean;
  /** The travel window is open (its button is lit). */
  travelOpen: boolean;
  /** The context window is open (its button is lit). */
  contextOpen: boolean;
  /** The settings window is open (its button is lit). */
  settingsOpen: boolean;
  /** A Mapper URL is set: the main tile's tab row starts with the External Mapper's MAP tab. */
  mapperSet: boolean;
  /** The External Mapper window is open (the MAP tab is lit). */
  mapperOpen: boolean;
  /** The External Websites tabs on top of the main tile (EXTERNAL_WEBSITES.md), after MAP, in order. */
  websites: SiteTab[];
  scale: number;
  /** What ESI says about this character (signed in only). */
  presence?: Presence;
  /** The threat level of the system the character is in. */
  threat?: ThreatLevel;
  /** The nearest intel report about this character (milestone 6): jumps away, and the hover. */
  intel?: { jumps: number; title: string };
  /** The character's copied fit, worked out; null: none in memory ("UPDATE FIT");
   *  undefined: not a character (no warning). */
  fit?: FitStats | null;
  /** The UPDATE READY word and the power button's dot (main tile only; null: none). */
  update?: UpdateWord | null;
  /** The live picture of this character's client docked to the tile (CLIENT_PREVIEW.md); null
   *  or missing: none. Windows draws the picture inside the frame drawn here. */
  preview?: TilePreview | null;
}

/** Where this tile's client preview goes: the side, the share of the tile's width (top and
 *  bottom), and the client's width / height. */
export interface TilePreview {
  side: Side;
  size: number;
  aspect: number;
}

export interface TileHandlers {
  makeMain(name: string): void;
  /** The gear: opens or closes the Settings window. */
  gear(): void;
  /** YES in the corner power button's "Quit Vigil?". */
  quit(): void;
  /** Something that takes clicks appeared or went (the quit question): report the areas again. */
  hitAreasChanged(): void;
  layout(): void;
  travel(): void;
  context(): void;
  /** The External Mapper's MAP tab, first on top of the main tile (main tile only). */
  mapper(): void;
  /** An External Websites tab (main tile only): website 0-3. */
  website(index: number): void;
  lock(): void;
  sound(): void;
  /** A fit word (UPDATE FIT, FIT UPDATED) has just come up on this tile. */
  fitWord(name: string, word: string): void;
  /** `done` is true when the pointer is released (save then). */
  scale(name: string, scale: number, done: boolean): void;
  /** The pointer moved while pressed on an unlocked tile; `press` is the mousedown. */
  drag(name: string, press: MouseEvent): void;
  /** A still click on the tile: bring the client to the front. */
  select(name: string): void;
  /** The pointer came onto (or left) this tile's client preview. */
  previewHover(name: string, on: boolean): void;
  /** Unlocked: an arrow moved this pilot's preview to another side of the tile. */
  previewSide(name: string, side: Side): void;
  /** Unlocked: the preview's corner grip resized it; `done` when the pointer is released. */
  previewSize(name: string, size: number, done: boolean): void;
}

/** The unlocked arrows' chevrons, pointing to their side. */
const CHEVRON: Record<Side, string> = {
  top: "M3 7.5 6 4.5 9 7.5",
  bottom: "M3 4.5 6 7.5 9 4.5",
  left: "M7.5 3 4.5 6 7.5 9",
  right: "M4.5 3 7.5 6 4.5 9",
};
const chevron = (side: Side) =>
  `<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${CHEVRON[side]}"/></svg>`;
/** The SWITCH chip's cyan arrow. */
const SWITCH_ICON =
  '<svg width="9" height="9" viewBox="0 0 10 10" fill="none" stroke="#3fc6d8" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 8 8 2M4 2h4v4"/></svg>';

const n = (v: number) => Math.round(v).toLocaleString("en-US");

/** The gauge's hover text during a fight: rates, damage taken, HP left, time to break. */
export function combatTip(s: TileState, f: FitStats | null): string {
  const c = s.combat;
  if (!c) return "";
  const lines = [
    `IN FIGHT (last 10 s): ${n(c.dps_in)} DPS in · ${n(c.dps_out)} DPS out · ${n(c.reps_in)} HP/s remote reps`,
    `Taken this fight: ${n(c.taken)}`,
  ];
  if (c.neut_in >= 0.5) {
    // With local reps the capacitor gets its own line below (the model's).
    const cap = f && f.capacitor > 0 && !c.self_rep ? ` · cap empty ~${Math.max(1, Math.round(f.capacitor / c.neut_in))} s from full` : "";
    lines.push(`Neuted ${n(c.neut_in)} GJ/s${cap}`);
  }
  if (c.regen) lines.push(`Shield regen ${n(c.regen.now)} HP/s now (peak ${n(c.regen.peak)})`);
  const own = c.self_rep;
  if (own) {
    lines.push(`Own reps: ${repsText(own.reps)}`);
    const cap = `Cap ${Math.round(own.cap * 100)}%`;
    lines.push(own.cap_empty_in != null ? `${cap} · empty in ~${Math.max(1, Math.round(own.cap_empty_in))} s at this rate` : `${cap} · stable at this rate`);
    for (const ch of own.charges) {
      const state = ch.reloading != null ? `reloading, ${Math.max(1, Math.round(ch.reloading))} s` : `${ch.loaded} cycles loaded`;
      lines.push(`${ch.module}: ${state}, ${ch.cargo} in cargo${ch.assumed ? ` (assumed: a full load of ${ch.charge})` : ""}`);
    }
  }
  if (c.hp) {
    lines.push(`Left (estimate): shield ${n(c.hp[0])} · armor ${n(c.hp[1])} · hull ${n(c.hp[2])}`);
    lines.push(c.breaks_in != null ? `Breaks in ~${Math.max(1, Math.round(c.breaks_in))} s at this rate` : "Holds at this rate");
    lines.push(estimateNote(f));
  }
  return lines.join("\n");
}

/** "shield 33 · armor 86 HP/s", leaving out a layer with no rep. */
function repsText(r: [number, number]): string {
  const parts = [r[0] > 0 ? `shield ${n(r[0])}` : "", r[1] > 0 ? `armor ${n(r[1])}` : ""].filter(Boolean);
  return parts.length ? `${parts.join(" · ")} HP/s` : "none running now";
}

/** What the HP estimate assumes, for the fit the tile has. */
export function estimateNote(f: FitStats | null): string {
  if (f?.tank && f.tank.reps.length) return "Estimate: your reps are assumed running from the first hit, shield regen on EVE's curve; heat, implants and boosters not counted.";
  if (f && !f.tank) return "Worst case: your own reps and shield regen are not counted. Copy the fit again to count them.";
  return "Estimate: shield regen on EVE's curve, no local reps in this fit; heat, implants and boosters not counted.";
}

/** The gauge's hover text: the fit's numbers, or how to give it one. */
export function fitTip(f: FitStats | null): string {
  if (!f) return "No fit in memory for this ship: copy its fit in EVE (fitting window, Copy to clipboard).";
  return (
    `${f.ship}: shield ${n(f.shield)} · armor ${n(f.armor)} · hull ${n(f.hull)} HP\n` +
    `EHP ${n(f.ehp)} (shield ${n(f.shield_ehp)} · armor ${n(f.armor_ehp)} · hull ${n(f.hull_ehp)}), even damage\n` +
    ownRepsLine(f) +
    regenLine(f) +
    `Estimate at full health: all skills ${["0", "I", "II", "III", "IV", "V"][f.skills] ?? f.skills}, no implants, boosters or fleet bonuses (EVEShipFit)`
  );
}

/** The fit's own reps with all of them running, when it has any. */
function ownRepsLine(f: FitStats): string {
  const reps = f.tank?.reps ?? [];
  if (!reps.length) return "";
  const r: [number, number] = [0, 0];
  for (const m of reps) r[Math.min(1, m.layer)] += m.amount / m.cycle;
  return `Own reps: ${repsText(r)}, assumed running from the first hit\n`;
}

/** The fit's peak passive shield regen, when its tank is known. */
function regenLine(f: FitStats): string {
  const time = f.tank?.shield_recharge ?? 0;
  if (!(time > 0) || !(f.shield > 0)) return "";
  return `Shield regen: peak ${n((2.5 * f.shield) / time)} HP/s (at 25% shield), from the first hit\n`;
}

/** How long a fit word shows (as the logs' words), and how often UPDATE FIT comes back. */
const FIT_WORD_MS = 4000;
const FIT_NAG_MS = 60_000;

/** A press that moves further than this drags (the overlay, or the tile when "anywhere"). */
const DRAG_PX = 4;

/** The status line: what is happening to the ship, or CLEAR. */
export function statusText(s: TileState): string {
  const parts: string[] = [];
  if (s.colour === "red") parts.push("UNDER FIRE");
  if (s.tackle) parts.push(s.tackle);
  if (s.lights.ecm) parts.push("JAMMED");
  if (s.lights.neut) parts.push("NEUTED");
  if (s.lights.bubble) parts.push("BUBBLED");
  const c = s.combat;
  if (c && c.dps_in >= 1) parts.push(`${n(c.dps_in)} DPS IN`);
  if (c?.breaks_in != null && c.breaks_in < 60) parts.push(`BREAKS ~${Math.max(1, Math.round(c.breaks_in))} s`);
  for (const a of s.activity ?? []) parts.push(activityText(a));
  return parts.length ? parts.join(" · ") : "CLEAR";
}

/** One activity's words on the status line. */
function activityText(a: ActivityState): string {
  const v = a.value ?? 0;
  switch (a.kind) {
    case "shooting": return `SHOOTING ${n(v)} DPS OUT`;
    case "repping": return `REPPING ${n(v)} HP/S`;
    case "repped": return "REPPED";
    case "cap_chain": return `CAP CHAIN ${n(v)} GJ/S`;
    case "boosting": return a.value ? `BOOSTING ${n(v)} PILOT${v === 1 ? "" : "S"}` : "BOOSTING";
    case "drones": return "DRONES ENGAGED";
    case "mining": return "MINING";
    case "huffing": return "HUFFING";
    case "depleted": return "DEPLETED";
    case "reloading": return `RELOADING ${n(v)} S`;
    case "autopilot": return "AUTOPILOT";
  }
}

export class TileView {
  readonly el: HTMLDivElement;
  private readonly q: <T extends Element>(sel: string) => T;
  private lastGauge = "";
  /** The fit last seen (its copy time; null: none), to tell when it changes. */
  private fitAt: number | null | undefined = undefined;
  /** The fit word being shown and until when (ms). */
  private fitShown: { word: string; sub: string | null; until: number } | null = null;
  private lastPower: string | null = null;
  /** When UPDATE FIT is next shown again, while there is still no fit. */
  private fitNag = 0;
  /** Starts as no valid key, so the first update always shows or hides the controls (an
   *  alt's key is "", and its empty controls box would otherwise keep its space). */
  private lastControls: string | null = null;
  private scale = 1;
  /** The tab row drawn, MAP and websites (redrawn only when it changes, so a hover is not lost). */
  private lastTabs = "";
  /** The client preview's frame (a real button: a click switches to the client). */
  readonly preview: HTMLButtonElement;
  /** The side the preview is docked on; null while there is none. */
  side: Side | null = null;
  private lastPreview = "";
  /** The preview's size as last drawn (for the corner grip). */
  private previewSize = 1;

  constructor(
    readonly name: string,
    private readonly on: TileHandlers,
  ) {
    const el = document.createElement("div");
    el.className = "tile";
    el.innerHTML = `
      <div class="accent"></div>
      <span class="gauge"></span>
      <div class="text">
        <div class="who"><span class="role"></span><span class="name"></span><span class="intel-tag" hidden></span><span class="threat"></span></div>
        <div class="line2"></div>
        <div class="status"></div>
      </div>
      <div class="move"><div class="move-word"></div><div class="move-sub"></div></div>
      <div class="lights"></div>
      <div class="controls"></div>
      <span class="grip" title="Drag to resize this tile">${ICON.grip}</span>
      <div class="site-tabs"></div>
      <button type="button" class="quit" title="Quit Vigil" aria-label="Quit Vigil">${ICON.power}</button>
      <div class="quit-ask" hidden>Quit Vigil?<button type="button" class="yes">YES</button><button type="button" class="no">NO</button></div>
      <button type="button" class="preview" hidden><span class="pv-switch" aria-hidden="true">${SWITCH_ICON}SWITCH</span></button>
      ${(["top", "bottom", "left", "right"] as Side[]).map((s) => `<button type="button" class="pv-arrow" data-side="${s}" hidden title="Move this pilot's preview here" aria-label="Move this pilot's preview to the ${s}">${chevron(s)}</button>`).join("")}
      <span class="pv-grip" hidden title="Drag to resize this pilot's preview">${ICON.grip}</span>`;
    this.el = el;
    this.q = <T extends Element>(sel: string) => el.querySelector(sel) as T;
    this.q<HTMLElement>(".name").textContent = name;
    this.preview = this.q<HTMLButtonElement>(".preview");
    const label = `Switch to ${name}`;
    this.preview.title = label;
    this.preview.setAttribute("aria-label", label);
    // A click on the preview: that client comes to the front (focus change only).
    this.preview.addEventListener("click", () => this.on.select(name));
    this.preview.addEventListener("mouseenter", () => this.on.previewHover(name, true));
    this.preview.addEventListener("mouseleave", () => this.on.previewHover(name, false));
    for (const b of el.querySelectorAll<HTMLElement>(".pv-arrow")) {
      b.addEventListener("click", () => this.on.previewSide(name, b.dataset.side as Side));
    }
    this.wirePreviewGrip();

    // Changing the main only while unlocked: when locked, a click on "ALT" is a plain tile
    // click (bring the client to the front), so the main never changes by accident.
    this.q<HTMLElement>(".role").addEventListener("click", () => {
      if (!el.classList.contains("main") && el.classList.contains("unlocked")) this.on.makeMain(name);
    });
    // A still click switches to the client; moving more than a few pixels while unlocked
    // drags the overlay instead.
    el.addEventListener("mousedown", (e) => {
      const target = e.target as Element;
      if (e.button !== 0 || target.closest("button, .grip, .pv-grip, .quit-ask")) return;
      if (target.closest(".role") && el.classList.contains("unlocked")) return;
      const x = e.screenX;
      const y = e.screenY;
      const stop = () => {
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", up);
      };
      const move = (m: MouseEvent) => {
        if (el.classList.contains("unlocked") && Math.hypot(m.screenX - x, m.screenY - y) > DRAG_PX) {
          stop();
          this.on.drag(name, e);
        }
      };
      const up = () => {
        stop();
        if (el.classList.contains("client")) this.on.select(name);
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", up);
    });
    this.wireGrip();
    // One row of tabs on top: MAP opens or closes the External Mapper, the others their website.
    this.q<HTMLElement>(".site-tabs").addEventListener("click", (e) => {
      const tab = (e.target as Element).closest<HTMLElement>(".site-tab");
      if (!tab) return;
      if (tab.dataset.map) this.on.mapper();
      else this.on.website(Number(tab.dataset.site));
    });
    this.wireQuit();
  }

  /** The corner power button asks "Quit Vigil? YES NO" beside it; NO or a click anywhere
   *  else on the overlay cancels. */
  private wireQuit(): void {
    const ask = this.q<HTMLElement>(".quit-ask");
    const show = (open: boolean) => {
      if (ask.hidden === !open) return;
      ask.hidden = !open;
      this.on.hitAreasChanged();
    };
    this.q<HTMLElement>(".quit").addEventListener("click", () => show(ask.hasAttribute("hidden")));
    this.q<HTMLElement>(".quit-ask .yes").addEventListener("click", () => this.on.quit());
    this.q<HTMLElement>(".quit-ask .no").addEventListener("click", () => show(false));
    document.addEventListener("mousedown", (e) => {
      if (!(e.target as Element).closest(".quit, .quit-ask")) show(false);
    });
  }

  update(m: TileModel): void {
    const { state: s, main } = m;
    const el = this.el;
    el.classList.toggle("main", main);
    el.classList.toggle("front", m.front);
    el.classList.toggle("client", m.switchable);
    el.title = m.switchable && !m.front ? "Click to bring this client to the front" : "";
    el.classList.toggle("unlocked", !m.locked);
    el.classList.toggle("orange", s.colour === "orange");
    el.classList.toggle("red", s.colour === "red");
    const tabs = m.main ? rowHtml(tabRow(m.mapperSet, m.mapperOpen, m.websites)) : "";
    if (tabs !== this.lastTabs) {
      this.lastTabs = tabs;
      this.q<HTMLElement>(".site-tabs").innerHTML = tabs;
    }
    // Docked dims the tile (signed-in characters: ESI knows; the logs only see docking start).
    const p = m.presence;
    el.classList.toggle("docked", !!p?.docked);
    const t = this.q<HTMLElement>(".threat");
    const level = threatTag(m.threat, !!m.intel);
    if (t.dataset.level !== level) {
      t.dataset.level = level;
      // QUIET reads "SYSTEM" over "QUIET" (owner, 2026-12-14).
      t.innerHTML = level === "quiet" ? "SYSTEM<br><span class=\"q\">QUIET</span>" : level.toUpperCase();
      t.title = level ? "Threat level here (zKillboard, last 2 h; Local)" : "";
    }
    // Intel: "INTEL 2J" (amber), red at 0-1 jump ("INTEL IN SYS" at 0). The colour stays.
    const it = this.q<HTMLElement>(".intel-tag");
    const word = m.intel ? (m.intel.jumps === 0 ? "INTEL IN SYS" : `INTEL ${m.intel.jumps}J`) : "";
    if (it.textContent !== word) it.textContent = word;
    it.hidden = !m.intel;
    it.classList.toggle("near", !!m.intel && m.intel.jumps <= 1);
    it.title = m.intel?.title ?? "";
    if (m.scale !== this.scale) {
      this.scale = m.scale;
      el.style.zoom = String(m.scale);
    }

    // The arcs drain during a fight when the fit is known, and refill after it with the ship's
    // own reps (crates/rules/src/selfrep.rs).
    const left = s.hp ?? s.combat?.hp;
    const f = m.fit;
    const frac: [number, number, number] =
      left && f ? [left[0] / (f.shield || 1), left[1] / (f.armor || 1), left[2] / (f.hull || 1)] : [1, 1, 1];
    // No fit in memory: dim arcs (full ones would look like "not hit").
    const known = f !== null;
    const gauge = `${CORE[s.colour]}|${frac.map((v) => v.toFixed(3)).join(",")}|${known}`;
    if (gauge !== this.lastGauge) {
      this.lastGauge = gauge;
      this.q<HTMLElement>(".gauge").innerHTML = gaugeSvg(CORE[s.colour], frac, known);
    }

    const role = this.q<HTMLElement>(".role");
    role.textContent = main ? "MAIN" : "ALT";
    role.title = main ? "" : m.locked ? "Unlock the tiles to change the main character" : "Make this the main character";
    // The second line shows the ship type (ESI when signed in, else the logs, else the copied
    // fit); while it is not known, where the character is.
    const ship = p?.ship ?? s.ship ?? m.fit?.ship ?? null;
    const line2 = this.q<HTMLElement>(".line2");
    line2.textContent = ship ? ship.toUpperCase() : (s.system ?? "—");
    const where = ship && s.system ? s.system : "";
    const docked = p?.docked ? `Docked in ${p.place ?? "a station"}` : "";
    line2.title = [docked, where].filter(Boolean).join("\n");
    const tip = m.fit === undefined ? "" : [combatTip(s, m.fit), fitTip(m.fit)].filter(Boolean).join("\n\n");
    const g = this.q<HTMLElement>(".gauge");
    if (g.title !== tip) g.title = tip;
    this.q<HTMLElement>(".status").textContent = statusText(s);

    // The large word: the logs' word first (JUMPED, DECLOAKED...), else the fit's, else UPDATE
    // READY (main tile only, when nothing else shows).
    const big = s.word ?? this.fitWord(m.fit, p?.ship ?? s.ship) ?? (main && m.update ? m.update.word(Date.now()) : null);
    el.classList.toggle("moving", big !== null);
    el.classList.toggle("fitword", s.word === null && big?.[0] === "UPDATE FIT");
    el.classList.toggle("updateword", s.word === null && big?.[0] === "UPDATE READY");
    this.updatePower(main ? (m.update?.waiting ?? null) : null);
    if (big) {
      const word = this.q<HTMLElement>(".move-word");
      if (word.textContent !== big[0]) {
        word.textContent = big[0];
        // Smaller when it does not fit the tile (an alt tile is narrower than the main's).
        word.classList.remove("long");
        word.classList.toggle("long", big[0].length > 10 || word.scrollWidth > word.clientWidth);
      }
      this.q<HTMLElement>(".move-sub").textContent = big[1] ?? "";
    }

    const l = s.lights;
    const lights = [LIGHT.scram(l.scram ? "on" : ""), LIGHT.ecm(l.ecm ? "on" : ""), LIGHT.neut(l.neut ? "on" : ""), LIGHT.bubble(l.bubble ? "on" : "")].join("");
    const box = this.q<HTMLElement>(".lights");
    if (box.innerHTML !== lights) box.innerHTML = lights;

    this.updateControls(m);
    this.updatePreview(m);
  }

  /** The client preview docked to the tile (CLIENT_PREVIEW.md), and the main tile's controls on
   *  the unit's outside edges: the tab row (MAP, then the websites) from the unit's top-left, the
   *  power button on its top-right corner. */
  private updatePreview(m: TileModel): void {
    const pv = m.preview ?? null;
    const key = JSON.stringify([pv, m.main, m.locked]);
    if (key === this.lastPreview) return;
    this.lastPreview = key;
    const el = this.el;
    const sites = this.q<HTMLElement>(".site-tabs");
    const quit = this.q<HTMLElement>(".quit");
    const ask = this.q<HTMLElement>(".quit-ask");
    const arrows = [...el.querySelectorAll<HTMLElement>(".pv-arrow")];
    const grip = this.q<HTMLElement>(".pv-grip");
    el.classList.toggle("has-preview", !!pv);
    if (!pv) {
      // No preview: the tile exactly as without the feature.
      this.side = null;
      this.preview.hidden = true;
      for (const a of arrows) a.hidden = true;
      grip.hidden = true;
      for (const v of ["--pv-t", "--pv-r", "--pv-b", "--pv-l"]) el.style.removeProperty(v);
      el.style.borderRadius = "";
      sites.style.transform = quit.style.transform = ask.style.transform = "";
      return;
    }
    const w = tileWidth(m.main);
    const u = unit(pv.side, w, TILE_H, pv.size, pv.aspect);
    this.side = pv.side;
    this.previewSize = pv.size;
    el.style.setProperty("--pv-t", `${u.room.top}px`);
    el.style.setProperty("--pv-r", `${u.room.right}px`);
    el.style.setProperty("--pv-b", `${u.room.bottom}px`);
    el.style.setProperty("--pv-l", `${u.room.left}px`);
    el.style.borderRadius = radius(u.square.tile);
    // Children are placed from the tile's padding box, 1 px inside its outer corner.
    const p = this.preview;
    p.hidden = false;
    p.dataset.side = pv.side;
    Object.assign(p.style, { left: `${u.frame.x - 1}px`, top: `${u.frame.y - 1}px`, width: `${u.frame.w}px`, height: `${u.frame.h}px`, borderRadius: radius(u.square.preview) });
    sites.style.transform = u.sites.x || u.sites.y ? `translate(${u.sites.x}px, ${u.sites.y}px)` : "";
    const power = u.power.x !== w || u.power.y ? `translate(${u.power.x - w}px, ${u.power.y}px)` : "";
    quit.style.transform = ask.style.transform = power;
    for (const a of arrows) a.hidden = m.locked || !u.free.includes(a.dataset.side as Side);
    // The corner grip: top and bottom only (left and right always take the tile's height), at
    // the preview's outer left corner.
    const sized = pv.side === "top" || pv.side === "bottom";
    grip.hidden = m.locked || !sized;
    if (sized) {
      const y = pv.side === "top" ? u.frame.y - 1 - 8 : u.frame.y + u.frame.h - 1 - 2;
      Object.assign(grip.style, { left: `${u.frame.x - 1 - 8}px`, top: `${y}px` });
      grip.dataset.side = pv.side;
    }
  }

  /** The preview's corner grip: drag outwards to grow this pilot's preview, inwards to shrink it
   *  (it stays centred on the tile). The main's preview on top stops at 75%, so the tab row
   *  clears the power button (preview.ts smallestSize). */
  private wirePreviewGrip(): void {
    const grip = this.q<HTMLElement>(".pv-grip");
    let startX = 0;
    let startSize = 1;
    let dragging = false;
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dragging = true;
      startX = e.screenX;
      startSize = this.previewSize;
      grip.setPointerCapture(e.pointerId);
    });
    const sizeAt = (e: PointerEvent) => {
      const main = this.el.classList.contains("main");
      const w = tileWidth(main) * this.scale;
      // The grip is on the left: moving left grows; the preview grows on both sides.
      const s = startSize - (2 * (e.screenX - startX)) / w;
      return Math.round(Math.min(MAX_SIZE, Math.max(smallestSize(this.side ?? "top", main), s)) * 20) / 20;
    };
    grip.addEventListener("pointermove", (e) => {
      if (dragging) this.on.previewSize(this.name, sizeAt(e), false);
    });
    grip.addEventListener("pointerup", (e) => {
      if (!dragging) return;
      dragging = false;
      this.on.previewSize(this.name, sizeAt(e), true);
    });
  }

  /** UPDATE FIT when a character has no fit in memory (at start, or the logs show another
   *  ship), again every minute while that lasts; FIT UPDATED when a copied fit arrives. */
  private fitWord(fit: FitStats | null | undefined, ship: string | null): [string, string | null] | null {
    const now = Date.now();
    if (fit === undefined) return null;
    const at = fit ? fit.at : null;
    if (at !== this.fitAt) {
      const first = this.fitAt === undefined;
      this.fitAt = at;
      if (fit && !first) {
        this.fitShown = { word: "FIT UPDATED", sub: fit.ship, until: now + FIT_WORD_MS };
        this.on.fitWord(this.name, "FIT UPDATED");
      }
      else if (!fit) this.fitNag = now;
      else this.fitShown = null;
    }
    if (!fit && now >= this.fitNag) {
      this.fitShown = { word: "UPDATE FIT", sub: ship ? `copy the ${ship} fit` : "copy your ship's fit", until: now + FIT_WORD_MS };
      this.on.fitWord(this.name, "UPDATE FIT");
      this.fitNag = now + FIT_NAG_MS;
    }
    if (this.fitShown && now < this.fitShown.until) return [this.fitShown.word, this.fitShown.sub];
    this.fitShown = null;
    return null;
  }

  private updateControls(m: TileModel): void {
    const box = this.q<HTMLElement>(".controls");
    const key = m.main ? `${m.layout}|${m.locked}|${m.voice}|${m.travelOpen}|${m.contextOpen}|${m.settingsOpen}` : "";
    if (key === this.lastControls) return;
    this.lastControls = key;
    box.style.display = m.main ? "" : "none";
    if (!m.main) {
      box.replaceChildren();
      return;
    }
    const button = (label: string, icon: string, action: (() => void) | null, cls = "") => {
      const b = document.createElement("button");
      b.type = "button";
      b.title = label;
      b.setAttribute("aria-label", label);
      b.innerHTML = icon;
      if (cls) b.className = cls;
      if (action) b.addEventListener("click", action);
      return b;
    };
    const LAYOUT = {
      row: ["horizontal", ICON.layoutRow],
      column: ["vertical", ICON.layoutColumn],
      free: ["anywhere", ICON.layoutFree],
    } as const;
    const [layoutName, layoutIcon] = LAYOUT[m.layout] ?? LAYOUT.row;
    box.replaceChildren(
      button(m.settingsOpen ? "Close the settings window" : "Open the settings window", ICON.gear, () => this.on.gear(), m.settingsOpen ? "gear lit" : "gear"),
      button(`Layout: ${layoutName} (click to change)`, layoutIcon, () => this.on.layout()),
      button(m.travelOpen ? "Close the travel window" : "Open the travel window", ICON.travel, () => this.on.travel(), m.travelOpen ? "lit" : ""),
      button(m.contextOpen ? "Close the context window" : "Open the context window", ICON.context, () => this.on.context(), m.contextOpen ? "lit" : ""),
      button(m.locked ? "Unlock position and size" : "Lock position and size", m.locked ? ICON.locked : ICON.unlocked, () => this.on.lock(), m.locked ? "amber" : ""),
      button(m.voice ? "Voice notices on (click to turn off)" : "Voice notices off (click to turn on)", m.voice ? ICON.soundOn : ICON.soundOff, () => this.on.sound(), m.voice ? "" : "amber"),
    );
  }

  /** While an update waits: a green dot on the power button, and the version in its tooltip. */
  private updatePower(version: string | null): void {
    if (version === this.lastPower) return;
    this.lastPower = version;
    const b = this.q<HTMLElement>(".quit");
    const label = version ? `Quit Vigil · installs ${version}` : "Quit Vigil";
    b.title = label;
    b.setAttribute("aria-label", label);
    b.classList.toggle("waiting", version !== null);
  }

  /** The resize grip: drag right/down to grow this tile, left/up to shrink it. */
  private wireGrip(): void {
    const grip = this.q<HTMLElement>(".grip");
    let startX = 0;
    let startScale = 1;
    let dragging = false;
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dragging = true;
      startX = e.screenX;
      startScale = this.scale;
      grip.setPointerCapture(e.pointerId);
    });
    const scaleAt = (e: PointerEvent) => {
      const base = this.el.classList.contains("main") ? 320 : 260;
      const s = startScale * (1 + (e.screenX - startX) / (base * startScale));
      return Math.round(Math.min(MAX_SCALE, Math.max(MIN_SCALE, s)) * 100) / 100;
    };
    grip.addEventListener("pointermove", (e) => {
      if (dragging) this.on.scale(this.name, scaleAt(e), false);
    });
    grip.addEventListener("pointerup", (e) => {
      if (!dragging) return;
      dragging = false;
      this.on.scale(this.name, scaleAt(e), true);
    });
  }
}
