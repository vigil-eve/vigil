# Vigil — Context window spec

Source: design canvas board "Context window — draft" (private), milestone 3 and 4 decisions (2026-12-10 to 2026-12-13),
and the window as built (started 2026-12-13: **what is built is the decision**, and this file
follows it). Where the board and this file differ, **this file wins**.

## Window
- Its own window, opened and closed from the main tile's context button. Movable and resizable
  while unlocked; remembers whether it was open, its place and size.
- Background opacity: Settings › Overlay look › Context window opacity (default 18%).
- Text size: −, %, + in the header, or Ctrl + mouse wheel (60% to 200%; % resets to 100%). Also
  Settings › Overlay look › RESET TO 100%.
- Header: "· CHARACTER · SYSTEM" for the character shown. After a copy, a cue for about 4 s:
  "✓ D-SCAN READ", "✓ LOCAL READ", "✓ PROBES READ". A copied fit shows
  "✓ FIT → CHARACTER · SHIP" (or "FIT NOT RECOGNISED") for about 3 s and goes to the tile,
  not to a tab.
- Footer: where the content comes from (see each tab).
- Steps aside with the overlay (every client minimized, or EVE not in front with "Hide when
  EVE is not in front" on).

## Tabs: HERE · D-SCAN · LOCAL · PROBES · INTEL
- Each tab shows its age: HERE "NOW" for the first minute after arrival, then the time since
  arrival; the others the time since their copy ("0:12", "3:40", "1h05"). An empty tab is dim.
- **Which character:** the one who made the newest copy; before any copy, the main.
- A new copy opens its tab.
- When that character changes system, the window goes to HERE and the copies from the old system
  turn grey, with "Copied in SYSTEM: CHARACTER has jumped since."
- One copy per character and kind is kept (the newest). Only copies made while an EVE window is
  in front are read; raw clipboard text is never kept (CLAUDE.md rule 6).
- An empty tab says what to copy in EVE (click the results, Ctrl+A, Ctrl+C).
- **D-SCAN and LOCAL** start with a row at the top right: **SHARE**, "hide system" and **COPY SUMMARY**
  (owner, 2026-12-16). The link carries the analysis only: never the pilot's own characters, nor who is
  blue, so its counts can differ from this window. Rules: `SHARE.md`.
- **INTEL** is not a copy (milestone 6, owner 2026-12-13): it is for all characters, never opens by
  itself, and its age is the newest report's. Its rules are in `INTEL.md`.

## HERE: arrival briefing
Footer: "Arrival briefing · from the logs on every system change".
1. System name, with class and effect (J-space) or security and region (known space).
2. **THREAT** box: DANGER / ACTIVE / QUIET / UNKNOWN with its reasons. The rule (decided
   2026-12-11) is in `crates/threat`:
   - **DANGER:** a counted kill in the last 30 min, or a dangerous non-blue pilot in Local whose
     group killed here in the last 2 h.
   - **ACTIVE:** counted kills in the last 2 h, or dangerous non-blue pilots in Local.
   - **QUIET:** zKillboard's system query answered and none of the above.
   - **UNKNOWN:** no answer from zKillboard yet (a kill from its live feed is enough to show
     ACTIVE or DANGER before that).
   - **Kills come from two zKillboard sources** (owner, 2027-01-01), one entry per killmail:
     - its system query, the last 2 hours, asked again after its max-age (1 hour; 2026-12-19; its
       CDN gives the same answer until then). A failure is asked again after 5 minutes;
     - its live feed, R2Z2 (NETWORK.md): a new kill in a system a character is in shows **within
       seconds of reaching zKillboard**, through the same rules. Kills reach zKillboard a few
       minutes after they happen (about 4 minutes in the middle when measured, 2027-01-01), so
       that is how late the threat level is now, instead of up to an hour.
   - A kill counts when a player attacked and not every attacker is on the pilot's side.
   - A Local copy counts when it is from this system and under 15 min old.
3. **CORPS SEEN HERE · LAST 2 H**: corporations with counted kills here (ticker, name, alliance,
   kills here, danger %, total kills, "IN LOCAL n"); **LAST KILLS**: newest counted kills. A click
   opens it in the zKillboard window.
4. Kills:
   - **J-space:** zKillboard 1H / 6H, with a red "HOT · KILLS IN LAST HOUR" chip when the last
     hour has kills. A click opens the system in the zKillboard window.
   - **Known space:** ESI's last hour: deaths, NPC kills, jumps.
5. "CHARACTER is docked in STATION" for a signed-in character that ESI shows docked.
6. **STATICS** (J-space): "code → destination" chips.
7. **EFFECT · NAME**: the effect's modifiers for the class ("Strength for this class is not
   known." for C13, Thera, Drifter).
8. **SYSTEM**: constellation, sun, planets (count and types), moons.
9. **YOUR CHARACTERS HERE**: the pilot's other characters in this system, when each arrived,
   docked or not.

## D-SCAN
Footer: "Copied by CHARACTER … ago in SYSTEM · parsed on this PC, no network". The rules are
adapted from Haruspex (MIT, notice in `crates/copies/src/dscan.rs`) and sorted with CCP's static
data.
1. "N ships on scan · M other objects", then drones, fighters, structures, wrecks, NPCs when any.
2. **Roles** (bars with count and %): COMBAT, RECON, LOGI, HAULER, OTHER.
3. **SIGNALS OF INTEREST**, most threatening first. Each line has a chip and a label, then the
   hulls with counts, most first. A hull is listed once, in the first group that takes it.

   | Chip | Label | Colour | Hulls |
   |---|---|---|---|
   | BLOPS | Black Ops | red | Black Ops |
   | CAPITAL | Capital | red | carriers, supercarriers, dreads, titans, FAX |
   | HIC | Heavy Interdictor | red | Heavy Interdiction Cruisers |
   | DICTOR | Interdictor | red | Interdictors |
   | T3C | Strategic Cruiser | amber | Strategic Cruisers |
   | RECON | Force Recon | amber | Force and Combat Recon Ships |
   | COMMAND | Command Ship | amber | Command Ships |
   | COVERT | Covert Hunter | amber | Covert Ops, Astero, Stratios |
   | **COMBAT** | **Combat ships** | **amber** | **every other combat hull** (owner, 2026-12-13) |
   | LOGI BS | Logistics Battleship | low | Nestor |
   | LOGI | Logistics | low | Logistics, Logistics Frigates |

4. **FIELD CONDITIONS**:
   - red: combat probes ("someone may be hunting"), bubble probes ("a bubble is up"), cyno
     ("capitals can jump in");
   - amber: anchored bubbles;
   - low: tractor units (with or without wrecks), core probes.
5. **ASSESSMENT**: the fleet type (capital escalation, black ops drop, gate camp in known space or
   tackle gang in J-space, wormhole hunter gang, cloaked hunter, doctrine fleet with or without
   EWAR, nano roam, industry or PvE, else "No clear pattern"), the size line, the logistics
   ratio, and the threat level.

## LOCAL
Footer: "Copied by … · names checked through public ESI and zKillboard". Lookups (approved
2026-12-10):
- ESI `/universe/ids/`, `/characters/affiliation/`, `/universe/names/`, and
  `/corporations/{id}/` and `/alliances/{id}/` for tickers;
- zKillboard stats for the first 50 pilots in the copied order (owner, 2026-12-23, down from 100),
  one at a time through Vigil's shared zKillboard queue, their starts 0.5 s apart (a new 50-pilot
  Local takes about 25 s), kept 1 hour (zKillboard's max-age). While zKillboard asks Vigil to
  wait, the pilots stay "Waiting". Tickers are kept until ESI's Expires; names, IDs and
  affiliations 10 min. See NETWORK.md.
- **Not asked on zKillboard** (owner, 2026-12-23): the pilot's own characters, and pilots in the
  same corporation or alliance as one of them. Their corporations and alliances come from the same
  ESI requests (the own characters' names go with the Local's, even those not in this Local). An
  NPC corporation (starter and faction corps) does not count as the same corporation: its other
  members are still asked.
- The tickers are asked alongside zKillboard, not before it, and fill in as they arrive.

What the tab shows:
1. "N in Local", then "· n dangerous", "· n in wormhole groups", "· n blue".
2. Notes when needed:
   - in J-space, "Local only lists pilots who have spoken";
   - "Looking up N names…";
   - ESI or zKillboard not reachable;
   - "Kill stats for 50 of N" (zKillboard stats for the first 50 pilots only), with "· your corp
     and alliance not checked" when some were left out for that.
3. **BY CORPORATION**: chips, biggest first, NPC corps together, past 8 as "Others". A chip with
   a known wormhole group has a cyan outline; a click highlights its pilots.
4. **PILOTS · MOST DANGEROUS FIRST**: name [ticker], kills, danger %, and chips. Blues come after
   the others, and the pilot's own characters last. A click opens the pilot in the zKillboard
   window (ZKILL_WINDOW.md), also for a pilot without stats.
   - Without stats, the kills column says why, dim, with a hover:
     - **same corp**: "Not checked: in the same corporation as one of your characters.";
     - **same alliance**: "Not checked: in the same alliance as one of your characters.";
     - **not checked**: "Not checked: Vigil asks zKillboard for the first 50 pilots only. Click to
       open their zKillboard page."
   - In a share link, same corp and same alliance pilots are "not checked" like those past 50: the
     link never says why (SHARE.md).
   - **WH** (cyan): a known wormhole group (`WH_GROUPS.md`).
   - **YOU**: one of the pilot's own characters.
   - **BLUE**: contacts, own corporation or alliance, or a friendly tag.
   - **DANGER** (red): zKillboard danger 50%+ and 10+ kills, not blue.
5. Note: "Danger = zKillboard danger ratio of 50% or more and at least 10 kills. Kill history
   only: Vigil does not guess what anyone intends."

**Online features off** (owner, 2026-12-16; `SETTINGS.md`): the list still comes from the copy: the count,
the names by alphabet, and YOU. Instead of the lookups, the line "Online features off: no
corporations, kills or danger." No BY CORPORATION, no chips but YOU, no danger note. The footer ends
with "names not looked up". Switched on again, the latest copy is looked up.

## PROBES
Site guide added 2026-12-16 (owner). Footer:
- J-space: "· J-space sites from Rykki's Guide and the EVE University wiki";
- everywhere else: "· Site details from the EVE University wiki (CC BY-SA 4.0)".

What the tab shows:
1. "N signatures · n new since your last scan · n not scanned down".
2. Group chips with counts: Combat, Relic, Data, Gas, Ore, Wormhole, Unknown.
3. **SIGNATURES**, then **ANOMALIES · N**. Each row has:
   - ID, group, name and signal %;
   - NEW or SEEN, from this session's memory of signature IDs per system.
4. A site Vigil has details for gets a line under its row, and a click opens its full card.

Where the details come from (exact site name, any case):
- **J-space:** Rykki's Guide first, then the site guide for sites Rykki doesn't have.
- **Known space, Pochven and Thera:** the site guide.
- The site guide has none of Rykki's sites. Both files ship with Vigil: nothing to set up.

**Rykki's Guide** (`data/rykki/rykki_sites.json`, shipped with Vigil since 2026-12-16, owner; CLAUDE.md
rule 10), used under the guide's terms, with attribution:
- the line: class, waves, peak DPS, EHP, blue loot; or contents and value;
- the card: waves with sleepers and effects, or loot. At the bottom: "from Rykki's Guide (prices as
  of 2026-12-08)", the date of the sheet, because its ISK figures move with the market;
