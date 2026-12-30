// External Websites (docs/design/EXTERNAL_WEBSITES.md): the tabs on top of the main tile and the
// Settings preview. Pure, so tests can run it without a page. The Rust side (websites.rs) checks
// and saves the settings with the same rules.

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
