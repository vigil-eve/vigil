# Vigil — Character tiles spec (the overlay)

Source: design canvas boards (private), milestone 1 to 4 decisions (2026-12-09 to 2026-12-13), and the overlay as built
(written 2026-12-13: **what is built is the decision**, and this file follows it). Where the
boards and this file differ, **this file wins**.

## Overlay
- A see-through window on top of EVE, never inside it (CLAUDE.md rule 3). Clicks outside the
  tiles (the main's MAP and website tabs, corner power button and quit question included)
  pass through to EVE.
- **One tile per character whose EVE client is running** (window "EVE - NAME", class
  `trinityWindow`). Before any character is found, one **"Waiting for EVE"** tile holds the main
  buttons: the gear (Settings) and the corner power button (Quit) included.
- **Layout** (the main tile's layout button cycles):
  - **horizontal**: the main first, then the alts by name;
  - **vertical**: the same order, top to bottom;
  - **anywhere**: each tile placed on its own, remembered per character. A new character's tile
    goes in the first free spot along the top.
- In horizontal and vertical, dragging any tile (while unlocked) moves the whole overlay; in
  anywhere, it moves that tile only. The overlay starts top centre of the main screen.
- **Client previews** (owner, 2026-12-30; off by default; `CLIENT_PREVIEW.md`): each tile and the
  live picture of its client make one **unit**. Every layout spaces whole units (a preview never
  covers a neighbour; the gap between units is the gap between tiles), and anywhere places units.
  With previews off, everything is as before.
- **Size**: each tile has its own size, set with the grip at its corner (60% to 200%), while
  unlocked. Settings › Overlay look › RESET TILE SIZES puts them all back to 100%.
- **Background**: Settings › Overlay look › Tiles opacity (default 12%).
- **Steps aside** (invisible, clicks pass through) while every EVE client is minimized, or while
  neither EVE nor Vigil is in front with "Hide when EVE is not in front" on (default on).
  Nothing is spoken meanwhile.
- **Show / hide hotkey** (default Ctrl+Shift+V, Settings › Overlay look): hides or shows every
  Vigil window. Nothing is sent to EVE.
- Settings › Characters: a tile can be switched off, except the main's.

## Main and alts
- Exactly one **MAIN**: the chosen main, else the first character by name. It keeps its place
  while its client is closed, so the main does not jump when another client starts or stops.
- The role badge says MAIN or ALT. While unlocked, a click on ALT makes it the main (also
  Settings › Characters). While locked, a click on ALT is a plain tile click, so the main never
  changes by accident.
- Only the main tile has the buttons.

## Tile anatomy
1. **Colour accent and gauge** on the left. The gauge has three arcs: shield, armor and hull. Its
   core takes the tile colour. The gauge is **open to the right, turned 90° CCW** (owner,
   2026-12-14): the three arcs and the figure (head and wedge) are turned together as one
   unit, so the opening faces the character name. Same shapes, sizes, colours and gaps; same
   place and scaling. The start-up screen mark and the app icon are turned the same way (owner,
   2026-12-14).
2. **First line**:
   - the role (MAIN / ALT) and the character name;
   - no ESI tag: being signed in for extras is not shown on the tile (removed by the owner,
     2026-12-14; Settings › EVE sign-in shows it);
   - **INTEL 2J** (milestone 6, `INTEL.md`), before the threat tag, when an intel report is
     about this character:
     - amber, red at 0–1 jump ("INTEL IN SYS" at 0);
     - the nearest report;
     - the hover gives the details;
   - the **threat level** of the system: QUIET green, ACTIVE amber, DANGER red; nothing while
     unknown. Its kills come from zKillboard's hourly system query and its live feed (CONTEXT.md,
     THREAT): a new kill shows within seconds of reaching zKillboard. QUIET reads **SYSTEM** over **QUIET** in two small lines, QUIET set larger to the
     same width as SYSTEM, without making the line taller (owner, 2026-12-14).
     While an INTEL tag shows, QUIET is not shown, so the name keeps its room (an alt tile's
     name line holds little); ACTIVE and DANGER always show (owner, 2026-12-17).
3. **Second line**: the ship type (ESI when signed in, else the logs, else the copied fit);
   until known, the system. The hover shows the system, and "Docked in …" for a signed-in
   character.
4. **Status line**:
   - first, the threats: UNDER FIRE, SCRAMMED / POINTED / TACKLED, JAMMED, NEUTED, BUBBLED,
     "N DPS IN", "BREAKS ~N s" (under 60 s);
   - then the activities;
   - else **CLEAR** (decided 2026-12-11: not IDLE).
5. **Big word** with a small line under it (see Movement words).
6. **Effect lights**: scram, ECM, neut and bubble.
7. **Buttons** (main tile only):
   - gear: **opens the Settings window** in one click, and closes it if it is open, like the
     travel and context buttons (owner, 2026-12-15; there is no gear menu any more). Lit while open;
   - layout (horizontal → vertical → anywhere);
   - travel window (lit while open);
   - context window (lit while open);
   - lock / unlock position and size (amber while locked);
   - sound on / off (amber while off). This is the quick mute: it silences every voice clip,
     ▶ in settings included.
8. **Resize grip** (while unlocked).
9. **External Mapper MAP tab** (main tile only; owner, 2026-12-14, moved to the top 2026-12-30;
   `EXTERNAL_MAPPER.md`): outside the main tile's **top** edge, **first** in the row of tabs, with
   the website tabs (item 11) after it; not in the icon grid. **Shown only when a Mapper URL is
   set** in Settings › External Mapper (owner, 2026-12-14); with none, there is no MAP tab and the
   website tabs start in its place.
   - Built like a website tab: 12 px from the tile's left edge, 36 px wide; an 8 px strip at rest,
     square on the tile side, rounded at the top (4 px), 1 px border (no bottom border). Its own
     cyan: border `#3fc6d8`, dark fill `#0e3b44`. The same cyan as Website 1's default: the
     letters tell them apart.
   - On hover: slides up smoothly to 15 px, a little brighter, and shows **MAP** across (Barlow
     Semi Condensed 9 px, 700, letter-spacing 0.12em, light text). No icon. Tooltip and
     aria-label "External mapper"; a real button with a white focus outline. Its click area is
     the strip itself (it follows the slide); everything around it stays click-through to EVE.
   - Click: opens the External Mapper window, or closes it. Lit while the window is open:
     brighter cyan fill and border (`#2fa9bb`, `#9cf2ff`), soft cyan glow, dark letters.
   - Scales with the tile (60% to 200%) and works in all three layouts. Room is kept above the
     main tile as for the website tabs (item 11). Nothing of it is on the right any more: the
     room on the main tile's right is the power button's 10 px only.
   - "No flashing" keeps the slide (no blinking); the tab never pulses or blinks.
10. **Quit: the corner power button** (main tile only; owner, 2026-12-14, option "1a"):
   - A small round button centred on the main tile's top-right corner, half inside and half
     outside the tile. 18 px across at 100%, dark tile background, thin grey border, grey power
     icon (11 px). On hover the border and icon turn red (#e06a5a). Tooltip "Quit Vigil".
   - While a downloaded update waits (owner, 2026-12-29; SETTINGS.md "Updates"): a small green dot
     (6 px, #8fe0b4) on the button's top-right edge, and the tooltip "Quit Vigil · installs 0.1.9".
     YES then installs the update and Vigil does not start again.
   - Click: a small question just left of it, in Vigil's style: **"Quit Vigil? YES NO"**. YES
     quits; NO, or a click on the button again or anywhere else on the overlay, cancels. Esc and
     clicks on EVE do not (owner, 2026-12-16): Vigil does not watch for them. No Windows dialog.
   - Scales with the tile (60% to 200%), in all three layouts, locked or unlocked. Room is kept
     for it: 10 px (scaled) above the main tile and to its right (horizontal: before the next
     tile; vertical: at the overlay's edge; anywhere: the tile is kept that far from the screen's
     top and right edges). It is far from the resize grip. With MAP or website tabs (items 9 and
     11), more room is kept above the main tile; the tab row never reaches the button: MAP and
     four website tabs end 216 px from the left edge of a 320 px tile, and the tile's size scales
     both together.
   - "No flashing": nothing pulses or blinks; only the hover colour changes.
11. **External Websites tabs** (main tile only; owner, 2026-12-29; `EXTERNAL_WEBSITES.md`): up to
   four, one per website set in Settings › External Websites; **no address, no tab**.
   - Outside the main tile's top edge, **after the MAP tab** (item 9), in Settings order: MAP at
     12 px from the left edge, the first website at 54, then 96, 138, 180 (each 36 px wide, 6 px
     apart). Without a Mapper URL the first website takes MAP's place at 12. No gap is kept for a
     missing MAP or a website with no valid address. Clear of the corner power button.
   - At rest: an 8 px strip, square on the tile side, rounded at the top (4 px), 1 px border in
     the tab's colour (no bottom border), dark fill.
   - On hover: slides up smoothly to 15 px, a little brighter, and shows its 3 letters across
     (Barlow Semi Condensed 9 px, 700, letter-spacing 0.12em, light text). Tooltip and
     aria-label: letters · host. A real button with a white focus outline.
   - Click: opens that website's window, or closes it. Lit while open: filled with the tab
     colour, soft glow, dark letters. Several can be lit at once.
   - Its click area is the strip itself (it follows the slide); everything around it stays
     click-through to EVE.
   - Scales with the tile (60% to 200%) and works in all three layouts. Room is kept above the
     main tile while at least one tab shows, **MAP or a website**: 1 px + 17 px (scaled) instead of
     the power button's 10 px (horizontal and vertical: above the overlay's row; anywhere: the tile
     is kept that far from the screen's top). The tiles sit that much lower once a Mapper URL or a
     website is set.
   - "No flashing" keeps the slide (no blinking), like the MAP tab.
   - The "Quit Vigil? YES NO" question covers the fifth tab (MAP and four websites) while it shows.
12. **Client preview** (owner, 2026-12-30; `CLIENT_PREVIEW.md`): the live picture of this
   character's client, drawn by Windows (the whole client, scaled, its own shape), docked 4 px from
   the tile on top (default), below, left or right. Its frame follows the tile's look (border and
   glow colour, the client-in-front outline in step with the tile's, docked dimming, No flashing);
   the corners facing the tile are squared. A click brings that client to the front; hover brightens
   it, shows SWITCH and, after 300 ms, zooms it (its own window: nothing else moves). No name on it.
   - **Controls on the unit's outside edges** (main unit): the tab row (MAP first, then the
     websites) rides the unit's top edge from its left (docked top: the preview's top edge; docked
     left: from the preview's left; otherwise the tile's); the power button sits on the unit's
     top-right corner. Docking never traps a control between the two. The main's preview docked
     on top is never smaller than 75% of the tile's width, so the full row clears the power button.
   - **Unlocked:** amber arrows on the tile's free sides move this pilot's preview there; a corner
     grip resizes it (top and bottom only). Remembered per pilot; Settings › Client Preview › RESET
     puts every pilot back.

## Colour
- **RED**: incoming damage in the last 10 s.
- **ORANGE**: any effect light on, or for 4 s with OUT OF AMMO, CLOAK DROPPED or DOCK DENIED.
- **GREEN**: otherwise.
- **The client in front**: white outline blinking to the tile colour (slow when green, faster
  when orange or red). Settings › Overlay look › No flashing stops every blink and pulse.
- **Docked** (signed-in characters, ESI): the tile is dimmed unless orange or red.
- A client preview (`CLIENT_PREVIEW.md`) takes every one of these from its tile: border and glow
  colour, the client-in-front outline (round tile and preview together), docked dimming.
- A still click on a tile brings that character's client to the front (a plain Windows focus
  change, like Alt-Tab; a minimized client is restored). Nothing else is ever sent to EVE
  (CLAUDE.md rule 1).