- loaded once at start-up. Missing or invalid: logged, "Rykki's Guide data missing" on the start-up
  screen, and J-space sites come from the site guide only.

**Site guide** (`data/sites/eveuni_sites.json`, 884 sites, shipped with Vigil): the EVE University
wiki, via expo-catalog, CC BY-SA 4.0.
- The line, in this order:
  - danger chip: SAFE green; LOW and MEDIUM amber; HIGH and DEADLY red; N/A grey;
  - the minimum ship; the gate limit when there is one ("Unrestricted", "Not gated" and the like are not shown);
  - EWAR chips: WEB, POINT, SCRAM, NEUT, ECM, DAMP, TD, TP (SCRAM, POINT and NEUT red);
  - "→ ESCALATION NAME" when there is one.
- The card:
  1. the description;
  2. "Found in" and the space; faction and rating when given; "Signature · scan with probes" or
     "Anomaly";
  3. the waves in file order: label, then each spawn as "min–max× NAME · class" ("N× NAME · class"
     when both are the same, no count when the wiki gives none), with a tier tag (ELITE, COMMANDER,
     OVERSEER), EWAR chips, a TRIGGER tag with its text, and the note, dimmed. A site with no
     waves shows the wiki's summary of its enemies;
  4. Loot and Escalation;
  5. "Not yet confirmed in game (wiki)" or "Seasonal event site";
  6. always: "From the EVE University wiki · CC BY-SA 4.0 · via expo-catalog", and
     **OPEN WIKI PAGE**, which opens in the default browser. Only https://wiki.eveuniversity.org/
     addresses open; a site whose source is another page has no link.
