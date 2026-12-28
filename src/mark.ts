// The tile health gauge (three arcs, head and wedge), drawn as in the design canvas.

const ARCS = [
  "M19.79 60.35A32 32 0 1 1 72.21 60.35", // shield (outer)
  "M25.52 56.34A25 25 0 1 1 66.48 56.34", // armor
  "M31.26 52.32A18 18 0 1 1 60.74 52.32", // hull (inner)
];
const HEAD = '<circle cx="46" cy="42" r="12.5" fill="CORE"></circle>';
const WEDGE = '<path d="M46 45 L19.22 63.75 A34.5 34.5 0 0 0 72.78 63.75 Z" fill="CORE"></path>';

/** The start-up screen mark: shield red, armor yellow, hull green, head and wedge white. Open to
 *  the right like the tile gauge (turned 90° counter-clockwise; owner, 2026-12-14). */
export function markSvg(size: number): string {
  const colours = ["#ff5a5a", "#f2d14b", "#4fd08a"];
  const arcs = ARCS.map((d, i) => `<path d="${d}" stroke="${colours[i]}"></path>`).join("");
  return (
    `<svg width="${size}" height="${size}" viewBox="4 0 84 84" aria-hidden="true">` +
    '<g transform="rotate(-90 46 42)">' +
    `<g fill="none" stroke-width="5">${arcs}</g>` +
    (HEAD + WEDGE).replaceAll("CORE", "#ffffff") +
    "</g></svg>"
  );
}

/**
 * A tile gauge. Shield, armor and hull are 0..1 (full out of a fight); a layer turns orange
 * below 50% and red below 25%. With no fit (`known` false) the arcs are drawn dim: the damage
 * cannot be shown, and full arcs would read as "not hit" (owner, 2026-12-28). The figure takes the tile's state colour.
 * The whole drawing is turned 90° counter-clockwise around its centre (46, 42), so its opening
 * faces right, toward the name (owner, 2026-12-14). The start-up mark and app icon match.
 */
export function gaugeSvg(core: string, hp: [number, number, number] = [1, 1, 1], known = true): string {
  const layer = ["#e6eef0", "#b9c7cb", "#8c9ca1"];
  const track = ARCS.map((d) => `<path d="${d}" fill="none" stroke="#1f2b30" stroke-width="5"></path>`).join("");
  const fill = ARCS.map((d, i) => {
    const v = Math.max(0, Math.min(1, hp[i]));
    const pct = (v * 100).toFixed(1);
    const colour = v < 0.25 ? "#ff5d50" : v < 0.5 ? "#f39a2b" : layer[i];
    return `<path d="${d}" fill="none" stroke="${colour}" stroke-width="5" pathLength="100" stroke-dasharray="${pct} 200"></path>`;
  }).join("");
  const arcs = known ? fill : `<g opacity="0.3">${fill}</g>`;
  const label = known ? "Estimated shield, armor and hull" : "No fit: shield, armor and hull not known";
  return (
    `<svg width="46" height="46" viewBox="4 0 84 84" role="img" aria-label="${label}">` +
    '<g transform="rotate(-90 46 42)">' +
    track +
    arcs +
    (HEAD + WEDGE).replaceAll("CORE", core) +
    "</g></svg>"
  );
}
