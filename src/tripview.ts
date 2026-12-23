// Trip report text shared by the trip log window and the exported file (milestone 5 steps 2-4):
// the report's types, time formats, the timeline's rows and cards, and the map's spaces and marks.

import { secColour, secText } from "./kspace";
import type { Mark } from "./mapdraw";
import type { SystemInfo, Visit } from "./types";

export interface Summary {
  id: string;
  start: number;
  end: number;
  jumps: number;
  systems: number;
  characters: string[];
  kills: number;
  fights: number;
  current: boolean;
}

export type Ev = { event: string; at: number } & Record<string, unknown>;
export interface Stay {
  arrive: Ev;
  until: number | null;
  events: Ev[];
}
export type Row = ({ row: "stay" } & Stay) | ({ row: "route" } & Ev);
export interface Report {
  summary: Summary;
  rows: Row[];
  /** Each character's moves, oldest first. */
  paths: Record<string, Visit[]>;
  /** Every system visited. */
  systems: Record<string, SystemInfo>;
}

export const COLOURS = ["#4fd08a", "#6fb7ff", "#f5d76e", "#c98bff", "#ff8f6b", "#5fd3d0"];
export const esc = (s: unknown) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
export const pad = (n: number) => String(n).padStart(2, "0");
/** EVE time (UTC). */
export const hm = (ms: number) => {
  const d = new Date(ms);
  return `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
};
export const day = (ms: number) => {
  const d = new Date(ms);
  return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}`;
};
export const local = (ms: number) => `Your time: ${new Date(ms).toLocaleString()}`;
export const span = (ms: number) => {
  const m = Math.max(0, Math.round(ms / 60_000));
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${pad(m % 60)}`;
};
export const plural = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;

/** How a report is shown: in the app, or in an exported file. */
export interface Look {
  /** An exported file: every stay is a closed <details> with its card, no hover times. */
  export: boolean;
  /** Whether a stay's card is open (the app). */
  isOpen: (key: string) => boolean;
  /** The link to a kill on zKillboard, with its " · " in front; "" for none. */
  killLink: (id: unknown) => string;
}

/** The hover text of a time in the app: the pilot's own time. */
const tipOf = (look: Look, ms: number) => (look.export ? "" : ` title="${esc(local(ms))}"`);

export function reportHtml(r: Report, look: Look): string {
  const s = r.summary;
  const colour = colourIn(s);
  const head = `<div class="sum"><b>${day(s.start)}</b> · ${hm(s.start)}–${hm(s.end)} EVE · ${span(s.end - s.start)} · ${plural(s.jumps, "jump")} · ${plural(s.systems, "system")}${s.kills ? ` · ${plural(s.kills, "kill")} seen` : ""}${s.fights ? ` · ${plural(s.fights, "fight")}` : ""}</div>
    <div class="chars">${s.characters.map((c) => `<span style="color:${colour(c)}">● ${esc(c)}</span>`).join("")}</div>`;
  const rows = r.rows.map((row) => (row.row === "route" ? routeHtml(row, look) : stayHtml(row, colour, look))).join("");
  return head + rows;
}

export function routeHtml(e: Ev, look: Look): string {
  const dest = esc(e.dest);
  const text =
    e.what === "set" ? `Route set to ${dest}` : e.what === "reached" ? `Destination reached: ${dest}` : e.what === "shortcut" ? `Shortcut taken to ${dest}` : `Route cleared${dest ? ` (${dest})` : ""}`;
  return `<div class="route"${tipOf(look, e.at)}>${hm(e.at)} → ${text}</div>`;
}

export const LEVELS = ["quiet", "active", "danger"];
/** The colour of each character in a report (the character list, timeline and map). */
export const colourIn = (s: Summary) => (c: unknown) => COLOURS[Math.max(0, s.characters.indexOf(String(c))) % COLOURS.length];
export const stayKey = (s: Stay) => `${s.arrive.at}|${s.arrive.character}`;

/** A stay's row: time, character colour, system, security, how they came, how long, badges. */
export function stayRow(s: Stay, colour: (c: unknown) => string): string {
  const a = s.arrive;
  const sec =
    a.space === "j"
      ? `<span class="sec" style="color:#9b8cff">${esc(String(a.class ?? "J").toUpperCase())}</span>`
      : typeof a.security === "number"
        ? `<span class="sec" style="color:${secColour(a.security)}">${secText(a.security)}</span>`
        : "";
  const via = a.via === "gate" ? "gate" : a.via === "other" ? (a.space === "j" ? "wormhole" : "wormhole / other") : a.via === "start" ? "start" : a.via === "login" ? "log-in" : a.via === "clone" ? "clone jump" : String(a.via);
  const len = s.until ? span(s.until - a.at) : "";
  const of = (kind: string) => s.events.filter((e) => e.event === kind);
  const levels = of("threat").map((e) => String(e.level));
  const worst = LEVELS.filter((l) => levels.includes(l)).at(-1);
  const locals = of("local");
  const danger = Math.max(0, ...locals.map((e) => Number(e.dangerous)));
  const probes = of("probes");
  const badges = [
    worst ? `<span class="badge ${worst}">${worst.toUpperCase()}</span>` : "",
    locals.length ? `<span class="badge${danger ? " active" : ""}">LOCAL ${locals.at(-1)!.count}${danger ? ` ⚠${danger}` : ""}</span>` : "",
    of("dscan").length ? `<span class="badge">D-SCAN</span>` : "",
    probes.length ? `<span class="badge">SIGS ${probes.at(-1)!.total}</span>` : "",
    of("fight").length ? `<span class="badge red">FIGHT</span>` : "",
    of("kill").length ? `<span class="badge red">${plural(of("kill").length, "KILL").toUpperCase()}</span>` : "",
    of("intel").length ? `<span class="badge active">INTEL ${of("intel").length}</span>` : "",
  ].join("");
  return `<span class="t">${hm(a.at)}</span><span class="dot" style="background:${colour(a.character)}"></span>
    <span class="sys">${esc(a.system)}</span>${sec}<span class="via">${esc(via)}</span><span class="len">${len}</span>
    <span class="badges">${badges}</span>`;
}

/** A stay in the app: its row, and its card when open. */
function stayHtml(s: Stay, colour: (c: unknown) => string, look: Look): string {
  const key = stayKey(s);
  const isOpen = look.isOpen(key);
  if (look.export) return `<details class="stay-x"><summary class="stay">${stayRow(s, colour)}</summary>${cardHtml(s, look)}</details>`;
  return `<div class="stay${isOpen ? " open" : ""}" data-stay="${esc(key)}"${tipOf(look, s.arrive.at)}>${stayRow(s, colour)}</div>${isOpen ? cardHtml(s, look) : ""}`;
}

export function cardHtml(s: Stay, look: Look): string {
  const a = s.arrive;
  const lines: string[] = [`<div><span class="k">${esc(a.character)}</span>${a.region ? esc(a.region) : ""}${a.effect ? ` · ${esc(a.effect)}` : ""}</div>`];
  for (const e of s.events) {
    const t = `<span class="k"${tipOf(look, e.at)}>${hm(e.at)}</span>`;
    switch (e.event) {
      case "threat":
        lines.push(`<div>${t}Threat <b>${esc(String(e.level).toUpperCase())}</b>${reasons(e.reasons)}</div>`);
        break;
      case "local": {
        const names = (e.names as string[]) ?? [];
        lines.push(
          `<div>${t}Local ${e.count} · ${e.blue} blue · ${names.length ? `<span class="warn">${e.dangerous} dangerous: ${names.map(esc).join(", ")}</span>` : "none dangerous"}</div>`,
        );
        break;
      }
      case "dscan": {
        const roles = Object.entries((e.roles as Record<string, number>) ?? {}).map(([r, n]) => `${n} ${r}`);
        lines.push(
          `<div>${t}D-scan ${plural(Number(e.ships), "ship")}${roles.length ? ` (${roles.join(", ")})` : ""}${e.fleet ? ` · <span class="warn">${esc(e.fleet)}</span>` : ""}${e.structures ? ` · ${plural(Number(e.structures), "structure")}` : ""} · threat ${esc(e.threat)}</div>`,
        );
        break;
      }
      case "probes": {
        const types = Object.entries((e.by_type as Record<string, number>) ?? {}).map(([k, n]) => `${n} ${esc(k)}`);
        lines.push(`<div>${t}Probes ${plural(Number(e.total), "signature")} (${types.join(", ")}) · ${e.new} new</div>`);
        break;
      }
      case "locations": {
        // Saved bookmarks, not a scan: no "new".
        const types = Object.entries((e.by_type as Record<string, number>) ?? {}).map(([k, n]) => `${n} ${esc(k)}`);
        const others = Number(e.others) ? ` · + ${plural(Number(e.others), "other bookmark")}` : "";
        lines.push(`<div>${t}Locations: ${plural(Number(e.sites), "site")}${types.length ? ` (${types.join(", ")})` : ""}${others}</div>`);
        break;
      }
      case "fit":
        lines.push(`<div>${t}Fit copied: ${esc(e.ship)}</div>`);
        break;
      case "fight": {
        const low = e.lowest as number[] | null;
        lines.push(
          `<div>${t}<span class="warn">Fight</span> ${span(Number(e.seconds) * 1000)} · took ${Number(e.taken).toLocaleString()} · peak ${e.peak_in}/s in, ${e.peak_out}/s out${low ? ` · lowest ${low.map((x) => Math.round(x).toLocaleString()).join(" / ")} (S/A/H)` : ""}</div>`,
        );
        break;
      }
      case "intel": {
        const j = Number(e.jumps);
        const far = j === 0 ? "in system" : plural(j, "jump");
        const ships = ((e.ships as [string, number][]) ?? []).map(([n, c]) => (c > 1 ? `${esc(n)} ×${c}` : esc(n)));
        const what = e.clear ? "" : [e.count != null ? `+${e.count}` : "", ...ships].filter(Boolean).join(" · ");
        lines.push(`<div>${t}${e.clear ? "Intel clear" : `<span class="warn">Intel</span>`}: ${esc(e.system)} · ${far}${what ? ` · ${what}` : ""}</div>`);
        break;
      }
      case "kill":
        lines.push(`<div>${t}Kill: ${esc(e.victim_ship ?? "a ship")} · ${plural(Number(e.attackers), "attacker")}${look.killLink(e.id)}</div>`);
        break;
    }
  }
  return `<div class="card">${lines.join("")}</div>`;
}

/** Threat reasons, as in the context window, short. */
function reasons(v: unknown): string {
  if (!Array.isArray(v) || !v.length) return "";
  const text = v
    .map((r: Record<string, unknown>) => {
      switch (r.kind) {
        case "last_kill":
          return `last kill ${span(Number(r.ago))} ago`;
        case "kills":
          return `${plural(Number(r.n), "kill")} in 2 h`;
        case "dangerous_in_local":
          return `${r.n} dangerous in Local`;
        case "no_recent_local":
          return "no recent Local";
        case "no_kill_data":
          return "no kill data";
        default:
          return "";
      }
    })
    .filter(Boolean);
  return text.length ? ` · ${esc(text.join(", "))}` : "";
}

export interface SpaceVisit {
  key: string;
  label: string;
  jumps: number;
  stays: number;
}

export const keyOfSystem = (info: SystemInfo | undefined) => (!info ? null : info.space === "j" ? "j" : `k${info.region_id}`);

/** Every space the trip went through, in order of first visit. */
export function spacesOf(r: Report): SpaceVisit[] {
  const out = new Map<string, SpaceVisit>();
  for (const row of r.rows) {
    if (row.row !== "stay") continue;
    const info = r.systems[String(row.arrive.system)];
    const key = keyOfSystem(info);
    if (!key || !info) continue;
    const v = out.get(key) ?? { key, label: key === "j" ? "J-SPACE" : info.region.toUpperCase(), jumps: 0, stays: 0 };
    v.stays++;
    if (row.arrive.via === "gate" || row.arrive.via === "other") v.jumps++;
    out.set(key, v);
  }
  return [...out.values()];
}

/** What happened in each system: kills, fights, the worst threat, dangerous pilots in Local. */
export function marksOf(r: Report): Record<string, Mark> {
  const marks: Record<string, Mark> = {};
  for (const row of r.rows) {
    if (row.row !== "stay") continue;
    const m = (marks[String(row.arrive.system)] ??= { kills: 0, fight: false, threat: null, dangerous: 0 });
    for (const e of row.events) {
      if (e.event === "kill") m.kills++;
      if (e.event === "fight") m.fight = true;
      if (e.event === "local") m.dangerous = Math.max(m.dangerous, Number(e.dangerous) || 0);
      if (e.event === "threat" && (e.level === "danger" || (e.level === "active" && m.threat !== "danger"))) m.threat = e.level;
    }
  }
  return marks;
}
