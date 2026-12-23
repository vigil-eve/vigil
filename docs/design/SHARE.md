# Vigil: share links spec

Source: the owner, 2026-12-16 (spec approved the same day). **Both levels are built.** There is no board
image. What is built is the decision, and this file follows it.

Goal: share a D-SCAN or LOCAL analysis as a link that anyone can open in a browser, without Vigil.
- **Level 1:** Vigil makes the link; a static web page (the **viewer**) shows it.
- **Level 2:** the same page also makes links from a pasted d-scan or Local.

## What a link may carry
A link carries **only the analysis**. It never holds:
- raw clipboard text, or anything from the logs;
- the sharer's character name;
- the pilot's own characters: they are dropped from the Local list **and from every count**. "Own"
  means every character Vigil knows: from the logs, the tiles and the sign-ins;
- BLUE, contact or friendly-tag status, shown or implied (next section).
- why a pilot has no kill stats. Vigil does not ask zKillboard about pilots in the sharer's
  corporation or alliance (CONTEXT.md, LOCAL). In a link they are "no stats", exactly like the
  pilots past the first 50: the link is the same, byte for byte, whichever the reason (owner,
  2026-12-23; test `a_corp_or_alliance_mate_is_shared_like_a_pilot_past_fifty`).

### Blue pilots: no trace
Leaving out the BLUE chip is not enough, because Vigil treats blues differently in three other
places. For a link, the list is worked out again as if nobody were blue:

| In Vigil's window | In the link |
|---|---|
| a blue is never DANGER | DANGER follows kills and danger % alone |
| a blue is never WH | WH follows the built-in group list alone |
| blues are listed after the others | one order for all: most dangerous first |

So the counts in a link can differ from the sharer's own window ("5 dangerous" against "4"). This is
the one exception to "the viewer shows exactly what the sharer saw".

### What a link still reveals
- Who was in Local, the scan time, and the system unless hidden.
- With "hide system" on, the wormhole note is left out too. "Tackle gang" (wormhole) and "Gate camp"
  (known space) still tell the two kinds of space apart.
- A d-scan cannot tell whose ships are whose: the pilot's alts in space are counted as ships.
- An own character Vigil has never seen cannot be recognised, so it would be shared as a pilot.

## In Vigil: the D-SCAN and LOCAL tabs
A row at the top right of the tab: **SHARE**, the **hide system** toggle, **COPY SUMMARY**.
- SHARE copies the link; the window's cue shows "✓ LINK COPIED" for about 4 s. COPY SUMMARY shows
  "✓ SUMMARY COPIED".
- "hide system": setting `share_hide_system`, remembered, default off.
- LOCAL: both wait until the lookups have finished ("Looking up…" in the tooltip).
- While ESI or zKillboard is still being asked, only "hide system" works.
- If the clipboard is busy: "NOT COPIED, TRY AGAIN".
- No copy in the tab: the row is not shown. A grey copy (from an earlier system) can be shared; it
  keeps its own system and time.
- **No network call.** Rust builds the link and writes the clipboard, so Vigil is the clipboard's
  owner and its watcher ignores the copy. (The web view cannot do it: the window never has focus, and
  the copy would belong to another process.)

### Summary line
Plain text, one line, never naming the system:
- `Vigil d-scan: 14 ships · tackle gang · HIC ×1, Loki ×2, Guardian ×2 · DANGER`
- `Vigil Local: 23 · 4 dangerous · 6 in WH groups · biggest: [TICK] ×9`

D-scan: at most 5 hulls, in the order of SIGNALS OF INTEREST, then "+N more". HIC and DICTOR use the
chip, the others the hull's name. Threat: HIGH is written DANGER, then "medium threat", "low threat".
Parts that are zero are left out. Local uses the link's counts (no own characters, no blue effect).

