# Vigil wormhole data

Built 2026-12-08. Rebuild with `build_wormhole_data.py`, then run `verify_wormhole_data.py` (must print PASSED).

## Files

| File | What it holds |
|---|---|
| `vigil_wormhole_systems.json` | All 2,604 J-space systems: system, constellation and region IDs and names, class, effect (with strength index), statics (with destination), shattered flag, possible wandering holes, sun, planet count, every planet (ID, position, type), moon count. Also the class labels and the effect modifier tables (6 strengths, C1 to C6). |
| `vigil_wormhole_types.json` | All 100 wormhole types incl. K162: CCP type IDs, destination, where each type can appear (static or wandering), mass, max jump mass, regeneration, lifetime, size. Two grids: `gridAnoik` (origin class → destination → type, as on anoik.is/wormholes) and `gridAllOrigins` (every class a type can appear in, wandering included). |
| `wh_groups.json` | Known wormhole groups (docs/design/WH_GROUPS.md): alliance and corporation **IDs only**, with kills, top class, `kspace_based` and `use_in_vigil`. Built by `tools/build_wh_groups.py` from the full list with names, which stays outside the repository (CLAUDE.md rule 5). |
| `build_report.json` | What the last build had to resolve. |
| `build_wormhole_data.py` | The build script, with the source list. |
| `verify_wormhole_data.py` | The checks. |

## Sources and rules

- **CCP SDE** (Tranquility build 3458726, 2026-08-06): IDs, names, classes, planets, type IDs, masses, lifetimes, destinations.
- **anoik.is** (data version 11, via Amryu/eve-spai, 2026-11-24): statics, effects and their modifiers, sun, moon counts.
- **Wanderer** (MIT, 2026-11-19): statics; where each type can appear. Identical to whtype.info for all 100 types.
- **zKillboard** (2026-11-10): statics and effects as a third vote; map files as a second copy of CCP's IDs and names.
- Statics: majority of anoik.is, Wanderer and zKillboard. Unanimous for 2,590 systems; 9 decided 2 to 1 (listed in the systems file under `meta.staticsResolved`), and each matches the system's zKillboard page; 5 Drifter systems from anoik.is and Wanderer.
- Masses and lifetimes: CCP's figures. Wanderer and whtype.info carry older numbers for 13 types (C140, C248, C391, A009 and others); anoik.is had wrong type IDs for 10 types, so its F216 mass was wrong.

## Checked against the live site

2026-12-08, in Chrome: anoik.is static.json (still version 11) matches the systems file for all 2,604 systems except the 6 where the majority vote overruled anoik.is on statics, and matches the types file for all 90 types anoik.is lists. The types file adds 10 types anoik.is lacks (Pochven, Turnur, Tabbetzur holes).

## Known limits

- Effect strength for C13, Thera and Drifter systems is left empty: the sources give strengths for C1 to C6 only.
- Pochven, Turnur and Tabbetzur are destinations in the types file, not systems in the systems file (they are k-space).
- The SDE copy is four months old. J-space layout and wormhole types have not changed since, as far as the three community sources show (all November 2026).
- Credit in the app: "Wormhole data: anoik.is (statics, effects), Wanderer, zKillboard. EVE data © CCP Games."