## Fights and effect lights
Decided 2026-12-09.
- **Fight**: starts with any incoming damage, scram, point, jam or neut. It ends after 60 s with
  none of those.
- **Effect lights** stay on 20 s after their last line. Bubble and "warp drive blocked" light
  too, but do not keep a fight going.
- The scram light names what lit it last on the status line: SCRAMMED, POINTED, or TACKLED (warp
  blocked with no scram or point line).
- Only a scram or point **on you** counts ("… to you!"). Other pilots tackling each other (fleet
  members, NPCs tackling them) light nothing and start no fight (owner, 2026-12-28; before, the
  current log wording was read as a scram on you).

## Gauge and combat analyst
Decided 2026-12-10. The gauge is open to the right, turned 90° CCW (owner, 2026-12-14).
- **Rates** are over the last 10 s: DPS in, DPS out, remote reps in, neut GJ/s in (nosferatu
  drain counted). They reset when the fight ends.
- **Drain** (only when a fit is known): the arcs drain shield, then armor, then hull. Remote reps
  refill the layer the log names. Each arc empties from the same end as before, just turned:
  it now shrinks from its upper-right end, around the left, toward its lower-right end. A layer turns orange below 50% and red below 25%. Every
  fit's passive shield regen runs from the first hit, from its own shield HP and recharge time
  (owner, 2026-12-23), and a fit with local shield or armor reps has them assumed running too (see
  "Self repair" below). Only a fit saved before Vigil kept its tank is the worst case.
