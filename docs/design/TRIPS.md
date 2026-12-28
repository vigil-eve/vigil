# Vigil — Trip log spec

Source: milestone 5 decisions (2026-12-12; there is no design board for this window) and the
window as built (written 2026-12-13: **what is built is the decision**, and this file follows
it).

## What a trip is
- **One trip for all characters together.** A new trip starts at the first jump after an hour
  with no jump by any character. After a restart, the last trip goes on if its last event is less
  than an hour old.
- Recorded as it happens, one file per trip (`trips\YYYY-MM-DD_HH-MM.jsonl`, EVE time). The
  default folder is next to the settings; it can be changed in Settings › Files and data
  (takes effect at the next start).
- **Kept until the pilot deletes them.** Nothing expires. Settings › Files and data › CLEAR TRIP
  LOG deletes every trip but the one in progress, after Windows' confirmation dialog.
- **What is written down**:
  - arrivals: system, how the character came (gate, wormhole / other, log-in, clone jump,
    start), space, class or security, region, effect;
  - threat level changes, with their reasons;
  - Local copies: counts, blues, and the **names of dangerous pilots only**;
  - d-scan copies, summed up: ships, roles, fleet type, structures, threat;
  - probe scans: signatures by type, and how many are new on this trip;
  - Locations copies (saved bookmarks): sites by group and the other bookmarks, counts only; not a
    scan, so no "new" (owner, 2026-12-23);
  - fits copied: the ship type;
  - fights that ended: length, damage taken, peak rates in and out, lowest shield / armor / hull
    left. If Vigil was not running for a while mid-fight (the PC slept), the length stops at the
    last moment it saw the fight (owner, 2026-12-28);
  - kills seen in the systems the characters were in;
  - route events: set, cleared, reached, shortcut taken;
  - intel reports (milestone 6, `INTEL.md`), on the stay of the character each was about: the
    system reported, jumps, count and ships, or a clear. At most one per system per minute
    unless closer; start-up lines are left out.
- **Never written**: clipboard text (CLAUDE.md rule 6), other Local names, total damage dealt (only
  peak rates), gate names, and from intel: who said it, what was said, the channel.
- The travel window takes the trip in progress's paths back after a restart. A character that
  moved while Vigil was closed gets no line between the two systems (log-in).

## Window
- Opened from the trip log button in the travel window's header, just before the zoom (lit while
  open). Its own window, movable and resizable while unlocked; remembers whether it was open,
  its place and size.
- Header: "TRIP LOG" and "N trips", close.
- **Times are EVE time (UTC)**; the hover gives the pilot's own time.

### Trip list (left)
- Newest first. Each trip shows:
  - its date, with **● NOW** on the trip in progress;
  - start and end ("HH:MM–HH:MM EVE") and its length;
  - jumps, systems, and the characters.
- **DELETE** asks "Delete this trip? YES / NO". The trip in progress cannot be deleted.
- No trips: "No trips yet. Vigil writes one as you fly."

### Report (right): TIMELINE | MAP, and EXPORT
- **Summary**: date, time span, length, jumps, systems, kills seen, fights. Then the characters,
  each in its own colour (the same colours in the timeline and the map).
- **TIMELINE**: one row per stay (a character's visit to a system), with route events between.
  - A row shows the time, the character's colour, the system, class or security, how they came,
    how long they stayed, and badges:
    - the worst threat level (QUIET / ACTIVE / DANGER);
    - LOCAL n, with ⚠n for dangerous pilots;
    - D-SCAN;
    - SIGS n;
    - FIGHT;
    - N KILLS;
    - INTEL n (amber).
  - A click opens the stay's **card**: region and effect, then each event with its time. A kill
    has a zKillboard link, which opens in the zKillboard window (ZKILL_WINDOW.md). In an exported
    file it stays a normal link.
- **MAP**: the trip drawn as the travel window draws it, one space at a time.
  - **Chips** pick the space: each region and J-space, in first-visit order. The one with the most
    stays shows first.
  - **Marks**: a kills badge, FIGHT, an orange or red threat ring, and ⚠ for dangerous pilots in
    Local.
  - A click on a system opens the timeline with its stays open. FIT fits the map to the window.
- **EXPORT**: saves the trip as **one HTML file**, `trip_<id>.html` in the exports folder
  (default `Documents\Vigil\exports`, Settings › Files and data).
  - What the file holds: the summary, a map per space, and the timeline with each card behind a
    click.
  - It has no scripts and loads nothing from the internet; it uses system fonts.
  - **Hide my characters**: the characters become Pilot A, B, … (same colours), and the
    zKillboard links go. Dangerous pilots' names from Local stay (owner's choice).
  - After saving: "Saved: FILE" with OPEN FOLDER.

## Not in the trip log on purpose
- Pilot memory (systems visited across trips, hole notes, timers, a personal chain map): **dropped**
  (owner, 2026-12-13). The trip history is enough.
- A live shareable page, and screenshots.
- Automatic deletion of old trips.
