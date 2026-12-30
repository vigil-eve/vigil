# Vigil — External Mapper window spec

Decided by the owner, 2026-12-13. Spec approved the same day; step 0 passed; built the same day
(this file follows the build).

## Why
The pilot copies probe scanner results in EVE, pastes them into their group's chain mapper (a
website: Wanderer, Pathfinder, Tripwire or another) and fixes connections there. The External
Mapper window shows that website inside Vigil's overlay, so there is no app to switch to.

## What it is, and is not
- A Vigil window that shows the **real mapper web page** at the URL the pilot gives in Settings.
  All the mapper's own tools work there: paste signatures, hole types, EOL, mass, notes. Any
web-based mapper works, including self-hosted ones at their own address: that is why the address
is a setting.
- **Vigil reads nothing from the page**, uses no mapper API and stores no mapper key. It only
  shows the page. The page's own sign-in (cookies) is kept in a data folder for this window only.
- **Not now (phase 2)**: any mapper API, map keys, sending Vigil's probe copies to the mapper, or
  mapper data on the travel window.
- **The owner's OK for this window's network use** (CLAUDE.md "ask before a network call"): the
  page loads the mapper site and EVE's sign-in pages. Vigil itself makes no call for it.

## Settings › 8 · External Mapper
New section after D-Scan. The order is 1 EVE sign-in, 2 Characters, 3 Overlay look,
4 Client Preview (added 2026-12-30, `CLIENT_PREVIEW.md`), 5 Voice, 6 Intel, 7 D-Scan,
**8 External Mapper**, 9 External Websites (added 2026-12-29, `EXTERNAL_WEBSITES.md`), 10 Fits,
11 Files and data, 12 About.

| Row | Type | Default | Notes |
|---|---|---|---|
| Mapper URL | text | empty | The address of the pilot's mapper (their map's link on Wanderer, their group's Pathfinder or Tripwire). Must start with `https://`; otherwise a short red line: "The address must start with https://". Saved on Enter. |
| (info) | info | — | "Vigil shows this page only; it reads nothing from it." |