- **No fit in memory**: the arcs are drawn dim (30%), so they don't read as "not hit"; the hover
  says to copy the fit (owner, 2026-12-28).
- **A lost ship**: when the hull reaches 0, the arcs stay empty to the end of that fight, then show
  full again (the next ship), with nothing left refilling (owner, 2026-12-28).
- **Breaks in** steps the layers ahead one second at a time at the current rates (damage in minus
  remote and own reps), the shield regenerating on its curve, for up to an hour; past that it
  holds. A passive shield taking less than its peak regen settles where regen meets the damage and
  shows no BREAKS. With no regen known, it is HP left / HP lost per second, as before.
- **Hover**:
  - in a fight: the rates, damage taken, cap empty time from full, HP left and time to break
    ("Holds at this rate" when it doesn't), "Shield regen N HP/s now (peak N)"; with local reps
    also their HP/s now, the capacitor and charges left (see "Self repair");
  - always: the fit's shield, armor and hull HP and EHP and its peak shield regen, at the assumed
    skill level (Settings › Fits, default IV).
- There is **no voice callout** for the tank breaking.

## Self repair
Owner's rule (2026-12-21): a ship fitted with local shield or armor reps has them running from the
first incoming damage, and the shield and armor arcs follow. Owner, 2026-12-23: passive shield
regen runs for every fit, reps or not (a passive Gila held near full in game while the tiles had
it breaking). How much regen a ship has depends on its fit: the model takes the fit's own shield
HP and recharge time, so a passive shield fit holds against light damage and an armor fit's small
shield barely comes back. Built in crates/rules/src/selfrep.rs.

**What the logs give (checked against the fixtures, the patterns file and 2,309 real game logs,
counts only):** no line ever shows the pilot's own rep cycles. Three lines Vigil already reads
correct the model when they come:
- "*module* requires N units of charge. The capacitor has only M units": the cap is at M now.
- "Loading the *charge* into the *module*; this will take approximately N seconds": that module is
  reloading (seen, not guessed).
- "*module* has run out of charges".
Remote capacitor received ("remote capacitor transmitted by") fills the capacitor.

**From EVEShipFit's engine (15.3, at the assumed skills; src-tauri/src/fits.rs):** per module, the
repair amount per cycle (an AAR's paste bonus included when paste is loaded, and worked out again
without the charge for when it runs dry), cycle time, capacitor per cycle (0 for an ASB on
charges), reload time, charges per load (module capacity / charge volume), charges a cycle (4 paste
for an AAR), a cap booster's GJ per charge; for the ship, capacitor, cap and shield recharge times,
and every other running module's capacitor use (EVE's fitting window and pyfa count them all:
guns, propulsion, tackle, hardeners; owner, 2026-12-21). It is a stats engine: no time, no neuts,
no charges running out, no reloads. Vigil models those. Saved in fits.json with the fit; a fit
saved before has none and keeps the worst case, with no reps and no regen (the hover says to copy
it again).

