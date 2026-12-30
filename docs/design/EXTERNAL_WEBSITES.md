# Vigil — External Websites spec

Decided by the owner, 2026-12-29 (mockup "Vigil: external website tabs" on the design canvas). Step 0
passed the same day; built the same day (this file follows the build).

## Why
Pilots keep other websites open beside EVE: a map, a wiki, a fit or market tool. Up to four of them
can open inside Vigil's overlay, each from its own tab on the main tile, in a window that works like
the External Mapper's (`EXTERNAL_MAPPER.md`).

## What it is, and is not
- Up to **four websites** the pilot chooses in Settings. Each has a **tab** on top of the main tile
  and its **own window** showing the real web page.
- **Vigil reads nothing from these pages** and sends them nothing. It only shows them.
- **Opened by the pilot's click** (listed in PRIVACY.md, not gated by Online features). An open
  window reopens at the next start only while Online features is on, as the mapper does.
- **No address, no tab.**

## Settings › 9 · External Websites
New section after External Mapper. The order is 1 EVE sign-in, 2 Characters, 3 Overlay look,
4 Client Preview (added 2026-12-30), 5 Voice, 6 Intel, 7 D-Scan, 8 External Mapper,
**9 External Websites**, 10 Fits, 11 Files and data, 12 About.

- **Info line:** "Up to four websites, each opened by its own tab on top of the main tile, in a
  window like the External Mapper. A website with no address has no tab. Vigil shows these pages
  only; it reads nothing from them."
- **Preview:** the main tile's top edge (with its power button) and the tabs that will show,
  slid out with their letters: the MAP tab first while a Mapper URL is set, then the websites.
- **Four entries, "Website 1" to "Website 4"**, each with:

| Setting | Type | Default | Notes |
|---|---|---|---|
| Address | text (SET / CHANGE, Enter saves, Esc cancels) | empty | must start with `https://` and have a host; otherwise the red line "The address must start with https://" and nothing is saved. Emptying it removes the tab and closes its window. |
| Tab letters | text (SET / CHANGE, Enter saves, Esc cancels) | empty | made capitals as typed; letters and digits only; at most 3. Blank: the tab shows the first three letters or digits of the host (without `www.`), and the row says "(from the address)". |
| Tab colour | 8 swatches | Website 1 cyan, 2 green, 3 amber, 4 violet | the chosen swatch has a white outline. Cyan is also the MAP tab's colour; that is allowed. |

- **Status at the end of each entry:** "Tab shown" (green); "No address: no tab on the main tile"
  (grey); "The address must start with https://" (red, after a refused address); "Tab shown,
  letters from the address until set" (amber).
- **Palette** (border / lit colour, then the dark fill at rest): cyan `#3fc6d8` / `#0e3b44`, green
  `#4fd08a` / `#16422c`, amber `#f5b94e` / `#4a3a14`, red `#e06a5a` / `#4a1e19`, violet `#a88bf0` /
  `#33285a`, blue `#5aa2f0` / `#1a3352`, pink `#e07ab8` / `#4a2140`, grey `#9aa8ad` / `#2a3438`.

