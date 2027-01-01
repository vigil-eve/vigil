# Vigil — Settings window spec

Source: design canvas board "Settings window — revision 2" (private),
plus decisions made after it (2026-12-09 to 2026-12-13), and the window as built and approved
(2026-12-13): **what is built is the decision**, and this file follows it. Where the board and
this file differ, **this file wins**.

## Window
- Its own window, opened from the **gear** on the main tile (one click opens it, another closes it; the gear is lit while it is open). Free: movable, resizable, scrolls.
- About **92% opaque** dark background; the three opacity sliders do **not** apply to it.
- Left: a menu of the 12 sections (click jumps to the section), with "Changes apply at once." under it. Right: **one list**, no basic/advanced split.
- Header: "SETTINGS · VIGIL" and close × only. No Save button.
- Order: 1 EVE sign-in, 2 Characters, 3 Overlay look, 4 Client Preview (owner, 2026-12-30), 5 Voice, 6 Intel, 7 D-Scan, 8 External Mapper, 9 External Websites (owner, 2026-12-29), 10 Fits, 11 Files and data, 12 About.
- Rows that cannot work yet are real controls that save their value, marked **COMING SOON**.
- Not in settings on purpose: layout cycle, lock, travel/context toggles (they stay on the main tile).

Type key: **slider** (0–100%), **toggle** (on/off), **choice** (segmented buttons), **dropdown**,
**list** (chips with × and "+ add"), **button**, **info** (read-only text).

## 1 · EVE sign-in
Optional, per character ("Sign in for extras", CLAUDE.md rule 7): sign in / sign out for each
character, and what signing in adds. Everything works without it.

## 2 · Characters
Table, one row per character found in the logs (Listener header), no note under it:
| Column | Type | Notes |
|---|---|---|
| Character | info | name from the logs |
| Role | "MAIN" badge, or "set main" button | exactly one main; the main tile carries the extra buttons |
| Tile | toggle | show/hide this character's tile (default on); the main's tile always shows |

## 3 · Overlay look
| Setting | Type | Default | Notes |
|---|---|---|---|
| Tiles opacity | slider | 12% | decided |
| Travel window opacity | slider | 18% | decided |
| Context window opacity | slider | 18% | decided |
| No flashing | toggle | off | stops blinking outlines and pulses (photosensitivity); decided |
| Show / hide overlay | dropdown (hotkey picker) | Ctrl+Shift+V | presets Ctrl+Shift+V, Ctrl+Shift+H, Ctrl+Alt+V, Ctrl+Shift+F12, Off, plus **"Your own keys…"**: press Ctrl or Alt with a key, or an F key alone (Esc cancels). A key another program holds is refused and the old one stays. Vigil's own global hotkey; never sends anything to EVE |
| Hide when EVE is not in front | toggle | on | |
| Tile sizes | button RESET TILE SIZES | — | kept by the owner (2026-12-12) |
| Context window text size | button RESET TO 100% | — | kept by the owner (2026-12-12) |

## 4 · Client Preview
Added 2026-12-30 (owner); the previews themselves are in `CLIENT_PREVIEW.md`.
- Intro line: "Live pictures of your EVE clients, docked to their tiles."
- With previews Off, the other rows are greyed.
- A half-size sample of a unit (the main tile and its preview) at the side of the rows follows the
  choices (side, size, opacity).

| Setting | Type | Default | Notes |
|---|---|---|---|
| Client previews | toggle | **off** | "A live picture of each EVE client next to its tile." |
| Dock side | choice TOP / BOTTOM / LEFT / RIGHT | TOP | "For every pilot. Unlocked, a pilot's own arrows can override it." |
| Size | choice 75% / 100% / 125% / 150% | 100% | "Top and bottom: width as a share of the tile's. Left and right: always the tile's height. Scales with the tile." Greyed when the side is Left or Right |
| Opacity | slider 40–100% | 100% | "Of the preview only; the tile keeps its own look." |
| Zoom on hover | slider Off (1×) to 10×, steps of 0.5×; shows "Off" or "3×" | 3× | "Hover a preview to see it bigger, from Off up to 10×. It grows away from the tile, over its neighbours; nothing else moves." |
| Per-pilot changes | button RESET | — | "Sides and sizes set on the tiles while unlocked. Reset puts every pilot back on the settings above." Says how many pilots are changed; greyed when none |