**The model (per tile, stepped only in a fight or while a layer refills):**
- First incoming damage: every local rep and cap booster starts. Shield boosters and ASBs repair
  at the start of each cycle, armor repairers and AARs at the end (the first armor rep lands one
  cycle after the first hit). Whole cycles, capped at the layer's full HP.
- Capacitor: full at the start, pays each cycle when it starts, recharges on EVE's curve (peak at
  25%), loses the other modules' use (an average), the neuts and nosferatu the logs show, and gains
  the remote cap they show. A rep the capacitor can't pay for waits, trying again every second.
- ASB: its charges first (no capacitor), then a reload (60 s) while charges are in cargo, then on
  capacitor. AAR: the paste bonus while paste lasts, reloads, then without the bonus. Cap boosters
  inject when the charge fits or the capacitor is below half, reload from cargo, then stop. No
  charge named in the fit: a full load of the usual one (nanite paste, or the largest Navy Cap
  Booster of the module's size), said in the hover.
- Passive shield regen (EVE's curve, peak at 25% shield) runs for every fit from the first hit,
  during the fight and after it until the shield is full. It needs no capacitor: neuts don't stop
  it. A fit with no reps only regens; its capacitor isn't shown.
- Remote reps unchanged, added on top. Not assumed: hull repairers (their capacitor counts, their
  repair does not), heat, bastion/siege, implants and boosters. Reactive Armor Hardener: its
  starting profile, as the engine has it. Mutated modules: the numbers the EFT text gives.
- In a fight reps keep cycling even on a full layer. After it, each rep stops once its layer is
  full; when nothing is left to refill (reps stopped, shield full), every layer shows full again
  (owner, 2026-12-21: Vigil can't see a station repair, so armor without an armor rep and hull
  wait until then). A new fight during the refill starts from what is left, capacitor included.

**Tile:** the arcs follow the model, during the refill too. Hover in a fight: "Own reps: shield N ·
armor N HP/s" (running now), "Cap N% · stable" or "empty in ~N s at this rate" (current neut
included), each ASB/AAR/cap booster's cycles loaded and in cargo or its reload time, and "Estimate:
your reps are assumed running from the first hit, shield regen on EVE's curve; heat, implants and
boosters not counted." Every fit with its tank known also shows "Shield regen N HP/s now (peak N)";
a fit without reps says "Estimate: shield regen on EVE's curve, no local reps in this fit". The fit
hover adds the reps' HP/s with all of them running and the peak shield regen. No status word (the
status line only shows what the logs say), no voice.

