# CLAUDE.md — Vigil

Vigil is a free desktop copilot overlay for EVE Online. It reads what EVE writes for the player
(log files, what the player copies to the clipboard) plus public data, then shows it on a
see-through overlay and speaks short callouts. It never touches the game.

## Hard rules (never break these)

1. **Never send input to an EVE client.** No keystrokes, clicks, mouse moves or messages to an
   EVE window. Bringing a client window to the front (a Windows focus change, like Alt-Tab) is
   the only allowed interaction with the client itself. Writing route waypoints through ESI
   (`esi-ui.write_waypoint.v1`, signed-in characters only, only for a route the user set or
   changed; it is also sent when the character reaches known space after setting it from a
   wormhole, comes out of a Thera/Turnur shortcut, when a shortcut in use closes, or when the
   camps change a detour the user asked for with AVOID) is allowed:
   it goes through CCP's servers, not the client window.
2. **Never read EVE's memory, cache folder, network traffic, launcher files or settings file
   contents.** Reading the *names* of files is fine; their contents are off-limits except for
   `Documents\EVE\logs` (Gamelogs, Chatlogs), or EVE's logs folder the user picks in the
   settings window (it must hold Gamelogs or Chatlogs).
3. **Never draw inside the game** (no hooks, no injection). The overlay is a separate window.
4. **No screenshots, captures or OCR of any EVE client.** One exception (owner, 2026-12-30):
   client previews drawn by Windows itself (DWM thumbnails, `docs/design/CLIENT_PREVIEW.md`):
   - the **whole** client, scaled, view only;
   - never cropped or zoomed to part of the EVE interface;
   - Vigil never reads, stores, logs or sends their pixels;
   - a click only brings that client to the front.
5. **Raw EVE logs never go into this repo.** Tests use `data/fixtures` only (invented names,
   real formats). Do not add real pilot, corp or channel names anywhere.
6. **Clipboard:** only process copies made while an EVE window is in front; never store raw
   clipboard text, keep only the parsed result; ignore Vigil's own clipboard writes.
7. **EVE sign-in is optional, per character** ("Sign in for extras"); everything must keep
   working without it. Desktop PKCE flow, no client secret anywhere. Tokens are stored in
   Windows Credential Manager only. Scopes, and only these: `esi-location.read_location.v1`,
   `esi-location.read_ship_type.v1`, `esi-location.read_online.v1`,
   `esi-ui.write_waypoint.v1`, `esi-characters.read_contacts.v1`,
   `esi-corporations.read_contacts.v1`, `esi-alliances.read_contacts.v1`,
   `esi-universe.read_structures.v1`. Never ask for more without asking the owner. Client ID
   and callback URL live in `config/esi_sso.json`, not in code; keep the client ID out of
   logs. Public, no-login ESI lookups are allowed.
8. **No AI services** (no LLM, no speech recognition, no live voice generation) in the app.
   Voice = pre-recorded clips played locally.
9. **Secrets** live in a local `.env` that git ignores. Never commit keys or tokens.
10. **Rykki's Guide site data ships with Vigil** in data/rykki, built only by
    tools/rykki/build_rykki_sites.py from the published guide, and credited in Settings › About ›
    Licences and THIRD_PARTY_NOTICES.md. It stays the first source for the wormhole sites it
    covers; the site guide in data/sites (EVE University wiki via expo-catalog, CC BY-SA 4.0) only
    fills the gaps. Neither file is edited by hand.