### Settings › 11 · Files and data › Website sign-ins
**CLEAR WEBSITE SIGN-INS** (orange; owner, 2026-12-29): after Windows' confirmation dialog, it closes
the four website windows and deletes their four web data folders (sign-ins, cookies). The External
Mapper's and zKillboard's folders are left alone (they have no clear button; the pilot signs out on
those pages). WebView2 holds a folder while its window is open, so the windows close first and the
folders are deleted once WebView2 lets go (it retries for about 5 s, else "A website's sign-in is
still in use: try again in a moment.").

## The tabs on the main tile
Full look: `TILES.md`, main tile item 11.
- Outside the main tile's **top edge**, **after the External Mapper's MAP tab** (owner,
  2026-12-30; `EXTERNAL_MAPPER.md`), in Settings order: MAP at 12 px from the left edge, then the
  websites at 54, 96, 138 and 180 px, each 36 px wide, 6 px apart. With no Mapper URL there is no
  MAP tab and the first website starts at 12 px. A website with no valid address is skipped and
  keeps no gap. MAP and four tabs end at 216 px, clear of the corner power button (from 311 px on
  the 320 px main tile); the tile's size scales both together.
- **At rest:** an 8 px strip, square on the tile side, rounded at the top (4 px), 1 px border in
  the tab colour (none at the bottom), dark fill.
- **Hover:** slides up smoothly to 15 px, a little brighter, and shows its 3 letters (Barlow Semi
  Condensed 9 px, weight 700, letter-spacing 0.12em, light text).
- **Lit while its window is open:** filled with the tab colour, a soft glow, dark letters.
- **Click** opens that website's window, or closes it. Several can be open at once.
- **Tooltip and aria-label:** letters · host ("MAP · maps.example.org"). Real buttons, with a white
  focus outline.
- **Click area:** only the strip, at its slid-out height while the pointer is on it; everything
  around it stays click-through to EVE.
- **Main tile only**, scaled with it (60% to 200%), in all three layouts. **Room above the main
  tile** while at least one tab shows: `1 px + 17 px × the main tile's size` (15 px slid out, 1 px
  outside the border, 1 px of glow) instead of the power button's 10 px, in horizontal and vertical
  (the main is first in both) and above its spot in anywhere. The same room serves the MAP tab:
  it is kept while MAP or any website tab shows. The tiles sit that much lower once a Mapper URL
  or a website is set. With neither, nothing changes.
- **No flashing** keeps the slide (a steady movement, not a flash), like the MAP tab.
- The power button's "Quit Vigil? YES NO" opens leftward over the fifth tab (MAP and four websites)
  while it shows.

## The windows
One window per website, built like the External Mapper's (site.rs):
- **Header** (Vigil's own `website.html`): the tab's letters in a small chip filled with the tab
  colour (dark text), "· host" in grey, ← back, ⟳ reload, × close, and a 2 px line in the tab colour
  under the header (the header stays 30 px with it).
- **Same behaviour as the mapper:** folds to its header on a double click; movable and resizable
  while unlocked; remembers its own size and place; steps aside and comes back with the overlay;
  hidden by the hotkey; default 1100 × 760, minimum 420 × 300; not see-through; takes the keyboard
  when clicked into.
- **Reopens at start** if it was open, only while Online features is on.
- **Address changed** in Settings while the window is open: it opens again on the new address.
  Emptied: it closes.
- **Each website keeps its own sign-in**: `%APPDATA%\app.vigil.overlay\site-1-webview` to
  `site-4-webview`.

## Security (must have)
1. **The remote page gets no access to Vigil.** The page web views `site-1-page` … `site-4-page`
   are in no capability. The headers `site-1-bar` … `site-4-bar` have their own capability,
   `capabilities/website-bars.json`, by web view label (a capability by window would reach the page).
2. **Only `https://` addresses with a host.** `http:`, `file:`, `javascript:`, `data:` and anything
   else is refused, in Settings and again in Rust (`websites::apply`), and when a settings file is
   read (an address edited by hand is dropped).
3. **The address is read from the settings in Rust.** A page never gives Vigil an address. The
   website commands take the website from the calling header's web view label; the whole-settings
   patch (`update_settings`) ignores `websites`.
4. **Navigation stays on the address's host plus `login.eveonline.com`.** Any other link or
   redirect opens in the default browser; new-window links follow the same rule.
5. **No downloads.** Camera, microphone, location, notification and other permission requests are
   denied (reading the clipboard is left to WebView2's question, as for the mapper).
6. **Nothing from these pages is logged, stored or sent by Vigil.** No developer tools in release
   builds.

## How it is built
- **`src-tauri/src/websites.rs`:** the four `Site`s (`site-N`, `site-N-bar`, `site-N-page`,
  `site-N-webview`), `sync` (like the mapper's, for each website), the settings checks (`apply`,
  `clean_letters`, `shown_letters`, the palette), the lenient reading of the settings file and the
  folder deletion.
- **`site.rs`** builds every site window (mapper, zKillboard, websites) and lists them (`all()`); the
  mapper and zKillboard windows are unchanged.
- **Settings file:** `websites`, a list of four `{ url, letters, colour, open, rect }`. A file without
  it (older), or with a short or broken list, loads the defaults for what is missing; the other
  settings always load. With Online features off, every `open` is cleared at start.
- **Commands:** `update_website(index, patch)` (Settings and the tabs); `website_header` and
  `website_window(patch)` (a header page only: its letters, colours and host; its × and its place
  and size); `clear_websites`. Back, reload and fold are the shared site commands.
- **Front end:** `src/sitetabs.ts` (the tabs, pure, shared by the overlay and the Settings preview),
  `src/sitetabs.css`, `src/website.html` (header, using `mapper.ts` and `mapper.css`).
- **Tests:**
  - Rust (`websites.rs`): https only; letters cleaned to 3 capitals; blank letters from the host;
    the colours; an empty address closes the window; a patch reads only website fields; older and
    broken files; Online features off; the navigation rule; four windows each with its own data
    folder; clearing deletes only the four folders.
  - Rust (`site.rs`): no capability reaches any of the six site pages; each header has its own.
  - npm (`tests/overlay/sitetabs.test.mjs`): addresses, letters, tabs in order closing up with no
    gap, the tab's button and label.
