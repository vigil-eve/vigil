# Vigil — Start-up screen spec

Source: design canvas board "Start-up screen — revision 2" (private),
decisions to 2026-12-16, and the screen as built (written 2026-12-13: **what is built is the
decision**, and this file follows it). Where the board and this file differ, **this file wins**.

## Window
- Shown when Vigil starts, before the overlay: a fixed 560 × 590 card, not resizable, draggable
  by its header.
- **START** starts the overlay and closes the screen. With no click it starts by itself after
  **15 s** ("starting in N s" in the header, then "starting…"; "could not start: …" on a
  failure).
- **QUIT** closes Vigil.

## Header
- The Vigil mark, "VIGIL", and "for EVE Online · version 0.1.0" (no "phase 1 preview", owner
  2026-12-13). The mark opens to the right like the tile gauge (turned 90° counter-clockwise,
  owner 2026-12-14); the app icon matches.
- The countdown on the right.

## READY CHECK
One line each: ✓ (green) when fine, ! (amber) for a warning, with a short detail.
1. **EVE log folder**:
   - "EVE log folder found" with the path (shortened to its last 4 folders);
   - or "EVE log folder not found" with where it looked.
2. **Characters**:
   - "N characters found" with their names;
   - or "No characters in the last 26 hours" ("tiles appear as characters log in").
3. **EVE clients** (Windows only):
   - "N EVE clients running" ("windowed: the overlay can show on top");
   - or the clients fill the screen ("fine in Fixed Window mode, but Fullscreen hides the
     overlay");
   - or "EVE running at character selection";
   - or "No EVE client running".
4. **Wormhole group list**, only when it is missing: "Wormhole group list missing" ("no WH marks
   in Local; everything else works").
5. **Site guide**, only when it is missing or invalid (owner, 2026-12-16): "Site guide missing" ("no
   site details in known space; everything else works").
6. **Rykki's Guide**, only when it is missing or invalid (owner, 2026-12-16): "Rykki's Guide data
   missing" ("wormhole site cards fall back to the site guide").
7. **Voice pack**:
   - "Voice pack found · Artaius and Odette";
   - or "Voice pack missing" with what is missing ("nothing is spoken; every visual cue still
     works").
8. **Online features**, only while the switch is off (owner, 2026-12-16): "Online features off (Settings ›
   About)" ("Vigil works from your logs and copies only"). With ✓, not !: it is the pilot's choice.
9. If the logs cannot be read at all: "Could not read the logs" with the reason.

## WHAT'S NEW
Owner's text, 2026-12-13 (second line: owner, 2026-12-16):
- "Updated to X.Y.Z" (green), only at the first start after an update (owner, 2026-12-16)
- First preview of Vigil
- Report bugs and ideas on Discord or to **FlailleEVE@gmail.com** (without an invite link: "Report
  bugs and ideas to …")
- Fly Safe o7!

## SUPPORT VIGIL and DISCORD
Owner, 2026-12-16: two boxes side by side, the same height, 12 px apart; support about 55% of the
width, Discord about 45%.

**SUPPORT VIGIL** (green), owner's text:
- "Vigil is free and open source."
- "ISK donations are appreciated in game to **Flaille**."
- Button: **COPY NAME FOR DONATION**. It copies "Flaille" to the clipboard ("COPIED: PASTE IT IN
  EVE"; if that fails, "COULD NOT COPY: THE NAME IS FLAILLE"). Vigil does not read this copy: it is
  made while Vigil, not EVE, is in front (CLAUDE.md rule 6).

**DISCORD** (Blurple #5865F2 border and button on #171a2e), centred:
1. Discord's official white logo, 140 px wide, in proportion (about 21 px high), with at least half
   its height clear around it;
2. "Join Vigil's community" (bright), then "Tips, updates, bug reports and ideas" (smaller, light
   Blurple #E0E3FF, dimmed);
3. Button **JOIN THE DISCORD**: opens the invite in the default browser. Vigil makes no call itself.

- **Invite:** `discord_invite` in `config/links.json`; only `https://discord.gg/` and
  `https://discord.com/invite/` addresses are accepted. Empty (or not accepted): no Discord box, and
  support takes the full width.
- **Brand rules** (discord.com/branding): the logo is the supplied file
  (`src/assets/brand/Discord-Logo-White.png`), never redrawn, recoloured, cropped, stretched, rotated,
  given effects or combined with Vigil's mark. Nothing may suggest that Discord makes or sponsors
  Vigil (no "Official Discord").

## Footer
- QUIT and START on the right.
- Under them, on their own full-width line (owner's text, 2026-12-13): "EVE Online® and Fenris
  Creations™ and all related logos and other elements are trademarks of Fenris Creations.
  © Fenris Creations (formerly CCP hf.). All rights reserved." and "Vigil is an independent tool
  and is not affiliated with or endorsed by Fenris Creations."
- The full notice is in Settings › About › Fenris Creations notice.