No box under the rows: the ALWAYS box was removed (owner, 2027-01-01). The rule it described is
unchanged (CLAUDE.md rule 4, CLIENT_PREVIEW.md).

## 5 · Voice
| Setting | Type | Default | Notes |
|---|---|---|---|
| Voice | choice ARTAIUS / ODETTE, each with a ▶ preview button | **ARTAIUS** | decided 2026-12-12/13: two voices, user picks, default Artaius; applies at once; files per `docs/design/VOICE.md` |
| Spoken alerts | table (below) | — | no text under the title. Every alert keeps its visual cue on the overlay, whatever is chosen here (decided) |

**Spoken alerts table (decided by the owner 2026-12-13):** **every clip** has its own switch, set **separately for the MAIN character and for ALTS** (two toggle columns). "ALTS" applies to all non-main characters together. A ▶ button per row plays the clip in the chosen voice; the ▶ next to a voice plays "Under attack". Alerts for alts are spoken as "Alt" + the clip; same clip from several alts within 2 s is spoken once (see VOICE.md). One row per alert clip in the chosen voice's manifest (23 rows; the `alt` prefix and the `part` clips get none); a clip added to the pack later gets a row automatically, MAIN on, ALTS off. While sound is muted on the main tile, a red line says so (nothing plays, ▶ included). If the pack is missing, a red line names what is missing and the table is not shown.

| Clip | Says | MAIN | ALTS | Notes |
|---|---|---|---|---|
| under_attack | Under attack | on | on | said once when any damage starts, not repeated that fight |
| warp_scramble | Warp scrambled | on | on |  |
| warp_disruption | Warp disrupted | on | on |  |
| tackled | Tackled | on | on |  |
| ecm_jam | ECM | on | on |  |
| neuted | Neuted | on | on |  |
| warp_bubble | Bubbled | on | on |  |
| decloak | Decloaked | on | on | plays for decloak and cloak dropped |
| hold_full | Hold full | off | off |  |
| jumped | Jumped | on | off |  |
| new_system | New system | on | off |  |
| undocked | Undocked | on | off |  |
| docking | Docking | on | off |  |
| dock_denied | Dock denied | on | on |  |
| in_warp | In warp | on | off |  |
| regrouping | Regrouping | on | off |  |
| stopped | Stopped | on | off |  |
| out_of_ammo | Out of ammo | on | on |  |
| fleet_boss | You are fleet boss | on | off |  |
| update_fit | Update your fit | on | on | with the UPDATE FIT tile word (no fit for the ship; again every 60 s) |
| fit_updated | Fit updated | on | off | with the FIT UPDATED tile word |
| update_ready | Update ready | — | — | with the UPDATE READY tile word (main tile only; owner, 2026-12-29). Tile word on, no voice: there is no clip yet. Spoken only once the owner records `update_ready.mp3` in both voices and lists it in their manifests (a listed clip that is missing turns that voice off) |
| intel_hostiles | Hostiles | on | on | intel report, said with its distance (owner, 2026-12-13) |
| intel_clear | Clear | on | off | a clear that ended a hostile report, with its distance (owner, 2026-12-13) |

Defaults: as in the table (decided 2026-12-13). Switches saved before the voice pack (9 alerts) were carried into both columns.

| Setting | Type | Default | Notes |
|---|---|---|---|
| Output device | dropdown | system default | "System default" plus the PC's audio outputs |
| Volume | slider | 70% | |
| Ear | choice LEFT / BOTH / RIGHT | BOTH | keeps Vigil apart from comms |

## 6 · Intel
No COMING SOON tags (owner, 2026-12-13); until intel reading is built these rows only save their values.

