"""Builds THIRD_PARTY_LICENSES.html: every Rust crate and npm package shipped in Vigil, with its
licence text. Settings > About opens the copy that comes with Vigil.

    python tools/build_licences.py

Needs cargo-about 0.9.3 (cargo install cargo-about --version 0.9.3 --locked --features cli) and
`npm ci` (for node_modules). Fails, and lists the package, when a licence is not one that can ship
inside an AGPL-3.0 program (the list is in tools/licences/about.toml) or cannot be read. The release
workflow runs it before every build. Do not edit the output by hand.
"""

import html
import json
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = ROOT / "tools" / "licences" / "about.toml"
OUT = ROOT / "THIRD_PARTY_LICENSES.html"
ACCEPTED = set(tomllib.loads(CONFIG.read_text(encoding="utf-8"))["accepted"])


def rust() -> dict:
    """Shipped crates and their licences, from cargo-about (offline, Cargo.lock as is)."""
    # cargo-about reads the whole lock file, other platforms' crates too: download them first.
    subprocess.run(["cargo", "fetch", "--locked", "--manifest-path", str(ROOT / "Cargo.toml")], check=True)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "about.json"
        run = subprocess.run(
            ["cargo", "about", "generate", "--frozen", "--format", "json",
             "--manifest-path", str(ROOT / "src-tauri" / "Cargo.toml"), "-c", str(CONFIG), "-o", str(out)],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        if run.returncode != 0:
            print(re.sub(r"\x1b\[[0-9;]*m", "", run.stderr), file=sys.stderr)
            sys.exit("cargo-about failed (see above): a crate's licence is not accepted or could not be read, or a crate is missing")
        return json.loads(out.read_text(encoding="utf-8"))


def allowed(expression: str) -> bool:
    """True when an SPDX expression can be met with accepted licences (OR: one side, AND: both)."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression)
    pos = 0

    def term() -> bool:
        nonlocal pos
        token = tokens[pos]
        pos += 1
        if token == "(":
            value = either()
            pos += 1  # ")"
            return value
        if pos < len(tokens) and tokens[pos] == "WITH":
            token = f"{token} WITH {tokens[pos + 1]}"
            pos += 2
        return token in ACCEPTED

    def both() -> bool:
        nonlocal pos
        value = term()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            value = term() and value
        return value

    def either() -> bool:
        nonlocal pos
        value = both()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            value = both() or value
        return value

    try:
        return bool(tokens) and either() and pos == len(tokens)
    except IndexError:
        return False


def npm() -> list[dict]:
    """The npm packages bundled into the app's pages: `dependencies` and theirs, not dev tools."""
    found: dict[str, dict] = {}
    todo = list(json.loads((ROOT / "package.json").read_text(encoding="utf-8")).get("dependencies", {}))
    while todo:
        name = todo.pop()
        if name in found:
            continue
        folder = ROOT / "node_modules" / name
        if not (folder / "package.json").exists():
            sys.exit(f"{name} is not in node_modules: run npm ci first")
        meta = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        texts = [p.read_text(encoding="utf-8", errors="replace").strip()
                 for p in sorted(folder.iterdir()) if re.match(r"(?i)(licen[cs]e|copying)", p.name) and p.is_file()]
        found[name] = {"name": name, "version": meta.get("version", ""), "license": meta.get("license", ""),
                       "texts": texts}
        todo += list(meta.get("dependencies", {}))
    bad = [f"{p['name']} {p['version']}: {p['license'] or 'no licence'}" for p in found.values()
           if not allowed(p["license"]) or not p["texts"]]
    if bad:
        sys.exit("npm licence not accepted, or licence text missing:\n  " + "\n  ".join(bad))
    return sorted(found.values(), key=lambda p: p["name"])


def page(about: dict, packages: list[dict]) -> str:
    e = html.escape
    crates = sorted(((c["package"]["name"], c["package"]["version"], c["license"]) for c in about["crates"]))
    parts = [
        "<!DOCTYPE html>",
        '<html lang="en"><head><meta charset="utf-8">',
        "<title>Vigil: third-party licences</title>",
        "<style>body{font:14px/1.5 system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem}"
        "pre{white-space:pre-wrap;background:#f4f4f4;padding:.75rem;font-size:12px}"
        "td{padding:0 1rem 0 0;vertical-align:top}h3{margin-bottom:.25rem}.by{color:#555}</style>",
        "</head><body>",
        "<h1>Third-party licences</h1>",
        "<p>Vigil is licensed under the GNU Affero General Public License, version 3 only (AGPL-3.0-only); "
        "see LICENSE. It is built with the open-source libraries below, each under its own licence. "
        "Data, voice clips, fonts and adapted code are credited in THIRD_PARTY_NOTICES.md.</p>",
        "<p>This file is generated by tools/build_licences.py from Cargo.lock and package.json.</p>",
        f"<h2>Rust crates ({len(crates)})</h2><table>",
    ]
    parts += [f"<tr><td>{e(n)}</td><td>{e(v)}</td><td>{e(l)}</td></tr>" for n, v, l in crates]
    parts.append("</table>")
    parts.append(f"<h2>npm packages ({len(packages)})</h2><table>")
    parts += [f"<tr><td>{e(p['name'])}</td><td>{e(p['version'])}</td><td>{e(p['license'])}</td></tr>" for p in packages]
    parts.append("</table><h2>Licence texts: Rust crates</h2>")
    for lic in sorted(about["licenses"], key=lambda l: (l["id"], l["text"])):
        users = sorted({f"{u['crate']['name']} {u['crate']['version']}" for u in lic["used_by"]})
        parts.append(f"<h3>{e(lic['name'])}</h3><p class=\"by\">Used by: {e(', '.join(users))}</p>"
                     f"<pre>{e(lic['text'].strip())}</pre>")
    parts.append("<h2>Licence texts: npm packages</h2>")
    for p in packages:
        parts.append(f"<h3>{e(p['name'])} {e(p['version'])} ({e(p['license'])})</h3>")
        parts += [f"<pre>{e(t)}</pre>" for t in p["texts"]]
    parts.append("</body></html>")
    return "\n".join(parts) + "\n"


def main() -> None:
    about = rust()
    packages = npm()
    OUT.write_text(page(about, packages), encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {len(about['crates'])} crates, {len(packages)} npm packages, all licences accepted")


if __name__ == "__main__":
    main()
