# Vigil — Intel channel reading spec

Milestone 6, decided by the owner 2026-12-13, built the same day: step 1 (reader), 2 (in the app,
INTEL tab), 3 (travel map and tiles), 5 (voice) and 6 (trip log). This file follows the build
(**what is built is the decision**).

## Which lines
- Only the chat channels picked in Settings › Intel › Intel channels. The picker lists the
  channels in EVE's Chatlogs folder, from the file names only (last 30 days, Local left out).
- "EVE System" lines are not intel.
- The same line seen by several of the pilot's characters within 5 s counts once.
- Lines already in the logs at start-up count if under 10 minutes old. They show in the list but
  are **never spoken**.

## Reading a line (`crates/intel`)
- EVE's chat logs keep no links, only text, so **systems are found by name**:
  - whole names, any case;
  - multi-word ("Old Man Star") and dashed names, also typed without the dash ("OPNSN");
  - J-names, including Drifter holes by their J-number.
- **Short names** ("1dq" for 1DQ1-A): 3 or more characters, only when they fit exactly one system
  within the danger zone of a character.
- **System names that are ordinary words** (Half, Reset, Toon, Exit… 89 of them, checked against
  real chat logs): they count only when the line also has an intel cue (a count, a ship, a
  shorthand tag or a clear word).
- **"Naga"** (a ship and a system) is the system, unless the line names another system.
- **A line with no system is chatter**, not a report.
- **Ignore words** (default `status`, `?`) drop the line. A word must match whole; one made only
  of punctuation matches anywhere, so a question is never a report.
- **Clear words** (default `clr`, `clear`, `nv`) make a clear report.
- **Also read**: a count ("+3", or a lone number), ships and ship groups with counts ("2 loki",
  "loki x2", "3x Stratios"), and shorthand tags (camp, bubble, cyno…, from
  `data/sde/vigil_intel_dictionary.json`).

## Which reports show
- **Silenced systems** (Settings › Intel) are left out of a report; a report with none left is
  dropped.
- **Distance**: each system's gate jumps to each character. In J-space, only "in your system" (a
  character in that very system).
- A report shows while **one of its systems is within the danger zone** (Settings › Intel,
  default 5 jumps) of a character. Distances are worked out again every second, so reports follow
  the characters as they move.
- **Who it is about**: the main if the main is in range, else the nearest alt.
- A report **lasts 10 minutes** from the time on its line. A **clear report** ends the hostile
  reports for its systems, and shows itself.

## Privacy
- What was said, pilot names included, is kept **in memory only** while the report lasts. It is
  never written to a file, the trip log or the repository.

## Where it shows
- **Context window, INTEL tab** (step 2; see `CONTEXT.md`).
- **Colours** (the same everywhere): **red** at 0–1 jump from the character it is about, **amber**
  further out, **green** for a clear report.
- **Travel map** (step 3; see `TRAVEL.md`):
  - a ring around each reported system, on the J-space chain (around the box) and the region map
    (around the dot);
  - the count ("+3") low on its left;
  - the newest report on a system decides its ring;
  - it fades over the 10 minutes;
  - the hover gives the system, jumps, count, ships, age, and what was said.
- **Tiles** (step 3, owner 2026-12-13; see `TILES.md`):
  - the character a report is about gets **"INTEL 2J"** on its first line, before the threat tag
    ("INTEL IN SYS" at 0 jumps);
  - amber, **red at 0–1 jump**;
  - with several reports, the nearest; clear reports give no tag;
  - the hover gives the system, count, ships and what was said;
  - the tile colour does not change.
- **Voice** (step 5; see `VOICE.md`):
  - **Phrases**: "Hostiles, two jumps"; "Alt, hostiles, in your system"; "Clear, three jumps".
    The clips are `intel_hostiles`, `intel_clear`, `here`, `jumps_1`…`jumps_10`.
  - **Once per report**, about the same character as on screen.
  - **Repeats**: a hostile report on a system already said in the last **60 s** stays quiet
    unless it is closer (owner, 2026-12-13). It still shows.
  - **Clear** is said only when it **ended a hostile report** (owner, 2026-12-13).
  - **Switches**: MAIN/ALTS like the other clips. Hostiles defaults ALTS **on**, Clear ALTS
    **off** (owner, 2026-12-13).
  - **Urgent** only for hostiles in your system or 1 jump away.
  - **Never** for start-up lines, while muted, or while the overlay steps aside.
- **Trip log** (step 6; see `TRIPS.md`):
  - each new report goes on the stay card of the character it was about: the system reported,
    jumps, count and ships, or a clear;
  - **never** who said it, what was said, or the channel;
  - like the voice, a system already written in the last minute is only written again when
    closer, and clears are always written;
  - start-up lines are left out;
  - the stay's row gets an amber **INTEL n** badge;
  - there is no mark on the trip map (owner, 2026-12-13): intel is mostly about systems the
    characters did not visit.