## The link
`https://<viewer>/share/#v1.<kind>.<data>`, with kind `d` (d-scan) or `l` (Local).
- The browser never sends what follows `#` to a server.
- `<data>`: compact binary, compressed (raw deflate), then base64url without padding.
- Numbers are varints. Words are sent as codes (fleet type, assessment lines, signals, conditions),
  and each viewer version keeps the words of every format version. Wormhole or known space is read from
  the system's ID. A new format is `v2`; `v1` keeps
  working.
- **Limit: 1,800 characters for the whole link.**

| Part | Content |
|---|---|
| Both | flags, scan time (EVE time, to the minute), system ID unless hidden |
| D-scan | ships, other objects, drones, fighters, structures, wrecks, NPCs; ships per role; per signal its hulls (type ID, count); conditions with counts; fleet type; assessment lines with their numbers; threat |
| Local, totals | pilots, dangerous, in WH groups, names ESI does not know, pilots without kill stats |
| Local, groups | corporations and alliances: ID, ticker, name, pilots in all |
| Local, pilots | ID, name, corporation, alliance, kills, danger %, flags DANGER, WH and "no stats" |

- A name ESI does not know is counted ("2 names not found"), never written: it is only clipboard text.
- **Tickers are always in the link:** `/universe/names/` does not return them.

### When a Local is too long
Steps, in order, until it fits:
1. everything, names included;
2. without pilot names (the viewer asks ESI);
3. without corporation and alliance names either (the viewer asks ESI);
4. the most dangerous pilots only, then "+N more pilots"; groups past the 8 biggest are merged into
   "Others". The totals at the top stay complete.

With the invented test pilots: names fit up to about 50 pilots, and about 95 pilots fit without names. A
d-scan with too many different hulls keeps the most numerous of each signal, then "+N more".

## The viewer: `web/share/`
- Static HTML, CSS, JS and a small JSON. No server, cookies, storage, analytics or outside fonts and
  scripts. Barlow comes from our own copy, with its licence file.
- Same sections, words and colours as the context window (`CONTEXT.md`), on phone and desktop. It has a
  solid background. Pilots open zKillboard (plain links, no referrer).
- Top: D-SCAN or LOCAL, the system if present, "Scanned 19:42 EVE · 12 min ago". After a day, the date
  is shown too.
- **Names:** ship names from `ships.json` and system names from `systems.json`, made from `data/sde` and
  `data/wormholes` by `tools/build_share_data.py` (run it again when that data changes). Missing pilot, corporation and alliance names come from ESI
  `/universe/names/`, only when the link lacks them. If ESI does not answer: "Pilot 12345". The
  page names itself to ESI as "Vigil share viewer" (`X-User-Agent`).
- **Broken link:** "This link is incomplete or damaged", ask for it again. **Newer format:** "This link
  was made with a newer Vigil", reload the page. **No link:** a short explanation. Never a crash.
- **A link is untrusted input:** text is only ever written as text, never as HTML; counts and lengths
  are checked; unpacking stops at 64 KB.
- Content Security Policy (meta tag): `default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
  img-src 'self'; font-src 'self'; connect-src 'self' https://esi.evetech.net; base-uri 'none';
  form-action 'none'`.
- Footer: "Made with Vigil — free EVE copilot" (link to GitHub Releases), the Fenris Creations notice,
  "This page stores nothing; the data is in the link."
- Open Graph tags: title "Vigil share" and a generic description. Discord cannot see the content.
- Unpacking uses the browser's own `DecompressionStream`; no library.

## Hosting
- GitHub Pages, published from `web/` by `.github/workflows/pages.yml`. The job runs **only when the
  repository is public** (`if: ${{ !github.event.repository.private }}`). The owner also has to turn Pages on
  in the repository's settings (source: GitHub Actions).
- `web/index.html` at the root only points to GitHub for now; the user guide goes there later.
- The viewer's address is `https://vigil-eve.github.io/vigil/share/` (owner, 2026-12-16), in
  `config/share.json`. **It must not change after the first release:** every
  link already posted would stop working.
