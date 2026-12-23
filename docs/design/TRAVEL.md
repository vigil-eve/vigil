# Vigil — Travel window spec

Source: design canvas board "Travel" layout C (private), milestone 2, 4 and 5 decisions (2026-12-09 to 2026-12-12), and
the window as built (written 2026-12-13: **what is built is the decision**, and this file follows
it). Where the board and this file differ, **this file wins**.

## Window
- Its own window, opened and closed from the main tile's travel button. Movable and resizable
  while unlocked; remembers whether it was open, its place and size.
- Background opacity: Settings › Overlay look › Travel window opacity (default 18%).
- **It follows the main character** set by the user, not the client in front (decided
  2026-12-09, confirmed 2026-12-11).
- **Header**:
  - "TRAVEL · J-SPACE" or "TRAVEL · K-SPACE · REGION";
  - the known-space numbers toggle (NPC / DEATHS / JUMPS);
  - the trip log button (lit while the trip log is open);
  - zoom − % +, FIT, and close.
- Steps aside with the overlay. The window never takes the keyboard, except while the pilot
  types a destination; then the main's client comes back to the front.
- Messages: "No character yet.", "Waiting to see where CHARACTER is.", "Loading the region map."

## Maps
- **Zoom** (decided 2026-12-09): every map fits the window by default and fits again when its
  content or the window size changes. A manual zoom or pan holds until FIT, or until the
  picture changes (new space or region). Zoom is not saved between runs.
- **J-space** (main in a wormhole):
  - the chain every character grew, as a top-down tree, with **START** on each character's
    first system;
  - each system box shows its name with class and effect;
  - the known-space systems reached straight from the chain are drawn as exits;
  - each system's **static wormholes** are dashed boxes: "destination · NOT VISITED". The
    dashed box goes once a visited neighbour of the same kind is probably that static.
- **Known space** (main in k-space): the main's region with CCP's own 2D map layout. Dots are
  coloured by security. Names hide below about 60% zoom (dots only).
- **Characters**:
  - trails for every character, and name markers in the tile colours (white for the client in
    front);
  - characters on neither picture are listed in one line at the bottom ("NAME · REGION" or
    "J-SPACE").
- **Paths**: what each character visited. They come back after a restart from the trip in
  progress (milestone 5 step 5); a new trip starts fresh.
- **Mini view** (lower left; decided 2026-12-09):
  - after the main crosses between J-space and known space, it shows the space the main left;
  - ⇄ swaps it with the big view until the next crossing;
  - ✕ hides it until the next crossing;
  - it has its own resize grip, and its size is saved.

## Live numbers
Decided 2026-12-10. ESI and zKillboard may be asked at any time, window open or closed.
- **Known space**: one number at a time on the map, NPC kills (default), DEATHS (ships and pods)
  or JUMPS, all for the last hour (ESI), as circles that grow with the number.
- **J-space**: a red kills badge on a system with kills in the last hour (zKillboard). A click
  opens the system in the zKillboard window (ZKILL_WINDOW.md).

## Intel (milestone 6)
- A ring around each system with an intel report from the pilot's intel channels (`INTEL.md`):
  - **colour**: red at 0–1 jump from the character it is about, amber further, green for a clear;
  - the count ("+3") low on its left;
  - it fades over the report's 10 minutes;
  - the hover gives the details and what was said.
- The ring sits outside the camp ring and does not take the right-click: Set destination and the
  waypoints work as before.

## Route (known space only)
Decided 2026-12-11.
- **Destination**:
  - typed in the route bar (with suggestions; Enter sets it, Esc cancels, empty + Enter
    clears);
  - or with a right-click on a map system: "Set destination" / "Clear destination", and once
    a destination is set, "Add waypoint" / "Remove waypoint";
  - in J-space a right-click says "Routes are for known space.".
- **SHORTEST / SAFER** (high sec first). The route goes from the main's system, through the
  waypoints in order, and is worked out again on every jump.
- **Route line**: "N jumps · n low · n null · via WAYPOINTS"; the hover lists every system.
  - In J-space: "In a wormhole: the route waits for known space."
  - Without a route: "No gate route to X."
  - On arrival: "Arrived in X." for a while.
- The destination is kept until reached or cleared (saved across runs). Reached waypoints drop
  off. ✕ clears the destination and waypoints.
- **Sent to EVE** (signed-in main only, CLAUDE.md rule 1, ESI `write_waypoint`):
  - every route change the pilot makes (set destination, add or remove a waypoint) is sent:
    the waypoints, then the destination, never every system;
  - set from J-space: it goes when the main reaches known space ("Goes to EVE on reaching
    known space");
  - SHORTEST / SAFER and reached waypoints send nothing;
  - clearing cannot clear EVE's own route ("Clear it in EVE too");
  - not signed in: "Sign in this character to send routes to EVE".

## Thera / Turnur shortcuts
Decided 2026-12-11. From EVE-Scout's public list, every 5 min while a route is set.
- **When offered**: only if it saves 5 jumps or more, through known-space exits only. Holes with
  under 2 h left are ignored; a shortcut in use holds until it leaves the list.
- **Offered**: "SHORTCUT via THERA · N jumps instead of M · entry SIG (size, h left) → exit" with
  **USE**. "ship too big for this hole" when the signed-in main's hull mass is over the hole's
  limit.
- **In use**: "VIA THERA …" with ✕ to go back to the stargates.
- **USE** sends EVE the route up to the entry system. The rest goes when the main comes out at
  the exit.
- If a shortcut in use closes: "Shortcut closed: back to the stargates.", and the stargate route
  goes to EVE.

## Route safety
Decided 2026-12-12.
- **Camp**: 2 or more counted player kills at one stargate in 30 min. **Fight**: 10 or more ship
  and pod kills in the last hour within 5 jumps of the route (ESI).
- zKillboard is asked only for route systems with ship kills (at most 10). Each answer is kept
  for zKillboard's max-age (1 hour; see NETWORK.md).
- The route bar shows "⚠ N camps · N fights", with the details on hover.
- **AVOID** (while there is a camp) routes around the camps and sends EVE the fewest waypoints
  for the detour. While AVOID is on, the detour is sent again when the camps change.

## Online features off
Owner, 2026-12-16 (`SETTINGS.md`).
- No kill, jump or NPC numbers; the NPC / DEATHS / JUMPS choice is hidden, and J-space has no kills
  badge.
- No Thera or Turnur shortcut is offered. One in use is hidden and the stargate route shows; when the
  switch is on again, the shortcut comes back if it is still open.
- No camp or fight warnings, and no detour.
- Routes are worked out as usual, but not sent to EVE: "Online features off: not sent to EVE".

A shortcut counts as closed only once EVE-Scout's list has arrived without it (not while the list is
still to come, at start-up for example).

## Not in the travel window on purpose
- Following the client in front (it follows the main).
- Hole types between J-space systems (connections come from the paths only).
- Routes in J-space.