| Setting | Type | Default | Notes |
|---|---|---|---|
| Intel channels | list, "+ add channel" menu | empty (user picks) | chats whose messages count as intel; decided. The menu lists the channels in EVE's Chatlogs folder from the file names only (logs written in the last 30 days; Local left out) |
| Danger zone | dropdown (jumps) | **5 jumps** | decided 2026-12-09; reports farther than this from all characters stay quiet |
| Clear words | list | clr, clear, nv | |
| Ignore words | list | status, ? | |
| Silenced systems | list | empty | |

## 7 · D-Scan
| Setting | Type | Default | Notes |
|---|---|---|---|
| Friendly tags | list (corp/alliance names) | empty | never flagged as danger |

## 8 · External Mapper
Added 2026-12-13 (owner); the window is in `EXTERNAL_MAPPER.md`.
| Setting | Type | Default | Notes |
|---|---|---|---|
| Mapper URL | text (SET / CHANGE, then type or paste; Enter saves, Esc cancels) | empty | the chain mapper's address. Must start with `https://`, else the red line "The address must start with https://" and nothing is saved. Emptying it closes the window |
| (info) | info | — | "Vigil shows this page only; it reads nothing from it." |

## 9 · External Websites
Added 2026-12-29 (owner); the tabs and windows are in `EXTERNAL_WEBSITES.md`.
- Info line: "Up to four websites, each opened by its own tab on top of the main tile, in a window like the External Mapper. A website with no address has no tab. Vigil shows these pages only; it reads nothing from them."
- A preview of the main tile's top edge with the tabs that will show (slid out, with their letters): the MAP tab first while a Mapper URL is set (owner, 2026-12-30), then the websites.
- Four entries, "Website 1" to "Website 4", each saved on its own (checked in Rust):

| Setting | Type | Default | Notes |
|---|---|---|---|
| Address | text (SET / CHANGE, then type or paste; Enter saves, Esc cancels) | empty | must start with `https://` and have a host, else the red line "The address must start with https://" and nothing is saved. Emptying it removes the tab and closes its window |
| Tab letters | text (SET / CHANGE; Enter saves, Esc cancels) | empty | capitals as typed, letters and digits only, at most 3. Blank: the host's first three letters or digits (without `www.`), shown with "(from the address)" |
| Tab colour | 8 swatches (cyan, green, amber, red, violet, blue, pink, grey) | Website 1 cyan, 2 green, 3 amber, 4 violet | the chosen swatch has a white outline |
| (status) | info | — | "Tab shown" (green); "No address: no tab on the main tile" (grey); "The address must start with https://" (red); "Tab shown, letters from the address until set" (amber) |

## 10 · Fits
| Setting | Type | Default | Notes |
|---|---|---|---|
| Assumed skill level | choice III / IV / V | IV | used for shield/armor/hull estimates from a copied fit |

## 11 · Files and data
| Setting | Type | Default | Notes |
|---|---|---|---|
| EVE log folder | info path + CHANGE button | auto-detected (Known Folder API for Documents) | show "✓ found automatically · Chatlogs and Gamelogs present" or an orange problem |
| Trip log folder | info path + CHANGE button | app data folder `Vigil\trips` | |
| Exports folder | info path + CHANGE button | `Documents\Vigil\exports` | kept by the owner (2026-12-12) |
| Clear data | button CLEAR TRIP LOG (orange) | — | confirmation dialog; cannot be undone. The trip in progress stays. CLEAR PILOT MEMORY removed: pilot memory dropped (owner, 2026-12-13) |
| Website sign-ins (owner, 2026-12-29) | button CLEAR WEBSITE SIGN-INS (orange) | — | confirmation dialog; cannot be undone. Closes the four External Websites windows and deletes their web data folders. The External Mapper's and zKillboard's are left alone (`EXTERNAL_WEBSITES.md`) |

Each changed folder also has a DEFAULT button. The EVE log folder takes effect at the next start.