- **No ISK, anywhere** on site guide cards (Rykki's keep theirs). Some wiki texts still mention bounties or prices: Vigil leaves those
  sentences out when it loads the file (the file itself is never edited by hand).
- Loaded once at start-up. Missing or invalid: logged, "Site guide missing" on the start-up
  screen, and Vigil carries on without it.

### From Locations (owner, 2026-12-23)
A copy from EVE's **Locations** window (saved bookmarks) is read like a probe scanner copy: the
sites it names get the same group, line and card. Header cue: "✓ LOCATIONS READ".
- **Read by content, not by column** (players pick the columns and their order, and write their
  own labels): a signature ID at the start of a cell, a known site name inside a cell (both
  guides, whole words, any case, the longest name wins; punctuation at the edges of words left
  out), a solar system name in a cell of its own.
  - A **site line**: a cell starts with an ID and the rest of it holds a known site, or a cell holds
    a known site name of **two words or more**. One-word names ("Ruins", "Labyrinth") count only
    after an ID.
  - The copy is **Locations** when it has columns and at least one site line, or, without
    columns, when a line has an ID and a site, or more than half the lines are site lines.
  - The probe scanner, d-scan and fits are tried first; Locations comes **before Local**, so
    bookmark labels are never looked up as pilot names (a label-only copy such as
    "LQB-260 Barren Perimeter Reservoir" passes as a pilot name otherwise).
- **Kept:** the ID, the matched site name and its group from the guides, the matched system, and a
  count of the other bookmarks. Never the rest of the label, folders, creators, notes or dates.
  No network.
- **The tab:** PROBES shows the newer of the last scanner copy and the last Locations copy.
  1. "N sites from Locations", then " · + n other bookmarks" (stations, safe spots, wormholes…,
     counted only) and " · n systems" when the rows name more than one;
  2. group chips as for scans;
  3. **SITES**: ID (or "—"), group, name, then the line and the card on a click. No signal %, no
     distance. A row in another system than the character's gets that system's name, dimmed, after
     the site name.
- **Which guide:** each row's own solar system column, else where the character is (as for scans).
- **No NEW / SEEN:** bookmarks are not a scan. A Locations copy marks nothing as seen, and a
  signature missing from it says nothing.
- **Trip log:** "Locations: 5 sites (4 Gas Site, 1 Relic Site) · + 2 other bookmarks", counts
  only, no "new", no SIGS badge (TRIPS.md).
- Footer: "Copied by … · from Locations, read on this PC, no network", then the site details
  credit as above.

## INTEL
Footer: "From CHANNELS · within N jumps · each report shows 10 min".
- Reports from the intel channels within the danger zone, **newest first**, each fading over its
  10 minutes.
- Each report shows:
  - its systems, nearest first: name and "N J" (red at 0–1 jump, "IN SYSTEM" at 0), and the
    character's name when it is about an alt;
  - how long ago it was said;
  - chips: CLEAR (green), "+N", ships with counts, shorthand tags;
  - "REPORTER › what was said".
- No channels picked: "Pick your intel channels in Settings › Intel." No report: "No reports
  within N jumps of your characters in the last 10 minutes."

## Online features off
Owner, 2026-12-16 (`SETTINGS.md`). HERE leaves out the THREAT box, corporations, last kills and the kills
line, and shows "Online features off" in their place; the rest of the briefing comes from Vigil's own
files. LOCAL: see above. D-SCAN, PROBES and INTEL never use the network and do not change.

## Not in this window on purpose
- Copied fits (they go to the tile's gauge).
