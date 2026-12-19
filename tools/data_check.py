#!/usr/bin/env python3
"""Weekly data freshness check (.github/workflows/data-check.yml); also runs on a PC.

Rebuilds the two shipped site files from their sources with their own tools, and keeps a new
file only when its data changed (dates alone don't count):
  1. data/rykki/rykki_sites.json from Rykki's Guide, the published sheet
     (tools/rykki/fetch_rykki_parts.mjs runs extract_rykki.js, then build_rykki_sites.py and
     verify_rykki_sites.py, which must pass);
  2. data/sites/eveuni_sites.json from expo-catalog's latest commit (build_eveuni_sites.py; it
     leaves out ISK estimates and every site in the new Rykki file, as it always does).
Writes a Markdown summary per source (sites added, removed and changed, with the fields that
changed, and the source's date or commit) for the pull request.

Usage (from the repo root): python tools/data_check.py --summary <file> [--work <folder>]
Exit 0 with or without changes ("changed=true/false" goes to $GITHUB_OUTPUT when set); exit 1 if a
build or the Rykki check fails.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RYKKI = ROOT / "data" / "rykki" / "rykki_sites.json"
EVEUNI = ROOT / "data" / "sites" / "eveuni_sites.json"
EXPO_REPO = "https://github.com/grimmy0/expo-catalog"
# Rykki's ISK figures: the sheet refreshes its gas and ore prices by itself, so a change in these
# alone opens no pull request (owner, 2026-12-19). They still go in with any real change.
ISK_KEYS = {"blueLoot", "iskPerEhp", "iskPerEhpMin", "iskPerEhpMax", "estimatedValue", "iskPerM3", "isk"}
MAX_SITES_LISTED = 60


def run(*cmd: str, cwd: Path = ROOT) -> str:
    print("+", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8")
    sys.stdout.write(r.stdout)
    sys.stderr.write(r.stderr)
    if r.returncode:
        raise SystemExit(f"failed ({r.returncode}): {' '.join(cmd)}")
    return r.stdout


def load(p: Path) -> dict:
    return json.loads(p.read_text(encoding="utf-8"))


def changed_fields(a, b, path: str = "") -> list[str]:
    """Paths of the leaves that differ, list indexes folded ('waves[].dps')."""
    if type(a) is not type(b):
        return [path or "(whole entry)"]
    if isinstance(a, dict):
        out: list[str] = []
        for k in list(a) + [k for k in b if k not in a]:
            out += changed_fields(a.get(k), b.get(k), f"{path}.{k}" if path else k)
        return out
    if isinstance(a, list):
        if len(a) != len(b):
            return [f"{path} (count {len(a)} → {len(b)})"]
        out = []
        for x, y in zip(a, b):
            out += changed_fields(x, y, f"{path}[]")
        return out
    return [] if a == b else [path]


def without_isk(x):
    """The data with every ISK figure taken out, to compare what isn't price."""
    if isinstance(x, dict):
        return {k: without_isk(v) for k, v in x.items() if k not in ISK_KEYS}
    if isinstance(x, list):
        return [without_isk(v) for v in x]
    return x


def unique(xs: list[str]) -> list[str]:
    return list(dict.fromkeys(xs))


def diff_entries(old: dict[str, dict], new: dict[str, dict]) -> tuple[list[str], list[str], dict[str, list[str]]]:
    added = [k for k in new if k not in old]
    removed = [k for k in old if k not in new]
    changed = {k: unique(changed_fields(old[k], new[k])) for k in old if k in new and old[k] != new[k]}
    return added, removed, changed


def section(title: str, added: list[str], removed: list[str], changed: dict[str, list[str]]) -> list[str]:
    lines = [f"**{title}:** {len(added)} added, {len(removed)} removed, {len(changed)} changed."]
    if not (added or removed or changed):
        return lines
    lines.append("")
    n = 0
    for k in added:
        if n < MAX_SITES_LISTED:
            lines.append(f"- added: {k}")
        n += 1
    for k in removed:
        if n < MAX_SITES_LISTED:
            lines.append(f"- removed: {k}")
        n += 1
    for k, fields in changed.items():
        if n < MAX_SITES_LISTED:
            shown = ", ".join(f"`{f}`" for f in fields[:12]) + (f" and {len(fields) - 12} more" if len(fields) > 12 else "")
            lines.append(f"- changed: {k}: {shown}")
        n += 1
    if n > MAX_SITES_LISTED:
        lines.append(f"- … and {n - MAX_SITES_LISTED} more")
    return lines


# --- Rykki's Guide -----------------------------------------------------------------------------

def rykki_entries(d: dict) -> dict[str, dict[str, dict]]:
    sites = {f"{c.upper()} · {s['name']}": s for c, group in d["combatSites"].items() for s in group}
    sites |= {f"Gas · {s['name']}": s for s in d["gasSites"]}
    sites |= {f"Ore · {s['name']}": s for s in d["oreSites"]}
    return {
        "Sites": sites,
        "Sleeper types": d["sleepers"],
        "Drifter and Upgraded Avenger": {"Drifter": d["drifter"], "Upgraded Avenger": d["avenger"]},
    }


