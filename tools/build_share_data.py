"""Builds the share viewer's small name lists from CCP's static data (docs/design/SHARE.md).

    python tools/build_share_data.py

web/share/ships.json    ship type ID -> name
web/share/systems.json  solar system ID -> name (known space and wormholes)
web/share/wh_groups.json  IDs of the known wormhole groups Vigil marks
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "web" / "share"


def load(path: str) -> dict:
    return json.loads((ROOT / "data" / path).read_text(encoding="utf-8"))


def write(name: str, names: dict[int, str]) -> None:
    text = json.dumps({str(k): names[k] for k in sorted(names)}, ensure_ascii=False, separators=(",", ":"))
    (OUT / name).write_bytes(text.encode("utf-8") + b"\n")
    print(f"{name}: {len(names)} names, {len(text) // 1024} KB")


ships = {t["id"]: t["name"] for t in load("sde/vigil_dscan_dictionary.json")["types"] if t["vigilClass"] == "ship"}
systems = {s["id"]: s["name"] for s in load("sde/vigil_kspace_map.json")["systems"]}
systems |= {s["id"]: s["name"] for s in load("wormholes/vigil_wormhole_systems.json")["systems"]}
write("ships.json", ships)
write("systems.json", systems)

groups = load("wormholes/wh_groups.json")
ids = {
    kind: sorted(e[key] for e in groups[kind] if e.get("use_in_vigil") and e.get(key))
    for kind, key in (("alliances", "alliance_id"), ("corporations", "corporation_id"))
}
(OUT / "wh_groups.json").write_text(json.dumps(ids, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n")
print(f"wh_groups.json: {len(ids['alliances'])} alliances, {len(ids['corporations'])} corporations")
