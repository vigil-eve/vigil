# Vigil — Known wormhole groups

Decided by the owner, 2026-12-13; updated to the build the same day (**what is built is the decision**).

## File
- `data/wormholes/wh_groups.json`: **stored in git** and shipped with Vigil, **IDs only**. CLAUDE.md rule 5 keeps real corp names out of the repository.
- The full list with names (`wh_groups.json`) and `wh_groups.csv` (the same list, for reviewing in Excel) stay with the owner, outside the repo. Git ignores a `wh_groups.csv` in the repo.
- `tools/build_wh_groups.py <full list>` writes the repository file. It leaves out `name` and `alliance_name`, turns `added_from_corp` into true/false, and stops if any name is still in the output.
- Source: EVE Apex wormhole leaderboards (built from zKillboard) **and** a scan of zKillboard's wormhole-space killmails; snapshot 2026-12-13, updated 2027-01-01. See `meta` in the file for the selection rule (`update_2027_01_01` for the refresh).
- **Resident rule** (owner, 2027-01-01): a group counts as a wormhole resident only if more than half of its kills and losses last month were in wormhole space.
  - Residents: `use_in_vigil: true`.
  - EVE Apex groups that are not residents: listed with `kspace_based: true`, `use_in_vigil: false` (off).
  - zKillboard scan finds are added only if resident.
  - The alliance of a new corporation is listed (`added_from_corp`); when that alliance is not resident it is off, and the corporation still matches by its own ID.
  - Entries listed before 2027-01-01 were not re-checked.
- New entries also carry `wh_kills_dec2026`, `wh_losses_dec2026`, `all_kills_dec2026`, `all_losses_dec2026`, `wh_share_dec2026`, `source` and `added`: informational, not read by Vigil.
- Structure: `meta`, `alliances[]` (`alliance_id`, kills, `top_wh_class`, `kspace_based`, `use_in_vigil`, `added_from_corp`), `corporations[]` (`corporation_id`, `alliance_id`, kills, `top_wh_class`, `kspace_based`, `use_in_vigil`).
- Every corporation's alliance is also in `alliances[]`.

## Loading
- Loaded once at start-up (`src-tauri/src/wh_groups.rs`) into two sets: alliance IDs and corporation IDs, **only entries with `use_in_vigil: true`**.
- The installed app reads `wormholes/wh_groups.json` from its resources; a debug build reads the repository's file.
- If the file is missing or invalid: Vigil logs it, the start-up ready check shows "Wormhole group list missing", and Vigil carries on without WH marks. It never crashes.

## Matching (Local only)
- D-scan copies list ships and objects, not pilots, so only **Local** is marked.
- A pilot is a **known wormhole group** if their `alliance_id` is in the alliance set **or** their `corporation_id` is in the corporation set. Any corporation inside a listed alliance therefore matches through its alliance, even if the corporation isn't listed.
- IDs come from the public no-login ESI lookups Vigil already uses for Local (`/universe/ids/`, `/characters/affiliation/`).
- The list is **always on** and there are **no user entries**: the settings row was removed (owner, 2026-12-13), since the list is kept up to date in the repository and ships with Vigil's updates.
- **Never marked:**
  - pilots matching a **friendly tag**;
  - **blue** pilots (contacts of signed-in characters, own corporation or alliance);
  - the pilot's **own characters**.
- In Local the mark shows as a cyan **WH** tag, a cyan outline on the corporation chip, and "· N in wormhole groups". It changes nothing else: no danger, sound, threat level or trip log effect.

## Updating
- The owner rebuilds the full list monthly, checking new groups against the resident rule, then runs `tools/build_wh_groups.py` (and `tools/build_share_data.py` for the share viewer's copy) and ships the result with a Vigil update. Vigil never calls EVE Apex itself (their API keys may not be put in apps).
