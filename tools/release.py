"""Helpers for the release workflow (.github/workflows/release.yml).

    python tools/release.py version v0.1.0
        Stops unless the tag matches the version in src-tauri/tauri.conf.json,
        src-tauri/Cargo.toml and package.json (SignPath needs one version across the build).

    python tools/release.py files <folder> v0.1.0 <owner/repo>
        In a folder holding the signed installer and its .sig: writes latest.json (what installed
        copies read at the fixed address in CLAUDE.md), a byte-identical copy of the installer named
        Vigil-setup.exe (for the website's direct link, releases/latest/download/Vigil-setup.exe;
        the updater keeps using the versioned file) and SHA256SUMS.txt there, and the release
        notes (from .github/release-notes.md) next to the folder.
"""

import datetime
import hashlib
import json
import re
import shutil
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTES = ROOT / ".github" / "release-notes.md"
# The installer under a name that never changes, so releases/latest/download/<name> always works.
FIXED = "Vigil-setup.exe"


def versions() -> dict[str, str]:
    return {
        "src-tauri/tauri.conf.json": json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"],
        "src-tauri/Cargo.toml": tomllib.loads((ROOT / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"],
        "package.json": json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"],
    }


def check_version(tag: str) -> str:
    m = re.fullmatch(r"v(\d+\.\d+\.\d+)", tag)
    if not m:
        sys.exit(f"tag {tag!r} is not vX.Y.Z")
    wrong = {f: v for f, v in versions().items() if v != m.group(1)}
    if wrong:
        sys.exit(f"tag {tag} does not match: " + ", ".join(f"{f} says {v}" for f, v in wrong.items()))
    return m.group(1)


def files(folder: Path, tag: str, repo: str) -> None:
    version = check_version(tag)
    installers = sorted(p for p in folder.glob("*-setup.exe") if p.name != FIXED)
    if len(installers) != 1 or not installers[0].name.startswith(f"Vigil_{version}_"):
        sys.exit(f"expected one Vigil_{version}_..._setup.exe in {folder}, found {[p.name for p in installers]}")
    exe = installers[0]
    sig = exe.with_name(exe.name + ".sig")
    if not sig.exists():
        sys.exit(f"{sig.name} is missing: the updater key was not used")
    release = {
        "url": f"https://github.com/{repo}/releases/download/{tag}/{exe.name}",
        "signature": sig.read_text(encoding="utf-8").strip(),
    }
    latest = {
        "version": version,
        "notes": f"https://github.com/{repo}/releases/tag/{tag}",
        "pub_date": datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "platforms": {"windows-x86_64": release, "windows-x86_64-nsis": release},
    }
    (folder / "latest.json").write_text(json.dumps(latest, indent=2) + "\n", encoding="utf-8", newline="\n")
    fixed = folder / FIXED
    shutil.copyfile(exe, fixed)
    if hashlib.sha256(fixed.read_bytes()).digest() != hashlib.sha256(exe.read_bytes()).digest():
        sys.exit(f"{FIXED} is not the same file as {exe.name}")
    sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}" for p in sorted(folder.iterdir())
            if p.is_file() and p.name != "SHA256SUMS.txt"]
    (folder / "SHA256SUMS.txt").write_text("\n".join(sums) + "\n", encoding="utf-8", newline="\n")
    notes = NOTES.read_text(encoding="utf-8").replace("{version}", version).replace("{tag}", tag).replace("{repo}", repo)
    (folder.parent / "release-notes.md").write_text(notes, encoding="utf-8", newline="\n")
    print("\n".join(sums))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "version":
        print(check_version(sys.argv[2]))
    elif len(sys.argv) == 5 and sys.argv[1] == "files":
        files(Path(sys.argv[2]), sys.argv[3], sys.argv[4])
    else:
        sys.exit(__doc__)
