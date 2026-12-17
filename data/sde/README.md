# Vigil data from CCP's Static Data Export

Built from SDE build 3798390 (released 2026-12-08), JSONL edition, by `build_sde_files.py`. Checked by `verify_sde_files.py` (24 checks, all passed).

To rebuild after a new SDE: unzip it, then run `python3 build_sde_files.py <sde folder> <out folder>` and `python3 verify_sde_files.py <out folder>`.

| File | What it holds | Size |
|---|---|---|
| vigil_kspace_map.json | 5,485 known-space systems: region, constellation, security, gate links, planets, position (light years); 70 regions, 799 constellations | #1 |
| vigil_region_layouts.json | CCP's own 2D map layout (position2D) for 70 regions, scaled 0–1000, with gate edges and exits to other regions | #2 |
| vigil_ship_types.json | 430 published ships: group, size class, mass, signature radius, base align time, warp speed, scan resolution, lock range | #3 |
| vigil_dscan_dictionary.json | 2,024 types that show on d-scan or probes (ships, drones, structures, wrecks, bubbles, probes, depots, wormholes, celestials) with a Vigil class | #4 |
| vigil_npc_names.json | 7,519 NPC types with a family (sleeper, drifter, pirate, triglavian, rogue drone, sentry, mission...) | #6 |
| vigil_intel_dictionary.json | 6,023 words for reading intel channels: shorthand, ship names and groups, system names | #8 |

Notes: align time is the base hull value with no skills or fittings. Wormhole systems are in ../wormholes/. NPC family is a rough grouping from CCP's group names.
