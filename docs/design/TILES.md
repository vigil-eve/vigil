# Vigil — Character tiles spec (the overlay)

Source: design canvas boards (private), milestone 1 to 4 decisions (2026-12-09 to 2026-12-13), and the overlay as built
(written 2026-12-13: **what is built is the decision**, and this file follows it). Where the
boards and this file differ, **this file wins**.

## Overlay
- A see-through window on top of EVE, never inside it (CLAUDE.md rule 3). Clicks outside the
  tiles (the main's mapper tab, corner power button and quit question included) pass through
  to EVE.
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
     unknown. QUIET reads **SYSTEM** over **QUIET** in two small lines, QUIET set larger to the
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
9. **External Mapper edge tab** (main tile only; owner, 2026-12-14; `EXTERNAL_MAPPER.md`): on the
   outside of the main tile's right edge, next to the icon column; not in the icon grid.
   **Shown only when a Mapper URL is set** in Settings › External Mapper (owner, 2026-12-14);
   with none, there is no tab and no room is kept for it.
   - At rest: a thin vertical strip, 8 px wide, from 11 px below the tile's top to 11 px above
     its bottom (it starts below the corner power button); square on the tile side, rounded outside; cyan border, dark cyan fill.
   - On hover: it widens smoothly to 17 px (a slightly brighter fill) and shows the letters
     **M A P**, one above the other (light on the cyan, dark while lit). No icon (owner,
     2026-12-14). Tooltip "External mapper". Its click area is the strip itself (it
     follows the widening); everything around it stays click-through to EVE.
   - Click: opens the External Mapper window, or closes it. Lit (brighter cyan, soft glow) while
     the window is open.
   - Scales with the tile (60% to 200%) and works in all three layouts. Room is kept for it
     widened: 20 px (scaled) after the main tile in horizontal, so it never touches the next
     tile; at the overlay's right edge in vertical; beside the main tile's spot in anywhere.
     It never covers the resize grip (it is outside the tile).
   - "No flashing" keeps the widening slide (no blinking); the strip never pulses or blinks.
10. **Quit: the corner power button** (main tile only; owner, 2026-12-14, option "1a"):
   - A small round button centred on the main tile's top-right corner, half inside and half
     outside the tile. 18 px across at 100%, dark tile background, thin grey border, grey power
     icon (11 px). On hover the border and icon turn red (#e06a5a). Tooltip "Quit Vigil".
   - Click: a small question just left of it, in Vigil's style: **"Quit Vigil? YES NO"**. YES
     quits; NO, or a click on the button again or anywhere else on the overlay, cancels. Esc and
     clicks on EVE do not (owner, 2026-12-16): Vigil does not watch for them. No Windows dialog.
   - Scales with the tile (60% to 200%), in all three layouts, locked or unlocked. Room is kept
     for it: 10 px (scaled) above the main tile and to its right (horizontal: before the next
     tile; vertical: at the overlay's edge; anywhere: the tile is kept that far from the screen's
     top and right edges). It is above the mapper tab (which starts 11 px below the top) and far
     from the resize grip.
   - "No flashing": nothing pulses or blinks; only the hover colour changes.

## Colour
- **RED**: incoming damage in the last 10 s.
- **ORANGE**: any effect light on, or for 4 s with OUT OF AMMO, CLOAK DROPPED or DOCK DENIED.
- **GREEN**: otherwise.
- **The client in front**: white outline blinking to the tile colour (slow when green, faster
  when orange or red). Settings › Overlay look › No flashing stops every blink and pulse.
- **Docked** (signed-in characters, ESI): the tile is dimmed unless orange or red.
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

## Gauge and combat analyst
Decided 2026-12-10. The gauge is open to the right, turned 90° CCW (owner, 2026-12-14).
- **Rates** are over the last 10 s: DPS in, DPS out, remote reps in, neut GJ/s in (nosferatu
  drain counted). They reset when the fight ends.
- **Drain** (only when a fit is known): the arcs drain shield, then armor, then hull. Remote reps
  refill the layer the log names. Each arc empties from the same end as before, just turned:
  it now shrinks from its upper-right end, around the left, toward its lower-right end. A layer turns orange below 50% and red below 25%. It is the
  worst case: the pilot's own reps and regen are not in the logs.
- **Hover**:
  - in a fight: the rates, damage taken, cap empty time from full, HP left and time to break;
  - always: the fit's shield, armor and hull HP and EHP, at the assumed skill level
    (Settings › Fits, default IV).
- There is **no voice callout** for the tank breaking.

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
- **Fits**: copy the fit in EVE (fitting window, Copy to clipboard). The fit stays with the
  character until the logs show another ship type. It is remembered across restarts as the ship
  type and its numbers only (no module list).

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
- A spoken label per character.
- A colour-blind palette.