11. **External Mapper window** (docs/design/EXTERNAL_MAPPER.md, owner's OK 2026-12-13): it may only
    *show* the chain-mapper web page at the user's Mapper URL, with that page's own sign-in kept
    in its own web data folder. It may not read anything from the page, give the page any Tauri
    IPC (no capability may name its window or the `mapper-page` web view, and none may allow a
    remote URL), use a mapper API or key, or send Vigil's copies to the mapper. Navigation stays
    on the mapper's host and `login.eveonline.com`; other links open in the default browser. No
    downloads; camera, mic, location and notification requests are denied.
12. **Share links** (docs/design/SHARE.md, owner's OK 2026-12-16) carry only the analysis: never raw
    clipboard text, the sharer's name, the user's own characters, or blue, contact or friendly-tag
    status, shown or implied. Vigil makes no network call to share. The viewer page (`web/share/`)
    stores nothing, has no analytics or outside scripts, and may only call ESI (no zKillboard). Text
    pasted there is worked out in the browser; only a Local's names go to ESI.

13. **Network calls** (owner, 2026-12-16):
    - Every network call goes through the Online features gate and is listed in PRIVACY.md. A new
      call needs the owner's OK, a PRIVACY.md entry and a test, in the same commit.
    - Calls started by a click (sign-in, External Mapper, opening a link) are listed in PRIVACY.md
      but are not gated.

14. **Updates** (owner, 2026-12-16): signed and automatic, through the gate. Two addresses are fixed
    in every installed copy and must not change after the first release:
    https://github.com/vigil-eve/vigil/releases/latest/download/latest.json (updates) and
    https://vigil-eve.github.io/vigil/share/ (share links). The updater private key never enters the
    repo, the chat or any file Claude Code writes.

15. **zKillboard window** (docs/design/ZKILL_WINDOW.md, owner's OK 2026-12-23): every zKillboard link
    in Vigil opens its page in this window, built like the External Mapper's (site.rs). It may only
    *show* zkillboard.com pages whose address Vigil builds from an ID, with the page's cookies in its
    own web data folder. Like the mapper: it may not read anything from the page, give the page any
    Tauri IPC (no capability may name its window or the `zkill-page` web view), or take an address
    from a page. Navigation stays on `zkillboard.com` and `login.eveonline.com`; other links open in
    the default browser. No downloads; camera, mic, location and notification requests are denied.
    It opens only with a click, never by itself.

16. **External Websites windows** (docs/design/EXTERNAL_WEBSITES.md, owner's OK 2026-12-29): up to four
    websites the user sets in Settings, each opened by its own tab on the main tile, built like the
    External Mapper's (site.rs). Same rules as rule 11: only `https://` addresses with a host, read
    from the settings in Rust, never from a page; each window may only *show* its page, with its own
    web data folder (`site-N-webview`); no reading from the page, no Tauri IPC for it (no capability
    may name its window or a `site-N-page` web view); navigation stays on that address's host and
    `login.eveonline.com`; no downloads; camera, mic, location and notification requests denied.
    Opened by a click (not gated); reopens at start only while Online features is on.

If a request would break one of these, stop and say so.

## Stack

- Tauri 2: Rust core + TypeScript front end. Windows first; Mac and Linux later.
- Licence: AGPL-3.0-only. No outside contributions (no PRs accepted).
- Code adapted from MIT projects keeps their notice: Haruspex (d-scan/Local logic),
  EVEShipFit `esf-dogma-engine` (ship HP from a fit).

## Repo layout

```
config/esi_sso.json                     EVE sign-in client ID and callback URL (not secret)
config/links.json                       the Discord invite (start-up screen, Settings › About)
data/patterns/vigil_log_patterns.json   how to read every log line (the log reader's spec)
data/fixtures/                          sanitised sample logs + expected.json (test reference)
data/sde/                               CCP static data extracts (map, ships, d-scan, NPCs, intel words)
data/wormholes/                         wormhole systems and types (classes, statics, effects)
data/rykki/                             wormhole site details from Rykki's Guide
data/voice/                             the voice clips, Artaius and Odette (AGPL-3.0)
data/sites/                             site guide for PROBES (EVE University wiki, CC BY-SA 4.0)
web/                                    static pages for GitHub Pages: the home page (docs/WEBSITE.md); web/share/ shows share links;
                                        web/assets/vigil-tiles.gif is rebuilt by npm run demo:tiles (docs/TILES_GIF.md);
                                        web/guide/ is the setup guide, its pictures rebuilt by npm run demo:guide (docs/GUIDE.md)
tests/share/                            viewer tests (npm test) and the sample links Rust writes
tests/selfrep/                          self repair test fits and pyfa's numbers for them (tools/selfrep_pyfa.py)
PRIVACY.md                              what is sent where (also in Settings and the installer)
CODE_SIGNING.md                         code signing policy (SignPath Foundation)
THIRD_PARTY_LICENSES.html               every shipped crate and npm package with its licence (built by
                                        tools/build_licences.py; rebuild it after a dependency change)
.github/workflows/release.yml           a vX.Y.Z tag on main builds a DRAFT release (tools/release.py,
                                        .github/release-notes.md) and checks it on VirusTotal
                                        (tools/virustotal.py); the owner publishes it
.github/workflows/data-check.yml        weekly: rebuilds the two site files from their sources (tools/data_check.py);
                                        a change opens one pull request from the branch data-update
docs/GOING_PUBLIC.md                    GitHub security settings to turn on, now and at going public
docs/WEBSITE.md                         the website: how it is deployed and what to check when it changes
tools/                                  Python scripts that build/check the data files
```
App code (to come): `src-tauri/` (Rust), `src/` (TypeScript overlay).

## The log reader (milestone 1)

Follow `data/patterns/vigil_log_patterns.json` exactly:
- File formats, encodings (game logs UTF-8, chat logs UTF-16 with BOM), header `Listener:` line.
- Clean each message: remember the first `<color=0x...>` value, strip markup tags, turn
  U+00A0 into a space, collapse spaces.
- Try `patterns` **in order; first match wins**. A pattern with `colour` only matches when the
  remembered colour equals it.
- Rules block: under attack on any incoming damage; "Under attack" spoken once per fight; fight
  ends after 60 s with no incoming damage/scram/point/jam/neut; tile red holds 10 s after the
  last hit; effect lights hold 20 s; NEW SYSTEM when a Local change has no gate jump in the
  10 s before it; duplicate intel across clients within 5 s counts once.
- Tail files by polling (250–500 ms) with a byte offset per file. Do not rely on a file watcher.
  Ignore sessions older than 26 h.
- `tackle_seen` (other pilots tackling each other) is ignored.

**Tests:** the Rust tests must give the same result as `python tools/test_fixtures.py data/fixtures data/patterns/vigil_log_patterns.json`
(84 lines, every signal covered). Do not edit fixture files by hand: regenerate them with
`tools/make_fixtures.py`. Fixture files are byte-exact (CRLF, UTF-16): never let an editor
or git change their line endings.

## Milestones

1. Log reader, character tiles, callouts (placeholder sounds), start-up screen
2. Travel window
3. Context window with clipboard reading
4. Route tools and arrival briefing
5. Trip log and report

## Design reference (outside the repo)

The full design and every decision live in the owner's private design notes, not in this repo.
If CLAUDE.local.md exists, read it too (owner's local paths; never commit it). Read the relevant
decisions there before design work. When the design and a request disagree, ask the owner; do not
guess.

## Local data (not in the repo)

- Real logs for checks: the EVE logs folder. `tools/check_log_patterns.py` reads them and prints
  counts only; never copy log lines into code, tests or commits.

## Working style

- Before building any window, read docs/design/README.md and the matching spec; ask if no spec exists.
- Small commits with clear messages. Run the fixture test before committing reader changes.
- Plain English in user-facing text; calm, short callouts.
- data/sites/eveuni_sites.json is rebuilt only with tools/build_eveuni_sites.py, never edited by
  hand.
- data/rykki/rykki_sites.json is rebuilt only with its tool (tools/rykki), never edited by hand.
- The voice clips in data/voice are AGPL-3.0 like the code. They are replaced only by the owner's new
  recordings, never generated or edited by Claude Code.
- A Dependabot security pull request is reviewed like any change: read what it changes, run the
  tests, then merge it. Never merge one blindly.
- Ask before adding a dependency, a network call, or anything that runs at startup.
