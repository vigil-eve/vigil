# Vigil — zKillboard window spec

Decided by the owner, 2026-12-23 (LOCAL_SPEED_PROMPT.md, change 3; answers to step 0 the same
day). This file follows the build.

## Why
Vigil links to zKillboard from many places: pilots in Local, corporations and kills under THREAT,
a system's kills, the travel map's kill badges, the trip window's kills. Each opened the default
browser, so the pilot had to switch apps. Now they open in a window that is part of the overlay,
built like the External Mapper window (EXTERNAL_MAPPER.md).

## What it is, and is not
- A Vigil window that shows **real zkillboard.com pages**, whose address Vigil builds from an ID
  (`zkill.rs`, `Page`). The window never takes an address from a page.
- **Vigil reads nothing from the page** and sends it nothing. The page's cookies (and zKillboard
  sign-in, if the pilot signs in there) live in a data folder for this window only,
  `%APPDATA%\app.vigil.overlay\zkill-webview\`.
- **The owner's OK for this window's network use** (CLAUDE.md "ask before a network call"): the
  page loads zkillboard.com, and whatever that page loads itself (its images, ads and scripts).
  Vigil itself makes no call for it. Opening it is started by a click, so it is listed in
  PRIVACY.md but not gated by Online features (CLAUDE.md rule 13).

## Links that open it
| Where | What opens |
|---|---|
| Context window, LOCAL | a pilot (also one without stats) |
| Context window, HERE | CORPS SEEN HERE (a corporation), LAST KILLS (a kill), a J-space system's kills button |
| Travel window | a J-space kill badge (the system) |
| Trip window | a kill's zKillboard link |
| Settings › About | the zKillboard credit link (zKillboard's home page) |

The commands are `open_zkill`, `open_zkill_pilot`, `open_zkill_corp`, `open_zkill_kill` and
`open_credit("zkillboard")` (main.rs, credits.rs). Not covered: the exported trip report (a file
opened outside Vigil keeps normal links), and links to other sites (Discord, EVE University wiki,
EVE-Scout…), which stay in the default browser.

## The window
- **One window, reused.** A click shows that page in it, opening the window if needed. Clicks never
  open more windows. A click on a folded window unfolds it, and every click brings it on top of
  Vigil's other windows.
- **Opens only with a click** (owner, 2026-12-23): it does not reopen at the next start. Its × closes
  it; the next click on a zKillboard link opens it again.
- **Remembers its place and size** (`zkill_rect`). Default size 1100 × 760, minimum 420 × 300, like
  the mapper's.
- **Steps aside** with the overlay, and the show/hide hotkey hides it, like the mapper.
- **Movable and resizable while unlocked**; locked, it can't be moved or resized.
- **Not see-through**, and **takes the keyboard** when the pilot clicks into it.
- **Folds to its header** on a double click on the header, like the mapper. Folded, the page is
  hidden, not closed or reloaded.
- **Header strip** in Vigil's style: "ZKILLBOARD", `zkillboard.com`, ← back, ⟳ reload,
  ↗ open in browser, × close.
  - **↗ Open in browser** (owner's OK, 2026-12-23): opens the page shown now in the default browser,
    to keep or share it. Only its address is used, and only while it is on zkillboard.com.

## Security (must have), as for the mapper
1. **The remote page gets no access to Vigil**: no Tauri IPC, no commands, no events.
   - The page's web view label (`zkill-page`) is in no capability. The header has its own,
     `capabilities/zkill-bar.json`, by web view label (a capability by window would reach the page
     too).
   - The header's commands (`site_host`, `site_back`, `site_reload`, `site_fold`, `zkill_close`,
     `zkill_in_browser`) find their window from the calling web view's label and refuse any other.
2. **Navigation stays on `zkillboard.com` and `login.eveonline.com`** (zKillboard's own sign-in,
   owner's OK 2026-12-23), by https, exact host names.
   - Any other link or redirect (EVE Who, DOTLAN, …) is blocked in the window and opened in the
     default browser instead. Links that open a new window follow the same rule.
3. **No downloads.** Camera, microphone, notification, location and every other permission request
   is denied (reading the clipboard is left to WebView2's own question, as in the mapper).
4. **No developer tools** in release builds.

## How it is built
- `src-tauri/src/site.rs` builds both site windows (the mapper and this one) the same way: the
  window, its two web views, the navigation, new-window and download rules, the denied permissions,
  folding and layout. `mapper.rs` and `zkill.rs` each give their `Site`: labels, title, header page,
  data folder, sizes, and the allowed hosts.
- `zkill.rs`: `Page` (the addresses, from IDs), `open` (shows a page, unfolds, on top), `close`,
  `sync` (shown, hidden or closed with the overlay), `open_in_browser`.
- The page to show is kept in memory (`AppState.zkill_page`), never saved.
- The header is `src/zkill.html` with `src/mapper.ts` and `mapper.css`, shared with the mapper; the
  page says which it is (`data-site`).
- **Tests**:
  - `zkill.rs`: the addresses built from IDs; navigation only on zkillboard.com and EVE's sign-in
    (other sites, look-alike hosts and http go to the default browser); only its own header is its
    bar;
  - `site.rs`: no capability reaches the mapper page or the zKillboard page (none names a site
    window or page, uses a wildcard or allows a remote URL; each header has its own, by web view
    label);
  - `online.rs`: only `site.rs` may put an outside page in a window.
