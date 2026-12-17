// Draws a D-SCAN or LOCAL analysis like Vigil's context window (src/context.ts). Text from a
// link only ever goes in as text, never as HTML.

import { condition, FLEETS, LEVELS, line, ROLES, SIGNALS } from "./words.js";

/** h("div.big.dim", "text", node, …) */
export function h(spec, ...children) {
  const [tag, ...classes] = spec.split(".");
  const e = document.createElement(tag);
  if (classes.length) e.className = classes.join(" ");
  e.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false && c !== ""));
  return e;
}

const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const section = (title) => h("h2.sec", title);

/** A link out: a new tab, and the other site is not told where it came from. */
export function out(href, spec, ...children) {
  const a = h(spec.replace(/^[^.]*/, "a"), ...children);
  a.href = href;
  a.target = "_blank";
  a.rel = "noopener noreferrer";
  return a;
}

// ---- D-SCAN -----------------------------------------------------------------------------------------

/** `ships`: type ID → name. */
export function dscan(d, ships) {
  const parts = [
    h("div.big", h("b", String(d.ships)), h("span", d.ships === 1 ? "ship on scan" : "ships on scan"), h("span.dim", `· ${plural(d.others, "other object")}`)),
  ];
  const extra = [
    d.drones && plural(d.drones, "drone"),
    d.fighters && plural(d.fighters, "fighter"),
    d.structures && plural(d.structures, "structure"),
    d.wrecks && plural(d.wrecks, "wreck"),
    d.npcs && plural(d.npcs, "NPC"),
  ].filter(Boolean);
  if (extra.length) parts.push(h("div.also", extra.join(" · ")));

  if (d.ships > 0) {
    const rows = ROLES.map((role, i) => {
      const n = d.roles[i] ?? 0;
      const pct = Math.min(100, Math.round((n / d.ships) * 100));
      const fill = h(`span.fill.${role}`);
      fill.style.width = `${pct}%`;
      return h("div.role", h("span.rname", role.toUpperCase()), h("span.bar", fill), h("span.rnum", `${n} · ${pct}%`));
    });
    parts.push(h("div.roles", rows));
  }

  const signals = d.signals.filter((s) => SIGNALS[s.code]);
  if (signals.length) {
    const rows = signals.map((s) => {
      const [chip, label, level] = SIGNALS[s.code];
      const hulls = s.hulls.map((x) => `${ships[x.id] ?? `Type ${x.id}`} ×${x.n}`);
      if (s.more) hulls.push(`+${s.more} more`);
      return h("div.signal", h(`span.chip.${level}`, chip), h("span", h("b", label), " ", h("span.dim", hulls.join(" · "))));
    });
    parts.push(section("SIGNALS OF INTEREST"), h("div.signals", rows));
  }

  const conditions = d.conditions.map((c) => condition(c, d.wrecks)).filter(Boolean);
  if (conditions.length) {
    parts.push(section("FIELD CONDITIONS"), ...conditions.map((c) => h("div.cond", h(`b.${c.level}`, c.what), " ", h("span.dim", `· ${c.why}`))));
  }

  const threat = LEVELS[d.threat] ?? "none";
  const title = FLEETS[d.fleet - 1] ?? (d.ships ? "No clear pattern" : "Nothing to worry about on scan");
  const words = [...d.lines.map(line).filter(Boolean), threat === "none" ? "" : `Threat ${threat.toUpperCase()}.`].filter(Boolean).join(" ");
  parts.push(section("ASSESSMENT"), h(`div.assess.${threat}`, h("b", title), h("br"), h("span", words)));
  return parts;
}

// ---- LOCAL ------------------------------------------------------------------------------------------

const TOP = 8;
const corpName = (c) => c.name ?? (c.ticker ? `[${c.ticker}]` : `Corporation ${c.id}`);

/** The groups as chips: NPC corporations together, the biggest first, past 8 as Others. */
export function groups(l) {
  const known = l.total - l.unknown;
  const list = l.corps.filter((c) => !c.npc).map((c) => ({ text: corpName(c), n: c.count, wh: c.wh, has: (p) => p.corp === c }));
  const npc = l.corps.filter((c) => c.npc).reduce((n, c) => n + c.count, l.restNpc);
  if (npc) list.push({ text: "NPC corps", n: npc, wh: false, has: (p) => !!p.corp?.npc });
  const none = known - list.reduce((n, g) => n + g.n, 0) - l.rest;
  if (none > 0) list.push({ text: "Unknown", n: none, wh: false, has: (p) => !p.corp });
  list.sort((a, b) => b.n - a.n || a.text.localeCompare(b.text));
  const shown = list.slice(0, TOP);
  const others = list.slice(TOP);
  const rest = others.reduce((n, g) => n + g.n, l.rest);
  if (rest) shown.push({ text: "Others", n: rest, wh: false, has: (p) => others.some((g) => g.has(p)) });
  return shown;
}

/** `jspace`: copied in a wormhole. `remove(id)`: the person just made this one on the page and
 *  can take pilots out of it. */