Removed by the owner, 2026-12-14: the Open row (the main tile's MAP tab opens the window) and the
Sign out row (the pilot signs out on the mapper page itself).

## Opening it: the MAP tab on the main tile
- Changed by the owner, 2026-12-14: no longer in the gear menu (there is no gear menu now: the gear
  opens Settings and Quit is a corner button, `TILES.md`).
- A cyan **MAP tab** outside the main tile's **top** edge, **first** in the row of tabs, with the
  External Websites tabs after it (owner, 2026-12-30; until then a strip on the right edge, which
  is gone, with the room kept for it). Not in the icon grid; alt tiles never have it. Built like a
  website tab (36 px wide, an 8 px strip at rest), in its own cyan; it slides up a little on hover
  and shows MAP across; tooltip "External mapper". Full look and sizes: `TILES.md`, main tile
  item 9. With a client preview docked, it rides the unit's top edge (`CLIENT_PREVIEW.md`).
- A click opens the window, or closes it if it is open. The tab stays lit while it is open.
- **Shown only when a valid Mapper URL is set** (owner, 2026-12-14); with none, the main tile has
  no MAP tab and the website tabs start in its place. Emptying the URL removes it (and closes the
  window).
- Nothing else changes: what the window does and its security rules are as below.

## The window
- Four more windows are built the same way for the External Websites tabs (`EXTERNAL_WEBSITES.md`);
  this window is unchanged by them.
- **Remembers** whether it was open, its place and its size. It reopens at the next start, like
  the travel and context windows.
- **Movable and resizable while unlocked.** Locked (the main tile's lock): no moving, no resizing.
- **Steps aside** with the overlay (every client minimized, or EVE not in front with "Hide when
  EVE is not in front" on). The show/hide hotkey hides it too. While the pilot works in the
  mapper, Vigil is in front, so it stays.
- **Not see-through**: the page has its own background, and the opacity sliders don't apply.
- **Takes the keyboard** when the pilot clicks into it, unlike Vigil's other windows. A click on
  EVE gives focus back to EVE as usual.
- **Header strip** in Vigil's style: "EXTERNAL MAPPER", the site's host name (e.g.
  `wanderer.ltd`), ← back, ⟳ reload, × close. The header is Vigil's own local page; the mapper is
  a second, separate web view under it in the same window. See the choice below.
- **Folds to its header** on a double click on the header (owner, 2026-12-20), like the travel,
  context and trip windows, locked or not; a double click again unfolds it to the height it had.
  Folded, the mapper page is hidden, not closed or reloaded, so the map stays loaded and signed
  in; the window keeps its width and place, can still be moved by the header while unlocked, and
  can't be resized. The saved size stays the full one. The fold is for this window only: closing
  and reopening it, or restarting Vigil, opens it unfolded. Stepping aside and the hotkey keep it
  folded. The MAP tab still opens and closes it, and stays lit while it is open, folded or not.
- If the URL changes in Settings, the open window loads the new URL.
- **Sign-in kept between runs**: the window has its own persistent web data folder,
  `%APPDATA%\app.vigil.overlay\mapper-webview\`, separate from Vigil's other windows. Vigil
  has no sign-out button (removed 2026-12-14): the pilot signs out on the mapper page.

## Security (must have)
1. **The remote page gets no access to Vigil**: no Tauri IPC, no commands, no events.
   - The mapper web view's label (`mapper-page`) is in no capability. Vigil's capability lists its
     own windows by name, with no wildcard and no `remote` URL entry.
   - Tauri 2 also refuses IPC from any remote origin that no capability names.
   - **Checks**: a test reads every capability file and fails if one names `mapper-page`, uses a
     wildcard window, or has a `remote` entry. A live check runs in step 1: script in the mapper
     page tries Vigil's IPC and must be refused.
2. **Navigation stays on the mapper's host** (the Mapper URL's host name) **plus
   `login.eveonline.com`** (EVE's sign-in).
   - Any other link or redirect is blocked in the window and opened in the pilot's default
     browser instead.
   - Links that open a new window follow the same rule: allowed hosts load in the same window,
     others open in the default browser.
3. **No downloads.** No file pickers.
   - Camera, microphone, notification, location and every other permission request from the page
     is denied.
   - **Except reading the clipboard**: that is left to WebView2's own question to the pilot, so a
     mapper's "paste" button can still work (changed while building, 2026-12-13). Pasting with
     Ctrl+V needs no permission at all.
4. **No developer tools** in release builds.
5. **The URL is a setting, not a secret.** Cookies and tokens are never read by Vigil and never
   logged.

## CLAUDE.md rules
- **Rule 1** (no input to EVE): unchanged. The pilot pastes into the mapper page themselves.
- **Rule 6** (clipboard): unchanged. Vigil reads only copies made while an EVE window is in front;
  copies made in the External Mapper window are not EVE copies and are ignored.
- **A new line in CLAUDE.md** describes this window and what it may and may not do.

## Choices made (owner, 2026-12-13)
1. **Header strip: (a) a Vigil header and the mapper in one window.** There are two web views in
   one window: the header is Vigil's own page, and the mapper fills the rest. This uses Tauri's
   `unstable` feature switch for multi-webview windows (a switch, not a new dependency). The
   other option, Windows' own title bar, was not chosen.
2. **Camera, microphone and notification prompts are denied by a handler on WebView2's permission
   event.** This uses `webview2-com` as a direct dependency: Tauri already uses it, at the same
   version, so nothing new is downloaded.

## Step 0: the sign-in test, passed 2026-12-13
- **The test**: a temporary window (not committed) opened a self-hosted mapper in a Tauri
  web view with its own persistent data folder.
- **Sign-in**: the owner signed in with EVE inside the web view. It worked, and after a Vigil
  restart the window was still signed in (no new trip to EVE's login).
- **Sites**: the sign-in passed through only two hosts, the mapper's and `login.eveonline.com`,
  so the navigation rule above is enough.
- **Security**: script in the mapper page tried Vigil's IPC and was refused ("not allowed"), as
  the security rules require.

## How it is built
- **The window** (`src-tauri/src/mapper.rs`, built by `site.rs` like the zKillboard window,
  ZKILL_WINDOW.md) is made when opened and closed when closed, so nothing loads while it is shut.
  It has two web views:
  - `mapper-bar`: Vigil's own `mapper.html`, the header and a 4 px frame, the whole window;
  - `mapper-page`: the remote page, laid over the inside (30 px down, 4 px in).
- **Moving and resizing**: the header moves the window; the frame's edges and corners resize
  it. Both only while unlocked.
- **Folding**: `mapper.ts` detects the double click by hand, as `panel.ts` does (two left presses
  on the header within 400 ms and 6 px, not on a button: a press that starts a window drag never
  gives the page a `dblclick`), puts a `folded` class on the body (it hides the frame's edges) and
  calls `mapper_fold(folded)`. The Rust side (`mapper::fold`) does the rest: it hides the page web
  view, lifts the minimum height and sets the window to the header and its border
  (`folded_height`), remembering the full height; unfolding sets that height back, restores the
  minimum size, lays the page out with `page_bounds()` and shows it. A new window starts unfolded.
  `mapper_fold` refuses any caller but the `mapper-bar` web view (`may_fold`). It is checked in
  the command, not by a capability: giving Tauri an app command list would put all of Vigil's
  commands under it. The remote page can't call it either way (it has no IPC).
- **The header's permissions** come from its own capability, `capabilities/mapper-bar.json`,
  named by web view label. A capability named by window would reach the page too.
- **Stepping aside**: the log loop tells the Rust side when the overlay steps aside, and the
  window hides and shows with it. The hotkey hides it too.
- **A new address**: the window closes and opens again on it, so the navigation rule always
  uses the current host.
- **The header's commands** (`site_host`, `site_back`, `site_reload`, `site_fold`) are shared with
  the zKillboard window: each finds its window from the calling web view's label, and refuses any
  web view that is not a site window's header.
- **Tests** (`mapper.rs`, `site.rs`):
  - the URL must be https with a host;
  - the navigation rule;
  - the page's place inside the window;
  - the folded height, and that only a header page may fold its window;
  - **no capability reaches the mapper page** (nor the zKillboard page): no capability names a
    site window or page, none uses a wildcard, none allows a remote URL, and each header has its
    own, by web view label.
