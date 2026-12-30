// External Websites (docs/design/EXTERNAL_WEBSITES.md): the tabs on top of the main tile and the
// Settings preview, after the External Mapper's MAP tab (first in the row). Pure, so tests can run
// it without a page. The Rust side (websites.rs) checks and saves the settings with the same rules.

/** Name, border / lit colour, dark fill at rest (websites.rs COLOURS). */
export const COLOURS: [string, string, string][] = [
  ["cyan", "#3fc6d8", "#0e3b44"],
  ["green", "#4fd08a", "#16422c"],
  ["amber", "#f5b94e", "#4a3a14"],
  ["red", "#e06a5a", "#4a1e19"],
  ["violet", "#a88bf0", "#33285a"],
  ["blue", "#5aa2f0", "#1a3352"],
  ["pink", "#e07ab8", "#4a2140"],
  ["grey", "#9aa8ad", "#2a3438"],
];

export interface WebsiteSetting {
  url: string;
  letters: string;
  colour: string;
  open: boolean;
}

/** A tab to draw: which website (0-3), its letters, host, colours, and whether its window is open. */
export interface SiteTab {
  index: number;
  letters: string;
  host: string;
  border: string;
  fill: string;
  open: boolean;
}

/** The host of a usable address (`https://` with a host), or null. */
export function siteHost(url: string): string | null {
  const s = (url ?? "").trim();
  if (!/^https:\/\//i.test(s)) return null;
  try {
    const u = new URL(s);
    return u.protocol === "https:" && u.hostname ? u.hostname : null;
  } catch {
    return null;
  }
}

/** Letters and digits only, capitals, at most 3. */
export const cleanLetters = (s: string): string =>
  (s ?? "")
    .replace(/[^A-Za-z0-9]/g, "")
    .slice(0, 3)
    .toUpperCase();

/** The tab's letters: the ones set, else the host's first three letters or digits (without www.). */
export function tabLetters(w: WebsiteSetting): string {
  if (w.letters) return w.letters;
  const host = siteHost(w.url);
  return host ? cleanLetters(host.replace(/^www\./i, "")) : "";
}

export function palette(colour: string): [string, string] {
  const c = COLOURS.find((x) => x[0] === colour) ?? COLOURS[0];
  return [c[1], c[2]];
}

/** The tabs that show, in Settings order: a website with no usable address is skipped, so the
 *  others close up from the left. */
export function siteTabs(websites: WebsiteSetting[] | undefined): SiteTab[] {
  const tabs: SiteTab[] = [];
  (websites ?? []).forEach((w, index) => {
    const host = siteHost(w.url);
    if (!host) return;
    const [border, fill] = palette(w.colour);
    tabs.push({ index, letters: tabLetters(w), host, border, fill, open: !!w.open });
  });
  return tabs;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** One tab's button (styles in sitetabs.css). */
export function tabHtml(t: SiteTab): string {
  const label = `${t.letters} · ${t.host}`;
  return `<button type="button" class="site-tab${t.open ? " lit" : ""}" data-site="${t.index}" style="--tab:${t.border};--tab-fill:${t.fill}" title="${esc(label)}" aria-label="${esc(label)}"><span class="letters">${esc(t.letters)}</span></button>`;
}

// ---- the tab row on top of the main tile (TILES.md items 9 and 11) ----------------------------

/** The MAP tab's own cyan (border and lit, dark fill at rest), as before it moved to the top. */
export const MAP_COLOURS: [string, string] = ["#3fc6d8", "#0e3b44"];

/** A tab in the row: the External Mapper's MAP tab, or a website's. */
export type RowTab = { kind: "map"; open: boolean } | ({ kind: "site" } & SiteTab);

/** The row on top of the main tile: MAP first while a Mapper URL is set, then the websites
 *  that show, in Settings order. Nothing is kept for a tab that does not show. */
export function tabRow(mapperSet: boolean, mapperOpen: boolean, websites: SiteTab[]): RowTab[] {
  const row: RowTab[] = mapperSet ? [{ kind: "map", open: mapperOpen }] : [];
  return row.concat(websites.map((t) => ({ kind: "site", ...t })));
}

/** The MAP tab's button: built like a website tab (size, slide, click area), in its own cyan. */
export function mapTabHtml(open: boolean): string {
  const [border, fill] = MAP_COLOURS;
  return `<button type="button" class="site-tab map-tab${open ? " lit" : ""}" data-map="1" style="--tab:${border};--tab-fill:${fill}" title="External mapper" aria-label="External mapper"><span class="letters">MAP</span></button>`;
}

export const rowHtml = (row: RowTab[]): string => row.map((t) => (t.kind === "map" ? mapTabHtml(t.open) : tabHtml(t))).join("");

/** The row's place and sizes in tile px, before the tile's zoom (sitetabs.css): the first tab
 *  12 px from the tile's left edge, 36 px wide, 6 px apart; 8 px tall at rest, 15 px slid out. */
export const TAB_LEFT = 12;
export const TAB_WIDTH = 36;
export const TAB_GAP = 6;
export const TAB_OPEN = 15;

/** Where the n-th tab of the row starts, from the row's edge (the tile's or the unit's left). */
export const tabLeft = (n: number): number => TAB_LEFT + n * (TAB_WIDTH + TAB_GAP);

/** Where the row ends, from the same edge (0: no tabs). */
export const rowEnd = (count: number): number => (count > 0 ? tabLeft(count - 1) + TAB_WIDTH : 0);

/** The corner power button reaches this far above and right of the main tile (18 px, centred on
 *  the corner, 1 px for its border). */
export const CORNER_ROOM = 10;
/** Room above the main tile for the tabs slid out: 15 px, 1 px outside the border, 1 px of glow. */
export const TABS_ROOM = 17;

/** Room the main tile keeps above it (tile px, scaled with it): the tabs slid out while any tab
 *  shows (MAP or a website), else the power button. The same in the three layouts. */
export const roomAbove = (tabs: number): number => (tabs > 0 ? TABS_ROOM : CORNER_ROOM);

/** Room the main tile keeps on its right: the power button's only. Since MAP moved to the top,
 *  nothing else sticks out on that side, in any layout. */
export const roomRight = (): number => CORNER_ROOM;

/** A tab's click area: it slides up from the tile's edge, so while the pointer is on it the
 *  area is its full slid-out height, measured up from its bottom. `zoom` is the tile's. */
export function tabHitRect(r: { left: number; bottom: number; width: number; height: number }, hovered: boolean, zoom: number): [number, number, number, number] {
  const h = hovered ? Math.max(r.height, TAB_OPEN * zoom) : r.height;
  return [r.left, r.bottom - h, r.width, h].map((v) => Math.round(v)) as [number, number, number, number];
}