export function local(l, jspace, remove = null) {
  const known = l.total - l.unknown;
  // Made on the web page: it does not ask zKillboard (owner, 2026-12-16).
  const noStats = known > 0 && l.withStats === 0 && !l.zkillFailed;
  const parts = [
    h(
      "div.big",
      h("b", String(l.total)),
      h("span", "in Local"),
      l.dangerous > 0 && h("span.danger", `· ${l.dangerous} dangerous`),
      l.wh > 0 && h("span.whc", `· ${l.wh} in wormhole groups`),
    ),
  ];
  if (jspace) parts.push(h("div.also", "In a wormhole, Local only lists pilots who have spoken."));
  if (l.esiFailed) parts.push(h("div.moved", "ESI was not reachable: some names were not looked up."));
  if (l.zkillFailed) parts.push(h("div.moved", "zKillboard was not reachable for some pilots; corporations still shown."));
  if (l.unknown) parts.push(h("div.also", `${plural(l.unknown, "name")} not found.`));
  if (noStats) parts.push(h("div.also", "Danger stats are only in links made with Vigil."));
  else if (l.withStats < known) parts.push(h("div.also", `Kill stats for ${l.withStats} of ${known}.`));

  const rows = l.pilots.map((p) => {
    const tag = p.alliance?.ticker || p.corp?.ticker || (p.corp?.npc ? "NPC" : "");
    const s = p.stats;
    const row = out(
      `https://zkillboard.com/character/${p.id}/`,
      "a.pilot",
      h(`span.pname${p.dangerous ? ".danger" : ""}`, p.name ?? `Pilot ${p.id}`, tag && h("span.dim", ` [${tag}]`)),
      h("span.pk.dim", s ? `${s.kills} kills` : ""),
      h("span.pd", s && h(`span${p.dangerous ? ".danger" : s.danger >= 30 ? ".warn" : ""}`, `${s.danger}%`)),
      h("span.pc", p.wh && h("span.chip.whchip", "WH"), p.dangerous && h("span.chip.hot", "DANGER")),
    );
    row.title = "Open on zKillboard";
    if (!remove) return row;
    const x = h("button.remove", "×");
    x.type = "button";
    x.title = "Leave this pilot out of the link";
    x.setAttribute("aria-label", `Leave ${p.name ?? `pilot ${p.id}`} out of the link`);
    x.addEventListener("click", () => remove(p.id));
    return h("div.removable", row, x);
  });

  const chips = groups(l).map((g) => {
    const b = h(`button.corp${g.wh ? ".wh" : ""}`, `${g.text} ${g.n}`);
    b.type = "button";
    b.title = "Highlight these pilots";
    b.setAttribute("aria-pressed", "false");
    b.addEventListener("click", () => {
      const on = !b.classList.contains("on");
      for (const x of chips) {
        x.classList.toggle("on", on && x === b);
        x.setAttribute("aria-pressed", String(on && x === b));
      }
      l.pilots.forEach((p, i) => {
        rows[i].classList.toggle("hl", on && g.has(p));
        rows[i].classList.toggle("faded", on && !g.has(p));
      });
    });
    return b;
  });
  if (chips.length) parts.push(section("BY CORPORATION"), h("div.corps", chips));
  if (rows.length) {
    parts.push(section(noStats ? "PILOTS" : "PILOTS · MOST DANGEROUS FIRST"));
    if (remove) parts.push(h("div.moved", "Before you share: take your own characters out with ×."));
    parts.push(h("div.pilots", rows));
  }
  const left = known - l.pilots.length;
  if (left > 0) parts.push(h("div.also", `+${plural(left, "more pilot")}, counted above but not listed: ${noStats ? "the link has no room for all of them" : "the link has room for the most dangerous only"}.`));
  if (!noStats) parts.push(
    h("p.note", "Danger = zKillboard danger ratio of 50% or more and at least 10 kills. Kill history only: Vigil does not guess what anyone intends."),
  );
  return parts;
}

/** One line for EVE or Discord chat, the same as Vigil's COPY SUMMARY (crates/share). */
export function summary(a, ships) {
  if (a.kind === "local") {
    const parts = [String(a.total)];
    if (a.dangerous) parts.push(`${a.dangerous} dangerous`);
    if (a.wh) parts.push(`${a.wh} in WH groups`);
    const big = a.corps.filter((c) => !c.npc).sort((x, y) => y.count - x.count || x.id - y.id)[0];
    if (big?.count > 1 && big.ticker) parts.push(`biggest: [${big.ticker}] ×${big.count}`);
    return `Vigil Local: ${parts.join(" · ")}`;
  }
  const parts = [a.ships === 0 ? "no ships" : plural(a.ships, "ship")];
  const fleet = FLEETS[a.fleet - 1];
  if (fleet) parts.push(fleet[0].toLowerCase() + fleet.slice(1));
  const hulls = [];
  let more = 0;
  for (const s of a.signals.filter((x) => SIGNALS[x.code])) {
    const chip = SIGNALS[s.code][0];
    if (chip === "HIC" || chip === "DICTOR") hulls.push([chip, s.hulls.reduce((n, x) => n + x.n, s.more)]);
    else {
      hulls.push(...s.hulls.map((x) => [ships[x.id] ?? `Type ${x.id}`, x.n]));
      more += s.more;
    }
  }
  if (hulls.length) {
    more += hulls.slice(5).reduce((n, x) => n + x[1], 0);
    parts.push(hulls.slice(0, 5).map(([name, n]) => `${name} ×${n}`).join(", ") + (more ? `, +${more} more` : ""));
  }
  const threat = [null, "low threat", "medium threat", "DANGER"][a.threat];
  if (threat) parts.push(threat);
  return `Vigil d-scan: ${parts.join(" · ")}`;
}

/** "Scanned 19:42 EVE · 12 min ago"; with the date once it is a day old. */
export function when(at, now) {
  const iso = new Date(at).toISOString();
  const min = Math.floor(Math.max(0, now - at) / 60_000);
  const time = iso.slice(11, 16);
  if (min < 1) return `Scanned ${time} EVE · just now`;
  if (min < 60) return `Scanned ${time} EVE · ${min} min ago`;
  if (min < 24 * 60) return `Scanned ${time} EVE · ${Math.floor(min / 60)} h ${String(min % 60).padStart(2, "0")} min ago`;
  return `Scanned ${iso.slice(0, 10)} ${time} EVE · ${plural(Math.floor(min / 1440), "day")} ago`;
}