- Dev builds make links to a local static server instead: `npm run share`, then
  `http://localhost:1430/share/`.

## Level 2: make a share without Vigil
Built 2026-12-16. On the same page, "Paste your d-scan or Local": open when the address holds no link,
folded under the analysis otherwise. It says what it recognised before anything happens; probe scans,
fits and other text are refused in plain words. Once analysed, the text is cleared from the box.
- **The result is a normal link**, put in the address bar and shown like any other. Every link on the
  page has **SHARE** (copies the address) and **COPY SUMMARY** (the same line as Vigil's).
- **D-SCAN:** `crates/share-wasm` is Vigil's own analysis (`crates/copies`) and link code
  (`crates/share`) compiled to WebAssembly, so a pasted d-scan gives the very link the app makes. The
  text never leaves the browser.
- **System:** optional, with suggestions. When it is given it decides between wormhole and known space;
  otherwise the pilot picks (wormhole by default).
- **LOCAL:** the names are sent to ESI when the button is pressed, and the page says so first. Then
  affiliations, names and tickers (3 calls at once, the 150 biggest groups). If ESI is busy or down, it
  stops and shows what it has. WH tags come from `wh_groups.json` (IDs only).
- The page cannot know which pilots are the user's own: each one has a **×** that takes it out of the
  link and the counts, with a reminder above the list. Only whoever made it sees the ×.
- **zKillboard: left out (owner, 2026-12-16).** The web Local shows pilots, corporations, alliances and WH
  tags, and says "Danger stats are only in links made with Vigil." The check behind that is below.
- The policy gains `'wasm-unsafe-eval'`, which lets the page run WebAssembly; scripts still only come
  from the page itself.
- `web/share/vigil.wasm` (about 160 KB to download, only when something is pasted) is not committed:
  `npm run wasm` and the Pages workflow build it. It needs `rustup target add wasm32-unknown-unknown`.

### zKillboard from a web page, checked 2026-12-16
Source: zkillboard.com/api/docs/ and test requests.
- **Allowed from a web page:** yes. The documentation says its answers carry "a wildcard CORS header for
  browser-based clients", and the statistics answer had it. The short address
  (`/stats/characterID/ID/`) redirects without that header, so a page must ask for `…/ID/kills/`.
- **Rate limits:** no number is published for statistics. It asks clients to space requests, avoid
  bursts, cache answers and honour `Retry-After`. (Its "15 requests a second" is for another service,
  R2Z2.) Statistics are cached for 10 minutes on its side.
- **User-Agent:** it asks for a descriptive one with a maintainer or project address. **A web page cannot
  reliably set it**; zKillboard would see the visitor's browser, and the page's address as origin.
- **Cost:** one request per pilot, so a Local of 80 is 80 requests from the visitor's own connection.

## Tests
Rust: `cargo test` (`crates/share`, `src-tauri/src/share.rs`). Viewer: `npm test`, on the sample links that
the Rust tests write to `tests/share/samples.json`.
- Encode and decode give the same analysis, for both kinds; the JavaScript decoder reads the same sample
  links as the Rust code and knows the same words.
- A link never passes 1,800 characters, for Locals of 1 to 1,000 pilots and the worst d-scan; totals stay
  complete when pilots are left out.
- Own characters never appear in a link, and it is **identical, byte for byte, with and without blues**
  (contacts, own corporation, friendly tags). The same goes for the summary line.
- The sharer's name and the item names of a d-scan never appear.
- Damaged, cut, oversized and newer links give a message.
- A d-scan pasted on the page gives the same link, character for character, as Vigil; the summary lines
  match too.
- A pasted Local with a simulated ESI: normal, busy and unreachable.
- All names and IDs in the tests are invented (CLAUDE.md rule 5).

## Online features off
Owner, 2026-12-16 (`SETTINGS.md`). SHARE makes no network call, so it keeps working. A Local copied while
the switch is off is shared by names only, marked as not looked up, so nobody reads it as "no danger".