**Tests:** tests/selfrep/fits holds 13 invented fits (the owner's list: dual-rep and booster
frigates, active armor and shield cruiser/battlecruiser, ASB with cap boosters in cargo, AAR with
paste and a cap booster, cap-stable armor and shield battleships, a Kronos without bastion, a mixed
shield + armor Tristan, a Rifter with no reps, a passive shield Gila with spare modules in its
cargo, which must not count as fitted, and an armor buffer Hurricane with a cap booster and no
reps, from a fight the owner flew on 2026-12-27). tests/selfrep/pyfa.json holds pyfa's numbers for
them (pyfa v2.71.0, all skills V; tools/selfrep_pyfa.py, pyfa run locally as a reference only).
src-tauri/src/fits.rs checks the engine against it: within 0.5% for HP, capacitor, recharge, regen
peak, rep HP/s, amount, cycle and capacitor per module, charges per load exactly; time to cap out
within 3 s or 5% (pyfa staggers each module's cycles, Vigil averages the other modules and counts
whole seconds); a fit pyfa calls stable, or that lasts past Vigil's 10 minute look-ahead, holds.
crates/rules/tests/rules.rs replays invented fights: the layer holds below the rep rate and breaks
above it, the armor first-cycle delay, neuts capping the ship out, the log correcting the
capacitor, an ASB running out and reloading (and a reload line starting it), an AAR running out of
paste, a cap booster keeping a rep going, local plus remote reps, the refill after the fight, a new
fight during it, and a fit saved without its tank giving exactly the old numbers. For regen: the
passive Gila holding at 70 DPS with no BREAKS, dipping under invented Sleeper-like volleys and
coming back, breaking above its peak when EVE's curve says, an armor fit's small regen, the Rifter
now regenerating, neuts not stopping regen, and regen counted in BREAKS for a fit with reps.

