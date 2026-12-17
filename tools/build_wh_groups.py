"""Builds data/wormholes/wh_groups.json (IDs only) from the full known-wormhole-group list.

The full list (with corporation and alliance names, and its .csv for review) lives in the
owner's Copilot folder, not in this repository: CLAUDE.md rule 5 keeps real corp names out.
Vigil only needs the IDs, so this copies every entry without its names
(docs/design/WH_GROUPS.md).

Usage: python tools/build_wh_groups.py <full wh_groups.json> [out, default data/wormholes/wh_groups.json]
"""

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = {"name", "alliance_name"}


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    full = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
    out = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "data" / "wormholes" / "wh_groups.json"

    meta = dict(full["meta"])
    meta["file"] = "data/wormholes/wh_groups.json"
    meta["names"] = "left out (CLAUDE.md rule 5): the full list with names stays outside the repository"
    # added_from_corp names the corporation that brought the alliance in: kept as true/false.
    strip = lambda rows: [{k: (bool(v) if k == "added_from_corp" else v) for k, v in r.items() if k not in NAMES} for r in rows]
    data = {"meta": meta, "alliances": strip(full["alliances"]), "corporations": strip(full["corporations"])}

    text = json.dumps(data, indent=1, ensure_ascii=False)
    for row in full["alliances"] + full["corporations"]:
        for key in NAMES:
            name = row.get(key)
            if name and len(name) > 3 and f'"{name}"' in text:
                sys.exit(f"a name is still in the output: {key}")
    out.write_text(text + "\n", encoding="utf-8")
    use = sum(1 for r in data["alliances"] + data["corporations"] if r.get("use_in_vigil"))
    print(f"{len(data['alliances'])} alliances, {len(data['corporations'])} corporations ({use} used) -> {out}")


if __name__ == "__main__":
    main()