def check_rykki(work: Path) -> tuple[bool, list[str]]:
    parts = work / "rykki_parts"
    run("node", "tools/rykki/fetch_rykki_parts.mjs", str(parts))
    updated = load(parts / "source.json").get("updatedAt")
    old = load(RYKKI)
    trial = work / "rykki_trial.json"
    run(sys.executable, "tools/rykki/build_rykki_sites.py", str(parts), str(trial))
    new = load(trial)
    old_when = old["meta"]["sourceUpdatedAt"].split(" ")[0]
    head = ["### Rykki's Guide", "",
            f"Source: the published sheet, \"Updated at\" {updated or 'unknown'} "
            f"(this file had {old_when}, extracted {old['meta']['extracted']})."]
    data = lambda d: without_isk({k: v for k, v in d.items() if k != "meta"})
    if data(new) == data(old):
        note = "Only ISK figures moved: prices alone open no pull request." if new != old else "No change."
        return False, head + ["", note]
    # Changed: build the real file with today's dates, then the guide's own check must pass.
    extra = ["--extracted", dt.date.today().isoformat()]
    if updated:
        extra += ["--source-updated", updated]
    run(sys.executable, "tools/rykki/build_rykki_sites.py", str(parts), str(RYKKI), *extra)
    run(sys.executable, "tools/rykki/verify_rykki_sites.py", str(RYKKI))
    new = load(RYKKI)
    lines = head
    o, n = rykki_entries(old), rykki_entries(new)
    for title in o:
        oi = {k: without_isk(v) for k, v in o[title].items()}
        ni = {k: without_isk(v) for k, v in n[title].items()}
        lines += [""] + section(title, *diff_entries(oi, ni))
    priced = sum(1 for k in o["Sites"] if k in n["Sites"] and o["Sites"][k] != n["Sites"][k]
                 and without_isk(o["Sites"][k]) == without_isk(n["Sites"][k]))
    if priced:
        lines += ["", f"Also: ISK figures updated in {priced} other sites (not listed)."]
    return True, lines


# --- EVE University wiki via expo-catalog --------------------------------------------------------

def check_eveuni(work: Path) -> tuple[bool, list[str]]:
    src = work / "expo-catalog"
    if src.exists():  # an earlier clone; git's pack files are read-only on Windows
        shutil.rmtree(src, onerror=lambda f, p, _: (os.chmod(p, stat.S_IWRITE), f(p)))
    run("git", "clone", "--quiet", "--depth", "1", EXPO_REPO, str(src))
    commit = run("git", "-C", str(src), "rev-parse", "HEAD").strip()
    date = run("git", "-C", str(src), "log", "-1", "--format=%cI").strip()
    old = load(EVEUNI)
    trial = work / "eveuni_trial.json"
    # Skip names come from data/rykki/rykki_sites.json, already refreshed above if it changed.
    run(sys.executable, "tools/build_eveuni_sites.py", str(src), str(trial))
    new = load(trial)
    old_commit = old["meta"]["sourceCommit"]
    head = ["### Site guide (EVE University wiki, via expo-catalog)", "",
            f"Source: expo-catalog commit [`{commit[:12]}`]({EXPO_REPO}/commit/{commit}) of {date}, "
            f"built {new['meta'].get('sourceBuiltAt')}. This file had [`{old_commit[:12]}`]({EXPO_REPO}/commit/{old_commit})"
            + (f" ([changes]({EXPO_REPO}/compare/{old_commit}...{commit}))." if old_commit != commit else " (same commit).")]
    if new["sites"] == old["sites"] and new["meta"]["counts"] == old["meta"]["counts"]:
        return False, head + ["", "No change."]
    shutil.copyfile(trial, EVEUNI)
    o = {s["name"]: s for s in old["sites"]}
    n = {s["name"]: s for s in new["sites"]}
    lines = head + [""] + section("Sites", *diff_entries(o, n))
    if new["meta"]["counts"] != old["meta"]["counts"]:
        lines += ["", f"Counts: {old['meta']['counts']} → {new['meta']['counts']}"]
    return True, lines


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--summary", required=True, help="Markdown summary to write (the PR body)")
    ap.add_argument("--work", help="work folder outside the repo (default: a temporary one)")
    a = ap.parse_args()
    work = Path(a.work) if a.work else Path(tempfile.mkdtemp(prefix="vigil-data-check-"))
    work.mkdir(parents=True, exist_ok=True)

    r_changed, r_lines = check_rykki(work)
    e_changed, e_lines = check_eveuni(work)
    changed = r_changed or e_changed

    which = [n for n, c in (("data/rykki/rykki_sites.json", r_changed), ("data/sites/eveuni_sites.json", e_changed)) if c]
    body = ["## Weekly data check", "",
            (f"Changed: {', '.join(f'`{w}`' for w in which)}." if changed else "No change in either file."),
            "Built by `tools/data_check.py` with the files' own build tools (ISK estimates left out of the site "
            "guide, Rykki's sites left out of it as usual).",
            "", "Before merging: read the changes, run the tests, then release a patch version "
            "(docs/GOING_PUBLIC.md, \"Data updates\").",
            "", *r_lines, "", *e_lines, ""]
    text = "\n".join(body)
    if len(text) > 60000:
        text = text[:60000] + "\n\n… (cut: the full list is in the workflow run's log)\n"
    Path(a.summary).write_text(text, encoding="utf-8")
    print(text)
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as f:
            f.write(f"changed={'true' if changed else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
