"""Build data/sites/eveuni_sites.json: site guide cards for the PROBES tab.

Source: expo-catalog by grimmy0 (https://github.com/grimmy0/expo-catalog), whose site data is
taken from the EVE University wiki (https://wiki.eveuniversity.org) and licensed CC BY-SA 4.0.
The output is a derivative of that data, so it is CC BY-SA 4.0 too (data/sites/LICENSE-DATA).
This script is Vigil's own code (AGPL-3.0-only); it copies no code from expo-catalog.

What it keeps: what a pilot needs to run a site (where it spawns, danger, minimum ship, gate
limit, EWAR, the NPCs wave by wave with triggers, escalation, loot notes, a short description,
the wiki page). What it leaves out:
  - sites marked "removed", probe-scanner "Beacon" sites and wormhole connections;
  - wormhole-space sites that Vigil already gets from Rykki's Guide (Rykki stays the source
    for those; pass the guide's site names with --skip-names);
  - ISK estimates ("Blue loot ~X ISK" notes): Vigil shows no value estimates for this data.

Usage (from the repo root):
    git clone https://github.com/grimmy0/expo-catalog <dir>   # then: git -C <dir> checkout <commit>
    python tools/build_eveuni_sites.py <dir> data/sites/eveuni_sites.json [--skip-names names.json]

--skip-names: a JSON list of site names (or a Rykki's Guide rykki_sites.json file) whose sites
are left out. Without it, the names come from data/rykki/rykki_sites.json, so the two files never
overlap; without that file either, the built-in list below is used (Rykki's Guide 1.5, 2026-12-08).
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import sqlite3
import subprocess
import sys
from pathlib import Path

FORMAT = 1

RYKKI_FILE = Path(__file__).resolve().parent.parent / "data" / "rykki" / "rykki_sites.json"

# Fallback: site names in Rykki's Guide 1.5 (extracted 2026-12-08).
RYKKI_NAMES = [
    "Average Frontier Deposit", "Barren Perimeter Reservoir", "Bountiful Frontier Reservoir",
    "Common Perimeter Deposit", "Core Bastion", "Core Citadel", "Core Garrison", "Core Stronghold",
    "Exceptional Core Deposit", "Forgotten Core Assembly Hall", "Forgotten Core Circuitry Disassembler",
    "Forgotten Core Data Field", "Forgotten Core Information Pen", "Forgotten Frontier Conversion Module",
    "Forgotten Frontier Evacuation Center", "Forgotten Frontier Quarantine Outpost",
    "Forgotten Frontier Recursive Depot", "Forgotten Perimeter Coronation Platform",
    "Forgotten Perimeter Gateway", "Forgotten Perimeter Habitation Coils", "Forgotten Perimeter Power Array",
    "Fortification Frontier Stronghold", "Frontier Barracks", "Frontier Command Post",
    "Infrequent Core Deposit", "Instrumental Core Reservoir", "Integrated Terminus", "Isolated Core Deposit",
    "Minor Perimeter Reservoir", "Ordinary Perimeter Deposit", "Ordinary Perimeter Reservoir",
    "Oruze Osobnyk", "Outpost Frontier Stronghold", "Perimeter Ambush Point", "Perimeter Camp",
    "Perimeter Checkpoint", "Perimeter Hangar", "Phase Catalyst Node", "Quarantine Area",
    "Rarified Core Deposit", "Shattered Debris Field", "Shattered Ice Field", "Sizeable Perimeter Reservoir",
    "Sleeper Data Sanctuary", "Sleeper Information Sanctum", "Solar Cell", "Strange Energy Readings",
    "The Line", "The Mirror", "The Oruze Construct", "The Ruins of Enclave Cohort 27",
    "Token Perimeter Reservoir", "Uncommon Core Deposit", "Unexceptional Frontier Deposit",
    "Unsecured Core Backup Array", "Unsecured Core Emergence", "Unsecured Frontier Database",
    "Unsecured Frontier Digital Nexus", "Unsecured Frontier Enclave Relay", "Unsecured Frontier Receiver",
    "Unsecured Frontier Server Bank", "Unsecured Frontier Trinary Hub", "Unsecured Perimeter Amplifier",
    "Unsecured Perimeter Comms Relay", "Unsecured Perimeter Information Center",
    "Unsecured Perimeter Transponder Farm", "Unusual Core Deposit", "Vast Frontier Reservoir",
    "Vital Core Reservoir",
]

ATTRIBUTION = (
    "Site descriptions, NPC tables, escalations and loot notes from the EVE University wiki "
    "(https://wiki.eveuniversity.org) by the EVE University wiki contributors, as extracted and "
    "curated by expo-catalog (https://github.com/grimmy0/expo-catalog, grimmy0). Licensed under "
    "CC BY-SA 4.0 (https://creativecommons.org/licenses/by-sa/4.0/). Selected and reorganised "
    "for Vigil; ISK estimates removed."
)

BLUE_LOOT = re.compile(r"\s*\|?\s*Blue loot ~[\d.,]+\s*[kMB]?\s*ISK\.?\s*\|?\s*", re.I)
SPLIT = re.compile(r"\s*,\s*|\s*/\s*")


def space_tags(space: str) -> list[str]:
    """'Low, Null', 'C1-C4', 'Pochven', 'Null, Wormhole' → ['ls', 'ns'], ['c1'..'c4'], ..."""
    s = space.lower()
    tags: list[str] = []

    def add(t: str) -> None:
        if t not in tags:
            tags.append(t)

    if "k-space" in s:
        for t in ("hs", "ls", "ns"):
            add(t)
    if re.search(r"\bhigh\b", s):
        add("hs")
    if re.search(r"\blow\b", s):
        add("ls")
    if re.search(r"\bnull\b", s):
        add("ns")
    for a, b in re.findall(r"\bc(\d)\s*-\s*c?(\d)\b", s):
        for n in range(int(a), int(b) + 1):
            add(f"c{n}")
    for n in re.findall(r"\bc(\d)\b", s):
        add(f"c{n}")
    if "wormhole" in s and not any(t.startswith("c") for t in tags):
        add("wh")
    for word, tag in (("pochven", "pochven"), ("thera", "thera"), ("shattered", "shattered"), ("drifter", "drifter")):
        if word in s:
            add(tag)
    if not tags or re.search(r"\b(any|various)\b", s):
        add("any")
    return tags


def is_wormhole_space(tags: list[str]) -> bool:
    return any(t in ("wh", "thera", "shattered", "drifter") or re.fullmatch(r"c\d", t) for t in tags)


def ewar_list(text: str | None) -> list[str]:
    return [e for e in (x.strip().lower() for x in SPLIT.split(text or "")) if e]


def load_skip(path: str | None) -> set[str]:
    if not path and RYKKI_FILE.is_file():
        path = str(RYKKI_FILE)
    if not path:
        return {n.lower() for n in RYKKI_NAMES}
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    names: set[str] = set()
    if isinstance(data, list):
        names = {str(n).lower() for n in data}
    else:  # a Rykki's Guide rykki_sites.json: names only are read
        for group in data.get("combatSites", {}).values():
            names |= {s["name"].lower() for s in group}
        for key in ("gasSites", "oreSites"):
            names |= {s["name"].lower() for s in data.get(key, [])}
    return names


def build(src: Path, skip: set[str]) -> dict:
    db = sqlite3.connect(src / "src" / "expo_catalog" / "data" / "catalog.sqlite")
    db.row_factory = sqlite3.Row
    meta = {r["key"]: r["value"] for r in db.execute("select key, value from meta")}
    parsed = {s["title"]: s for s in json.loads((src / "data" / "parsed_sites.json").read_text(encoding="utf-8"))}
    try:
        commit = subprocess.run(["git", "-C", str(src), "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        commit = "unknown"

    sites, left_out = [], {"removed": 0, "beacon": 0, "wormhole_connection": 0, "in_rykki": 0}
    for r in db.execute("select * from sites order by name"):
        if r["status"] == "removed":
            left_out["removed"] += 1
            continue
        if r["category"] == "wormhole_connection":
            left_out["wormhole_connection"] += 1
            continue
        if r["scan_group"] == "Beacon":
            left_out["beacon"] += 1
            continue
        tags = space_tags(r["space"])
        if r["name"].lower() in skip:
            left_out["in_rykki"] += 1
            continue

        enemies = list(db.execute(
            "select wave, ship_class, count_min, count_max, name, tier, ewar from site_enemies where site_id = ? order by id",
            (r["id"],),
        ))
        # Trigger and note per NPC row: from the parsed wiki rows, when they line up one to one.
        extra = parsed.get(r["name"], {}).get("npc_rows", [])
        if len(extra) != len(enemies) or any((x.get("name") or "") != (e["name"] or "") for x, e in zip(extra, enemies)):
            extra = [{}] * len(enemies)

        waves: list[dict] = []
        for e, x in zip(enemies, extra):
            label = e["wave"] or "On grid"
            if not waves or waves[-1]["wave"] != label:
                waves.append({"wave": label, "spawns": []})
            trig = x.get("trigger")
            waves[-1]["spawns"].append({
                "min": e["count_min"],
                "max": e["count_max"],
                "shipClass": e["ship_class"],
                "name": e["name"],
                "tier": e["tier"],
                "ewar": ewar_list(e["ewar"]),
                "trigger": (str(trig).strip() if trig and str(trig).strip().lower() not in ("no", "false") else None),
                "note": (x.get("note") or None),
            })

        loot = BLUE_LOOT.sub(" ", r["loot_note"] or "").strip(" |") or None
        sites.append({
            "name": r["name"],
            "group": r["scan_group"],
            "signature": bool(r["is_signature"]),
            "category": r["category"],
            "space": r["space"],
            "spaceTags": tags,
            "wormholeOnly": is_wormhole_space(tags) and not any(t in ("hs", "ls", "ns", "pochven", "any") for t in tags),
            "faction": r["faction"],
            "rating": r["rating"],
            "danger": r["danger"],
            "dangerLabel": r["danger_label"],
            "minShip": r["min_ship"],
            "shipLimit": r["ship_limit"],
            "ewar": ewar_list(r["ewar"]),
            "enemies": r["enemies"],
            "waves": waves,
            "escalation": r["escalation"],
            "loot": loot,
            "description": r["description"],
            "status": r["status"],
            "source": r["source_url"],
        })

    return {
        "meta": {
            "format": FORMAT,
            "file": "eveuni_sites.json",
            "title": "Site guide for the PROBES tab (EVE University wiki, via expo-catalog)",
            "source": "EVE University wiki (wiki.eveuniversity.org), extracted and curated by expo-catalog",
            "sourceRepo": "https://github.com/grimmy0/expo-catalog",
            "sourceCommit": commit,
            "sourceBuiltAt": meta.get("built_at"),
            "sourceVersion": meta.get("version"),
            "extracted": dt.date.today().isoformat(),
            "licence": "CC BY-SA 4.0",
            "licenceUrl": "https://creativecommons.org/licenses/by-sa/4.0/",
            "licenceFile": "data/sites/LICENSE-DATA",
            "attribution": ATTRIBUTION,
            "counts": {"sites": len(sites), "leftOut": left_out},
            "fields": {
                "group": "probe-scanner group as EVE writes it (Combat Site, Data Site, Relic Site, Gas Site, Ore Site, Combat Anomaly, Ore Anomaly, Ice Anomaly)",
                "signature": "true = must be scanned down with probes; false = anomaly",
                "space / spaceTags": "where it spawns, as the wiki says; tags hs, ls, ns, c1..c6, wh, pochven, thera, shattered, drifter, any",
                "wormholeOnly": "true when the site spawns only in wormhole space (these are sites Rykki's Guide does not have)",
                "danger / dangerLabel": "0..5: n/a, Safe, Low, Medium, High, Deadly (expo-catalog's rating, from the NPCs and EWAR)",
                "minShip": "expo-catalog's suggested minimum ship",
                "shipLimit": "acceleration gate restriction, or null",
                "waves[].spawns[]": "min/max count, ship class, NPC name(s), tier (elite, commander, overseer), EWAR, trigger and note when the wiki gives them",
                "loot": "loot notes from the wiki (ISK estimates removed)",
                "status": "active, unverified (wiki page not confirmed in game) or event (seasonal)",
                "source": "the wiki page the site comes from",
            },
        },
        "sites": sites,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("expo_catalog_dir")
    ap.add_argument("out")
    ap.add_argument("--skip-names", help="JSON list of names, or a Rykki's Guide rykki_sites.json")
    a = ap.parse_args()
    out = build(Path(a.expo_catalog_dir), load_skip(a.skip_names))
    Path(a.out).write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    c = out["meta"]["counts"]
    print(f"{c['sites']} sites written to {a.out}; left out: {c['leftOut']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