## 12 · About
| Setting | Type | Notes |
|---|---|---|
| Version | info | e.g. "0.1.0"; under the label, "Site guide: expo-catalog b7abf601 (2026-11-30)" from the file (owner, 2026-12-16) |
| Update (owner, 2026-12-29) | button RESTART NOW | only while a downloaded update waits: under the label, in green, "0.1.9 is ready. It installs when you quit Vigil." RESTART NOW closes Vigil, installs it and starts Vigil again (as an install at start). If it fails, the error shows in red under the label and Vigil keeps running. With no update waiting, the row is not there |
| Online features (owner, 2026-12-16) | toggle, **on by default** | under the label: "Looks up pilots, kills and Thera connections online, and checks for updates. Off: Vigil works only from your logs and copies, and nothing leaves your PC." Takes effect at once. See "Online features" below |
| Privacy (owner, 2026-12-16) | button VIEW | shows `PRIVACY.md` in the window, from the copy built into Vigil (no network, no browser). The file is also installed next to the app, and the installer shows a short version on its licence page (`src-tauri/installer/privacy-and-licence.txt`) |
| Setup guide (owner, 2026-12-20) | link | "Installing, the settings and everyday use, on Vigil's website"; the address `vigil-eve.github.io/vigil/guide` opens https://vigil-eve.github.io/vigil/guide/ in the default browser (`src-tauri/src/credits.rs`) |
| Discord (owner, 2026-12-16) | link | the invite from `config/links.json` (`STARTUP.md`); opens in the default browser. No invite set: no row |
| Licences and acknowledgements (renamed by the owner, 2026-12-15) | button VIEW | the owner's text (2026-12-13): Vigil © 2026 Flaille, AGPL-3.0-only, source at github.com/vigil-eve/vigil; adapted code (Haruspex, EVEShipFit) MIT, full notices in THIRD_PARTY_NOTICES.md (shipped with Vigil); Inspiration: thanks to EVE-O Preview and EVE-X-Preview, whose projects inspired the client previews, no code from either used (owner, 2027-01-01); game data (SDE, ESI) under the Developer License Agreement; data and services credited (zKillboard, EVE-Scout, EVE Apex, Rykki's Guide by Rykki Atruin, modified by Karr, updated by Nolak, maintained by Grubu, anoik.is, Wanderer); the site guide: EVE University wiki via expo-catalog, CC BY-SA 4.0, not covered by the AGPL (owner, 2026-12-16); voice clips made with ElevenLabs, part of Vigil under the same AGPL-3.0 licence as the code (owner, 2026-12-16); the font, Barlow Semi Condensed, SIL Open Font License 1.1 (owner, 2026-12-16); Discord's trademark line (owner, 2026-12-16); other libraries in the licences file that comes with Vigil, THIRD_PARTY_LICENSES.html (built by `tools/build_licences.py`), whose name is a button that opens the bundled copy in the default browser. Each source, code repo and service named is a **link** (its name or address) that opens in the default browser (zKillboard's in the zKillboard window, ZKILL_WINDOW.md); only the addresses listed in `src-tauri/src/credits.rs` can open |
| Fenris Creations notice | button VIEW | the full notice (owner's text, 2026-12-13): © 2026 Fenris Creations (formerly CCP hf.); trademarks of Fenris Creations and CCP hf.; game data under CCP's Developer License Agreement; Vigil is independent and fan-made, not affiliated with, endorsed by or supported by Fenris Creations. The start-up screen footer carries the short version |

### Online features
Decided by the owner, 2026-12-16. One switch for every network call Vigil makes by itself. Every request goes
through one gate in the Rust core (`src-tauri/src/online.rs`), which refuses while the switch is off.
The gate also refuses any address whose host is not in its list, and each host in the list is in
`PRIVACY.md`.

- **Covered:** ESI lookups (names, IDs, affiliations, kills, jumps); zKillboard (kills, stats, danger,
  camps); EVE-Scout; the update check and download; and for a signed-in character: online, docked, ship,
  contacts, structure names, refreshing its sign-in, and **sending routes to EVE** (also sent without a
  click when a shortcut closes or a camp changes the detour).
- **Not covered**, because the pilot starts them with a click: signing in and out with EVE, the External
  Mapper and External Websites windows, links that open in the browser. SHARE and COPY SUMMARY make no call.
- **The External Mapper and External Websites windows do not reopen by themselves** at the next start
  while the switch is off: no click, no call.
- **Switched off**, at once and without a restart: the numbers, threat levels and shortcuts already
  shown are forgotten, and an answer still on its way is thrown away. A signed-in character keeps its
  sign-in, but its docked state and ship are forgotten. No error sounds or repeated messages.
- **Switched on again:** everything is asked again, the latest Local copies included.

What each window shows while it is off: `STARTUP.md`, `CONTEXT.md`, `TRAVEL.md`, `TILES.md`, `SHARE.md`.

### Updates
Built 2026-12-16 (`src-tauri/src/updater.rs`). Signed and automatic; no switch of its own.
- **Check:** at start-up and every 4 hours, from `latest.json` on GitHub Releases. The address is fixed in
  every installed copy: it must not change after the first release (CLAUDE.md rule 14).
- **Online features off:** no check and no download, and a download in progress stops. Switched on again:
  a check at once. Every request goes through the gate; Tauri's updater plugin makes none itself.
- **Download:** in the background, with nothing shown. Kept only if the signature is right, and made for
  the version it announces.
- **Ready** (owner, 2026-12-29): within 5 s of a verified download being saved, Rust sends
  `vigil-update-ready` with the version only (null once nothing waits); `update_waiting` gives it to a
  window that opens later. Then:
  - the main tile shows **UPDATE READY**, "0.1.9 · installs when you quit Vigil" (`TILES.md`), once,
    then at most every 4 hours while it waits, never during combat;
  - the power button gets a small green dot, tooltip "Quit Vigil · installs 0.1.9";
  - Settings › About shows the Update row with RESTART NOW.
- **Install on quit** (owner, 2026-12-29): YES in the power button's "Quit Vigil?" with an update waiting
  hides all Vigil's windows, waits half a second (the mapper and website windows save their sign-ins),
  takes the update out of its folder, checks the signature again and runs the installer **without
  starting Vigil again** (the plugin's `restart_after_install(false)`: the installer gets no `/R`). Its
  small progress bar shows, then nothing. With no update waiting, quit is as before. Only this quit
  installs: a Windows shutdown, log-off, restart, crash or killed process never calls it (there is no
  tray icon and no shutdown handler), so an update then waits for the next start.
- **Install at start:** an update still waiting is installed at the next start, before the start-up
  screen: a small progress bar, then the new version opens by itself. RESTART NOW does the same.
- This makes no request, so it also happens with Online features off. Both kinds of install remove the
  waiting files first, so whichever comes first installs and an installer that fails is not tried again
  until the next check downloads it again (the failure is written to Vigil's log).
- **After it:** the start-up screen says "Updated to X.Y.Z" once (`STARTUP.md`).
- **Per user:** the installer is NSIS, for the current user only, so no admin rights and no Windows (UAC)
  question. There is no MSI.
- Development builds never update themselves, and neither does a build without the public key.

## Removed on purpose (do not add)
Colour-blind palette; spoken label per character; live intel page section; automatic-updates switch;
any payment / trial / ISK credit settings. Removed by the owner 2026-12-13: placement mode (the lock
button on the main tile does it), voice Mode (SILENT / TACTICAL / COPILOT), the Quick mute row (the
sound icon on the main tile is enough), the Clipboard reading notice (reading itself is unchanged:
EVE copies only, raw text never kept), the Known wormhole groups row (the list comes with Vigil's
updates and is always on, see `WH_GROUPS.md`; no user entries), the Open and Sign out rows in External Mapper (owner, 2026-12-14: the cyan MAP tab on the main
tile opens the window; signing out is done on the mapper page itself), the Updates row in About (the
version shown there tells the user; updates still come, signed and automatic; the Update row of
2026-12-29 shows only while an update waits). Removed 2026-12-16
(owner): the `sites_path` setting (a Rykki's Guide file on the PC), because the guide's data ships with
Vigil; an old settings file that still has it loads normally.

## Persistence
All settings saved locally (app config dir), applied immediately on change.
