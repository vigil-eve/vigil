// A trip report as one HTML file (milestone 5 step 4): the summary, a map per space the trip went
// through, and the timeline with each stay's card behind a click (<details>). No scripts, nothing
// loaded from the internet. "Hide my characters": the trip's characters become Pilot A, B, …
// (same colours) and the zKillboard links go, since a kill page can show a name. Dangerous
// pilots' names from Local stay (the owner's choice).

import type { RegionScene } from "./kspace";
import { chainScene, drawBoxes, drawRegion, type Drawn, type Who } from "./mapdraw";
import { colourIn, day, esc, hm, marksOf, reportHtml, spacesOf, type Look, type Report } from "./tripview";

/** The same trip with its characters renamed Pilot A, Pilot B, … */
function hidden(r: Report): Report {
  const names = new Map(r.summary.characters.map((c, i) => [c, `Pilot ${String.fromCharCode(65 + (i % 26))}${i >= 26 ? Math.floor(i / 26) : ""}`]));
  const copy = JSON.parse(JSON.stringify(r), (key, value) => (key === "character" && typeof value === "string" ? (names.get(value) ?? value) : value)) as Report;
  copy.summary.characters = r.summary.characters.map((c) => names.get(c)!);
  copy.paths = Object.fromEntries(Object.entries(r.paths).map(([c, p]) => [names.get(c) ?? c, p]));
  return copy;
}

/** A drawing as a picture of its own, sized to what it shows. */
function svgOf(d: Drawn): string {
  const b = d.bounds;
  if (!b) return "";
  const pad = 16;
  const [x, y, w, h] = [b.x0 - pad, b.y0 - pad, b.x1 - b.x0 + 2 * pad, b.y1 - b.y0 + 2 * pad];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x} ${y} ${w} ${h}" style="max-width:${Math.ceil(w)}px"><g font-family="Segoe UI, system-ui, sans-serif">${d.svg}</g></svg>`;
}

export async function exportHtml(original: Report, hide: boolean, region: (id: number) => Promise<RegionScene | null>): Promise<string> {
  const r = hide ? hidden(original) : original;
  const s = r.summary;
  const colour = colourIn(s);
  const who: Who = {
    chars: s.characters.map((c) => ({ character: c, colour: colour(c) })),
    paths: r.paths,
    systems: r.systems,
    marks: marksOf(r),
  };
  const maps: string[] = [];
  for (const space of spacesOf(r)) {
    let drawn: Drawn | null = null;
    if (space.key === "j") drawn = drawBoxes(chainScene(r.paths, r.systems), who);
    else {
      const scene = await region(Number(space.key.slice(1)));
      if (scene) drawn = drawRegion(scene, undefined, who);
    }
    const svg = drawn ? svgOf(drawn) : "";
    if (svg) maps.push(`<figure><figcaption>${esc(space.label)} · ${space.jumps} jump${space.jumps === 1 ? "" : "s"}</figcaption>${svg}</figure>`);
  }
  const look: Look = {
    export: true,
    isOpen: () => false,
    killLink: hide ? () => "" : (id) => ` · <a href="https://zkillboard.com/kill/${encodeURIComponent(String(id))}/">zKillboard</a>`,
  };
  const title = `Trip ${day(s.start)} ${hm(s.start)}–${hm(s.end)} EVE`;
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<style>${CSS}</style>
</head>
<body>
<h1>TRIP REPORT</h1>
${maps.join("\n")}
<section class="timeline">
${reportHtml(r, look)}
</section>
<footer>Made with Vigil · times are EVE time (UTC)</footer>
</body>
</html>
`;
}

const CSS = `
body { margin: 0 auto; max-width: 1100px; padding: 18px 22px 40px; background: #0a1014; color: #d9e4e7; font: 13px "Segoe UI", system-ui, sans-serif; }
h1 { font-size: 12px; letter-spacing: 0.16em; color: #e6eef0; margin: 0 0 12px; }
figure { margin: 0 0 16px; border: 1px solid #22303a; border-radius: 6px; padding: 8px; background: #0d151a; }
figcaption { font-size: 10px; font-weight: 700; letter-spacing: 0.1em; color: #f5d76e; margin-bottom: 4px; }
figure svg { display: block; width: 100%; height: auto; margin: 0 auto; }
.timeline { border-top: 1px solid #22303a; padding-top: 10px; }
.sum { color: #a9b8bc; font-size: 12px; margin-bottom: 8px; }
.sum b { color: #e6eef0; font-weight: 600; }
.chars { margin-bottom: 8px; font-size: 12px; }
.chars span { margin-right: 12px; }
details > summary { list-style: none; }
details > summary::-webkit-details-marker { display: none; }
.stay { display: flex; align-items: center; gap: 6px; padding: 3px 4px; border-radius: 3px; cursor: pointer; white-space: nowrap; }
.stay:hover, details[open] > .stay { background: rgba(255, 255, 255, 0.06); }
.stay .t { color: #8a979b; font-size: 11px; width: 34px; flex: none; }
.stay .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; }
.stay .sys { font-weight: 600; color: #e6eef0; }
.stay .sec, .stay .via, .stay .len { font-size: 11px; }
.stay .via, .stay .len { color: #6f8085; }
.stay .badges { margin-left: auto; display: flex; gap: 4px; }
.badge { font-size: 9px; font-weight: 700; letter-spacing: 0.06em; padding: 0 4px; border: 1px solid #3a4a50; border-radius: 3px; line-height: 14px; color: #a9b8bc; }
.badge.quiet { color: #4fd08a; border-color: #4fd08a; }
.badge.active { color: #f39a2b; border-color: #f39a2b; }
.badge.danger, .badge.red { color: #ff5d50; border-color: #ff5d50; }
.route { padding: 2px 4px 2px 44px; color: #f5d76e; font-size: 12px; }
.card { margin: 2px 0 6px 44px; padding: 5px 8px; border-left: 2px solid #2a383d; font-size: 12px; color: #c4d0d3; }
.card div { margin: 2px 0; }
.card .k { color: #8a979b; font-size: 10px; font-weight: 700; letter-spacing: 0.08em; margin-right: 6px; }
.card .warn { color: #f39a2b; }
.card a { color: #6fb7ff; text-decoration: none; }
.card a:hover { text-decoration: underline; }
footer { margin-top: 20px; color: #6f8085; font-size: 11px; }
`;