## Activities (status line)
From the pilot's own log lines, shown while their lines keep coming, then dropped after a quiet
gap:
- SHOOTING N DPS OUT
- REPPING N HP/S
- REPPED
- CAP CHAIN N GJ/S
- BOOSTING N PILOTS
- DRONES ENGAGED
- MINING and HUFFING: no number; held 90 s after the last yield (decided 2026-12-11)
- DEPLETED
- RELOADING N S
- AUTOPILOT

IN WARP is not an activity: the logs have no reliable warp line.

## Movement words (the big word)
- Each shows **4 s**, or until a newer word comes. Only lines written while Vigil runs give a
  word, never older lines it catches up on at start-up.
- **JUMPED**: through a gate. The small line shows the system arrived in.
- **NEW SYSTEM**: Local changed with no gate jump within 10 s (wormhole, filament, clone jump).
  It is decided 2 s after the Local line, so a late gate line still counts. The first Local line
  of a session, or rejoining the same system, gives no word.
- UNDOCKED (station), DOCKING, DOCK DENIED, IN WARP (fleet warp: who warped), REGROUPING (who),
  STOPPED, CLOAK DROPPED (what uncloaked you), HOLD FULL (module), OUT OF AMMO (module),
  FLEET BOSS.
- **Fit words**, from the copied fit:
  - **UPDATE FIT**: no fit in memory for the ship being flown. It comes back every 60 s while
    that lasts; the small line says "copy the SHIP fit".
  - **FIT UPDATED**: a copied fit was applied.
- **UPDATE READY** (main tile only; owner, 2026-12-29): a downloaded update waits; the small line
  says "0.1.9 · installs when you quit Vigil". Same green as FIT UPDATED (#8fe0b4), 4 s. Last in the
  order: it shows only when the main tile has no log word and no fit word, so it never replaces a
  combat or movement word. Once when the download is ready, then at most every 4 hours while it
  waits. Never during combat: it waits until no character has been in a fight (`in_fight`: hit,
  scrammed, pointed, jammed or neuted) or shown shooting, drones or reps for 60 s, and a fight that
  starts takes the tile back at once (`src/updateword.ts`). No voice (SETTINGS.md, `update_ready`).
- **Fits**: copy the fit in EVE (fitting window, Copy to clipboard). The fit stays with the
  character until it is seen in another ship type. It is remembered across restarts as the ship
  type and its numbers only (no module list). Owner, 2026-12-28:
  - **Signed in**, while ESI knows the ship: ESI's ship type decides; the logs don't.
  - **Otherwise, the logs**: only "Your *ship* will self-destruct" names the pilot's own ship (a
    scram or point on you says "you", never your name or ship). A fit is dropped only when that
    line comes **after** the fit was copied, and an undock forgets it (a reship happens docked).
    So a capsule self-destruct, then a new ship and a copied fit, keeps the new fit.

## Voice
Each callout and movement word can also be spoken, as set in Settings › Voice (`VOICE.md`):
- the main's clip alone;
- an alt's as "Alt" + the clip.

Every spoken alert keeps its visual cue, whatever is chosen.

## Online features off
Owner, 2026-12-16 (`SETTINGS.md`). No threat tag. A signed-in character is as if not signed in: no
docked dimming, and its ship comes from the logs or the copied fit.

## Not on the tiles on purpose
- A DIMMED state from the logs: docking is only seen starting. Signed-in characters dim from ESI.
- A logged-off tile: a tile shows only while its client runs.
- A name or label on a client preview: the tile is its caption.
- A spoken label per character.
- A colour-blind palette.
