"""Downloads EVEShipFit's data files for the dogma engine (fit -> shield, armor, hull).

The files are CCP's static data, prepared by EVEShipFit (npm package @eveshipfit/sde). Vigil
supports English EVE clients only (owner, 2026-12-13), so names.dat (type names in EVE's other
languages, 15 MB) is no longer fetched or shipped:
- sde.dat    everything the engine needs to calculate a fit (English names)
- LICENSE, LICENSE.EVE  EVEShipFit's MIT licence and CCP's developer licence

They go to data/esf/, which git ignores (25 MB of binaries stay out of the repo); the app
build bundles them. This runs at build time only: Vigil itself never downloads them.

Usage: python tools/fetch_esf_data.py [out folder, default data/esf]
"""

import base64
import hashlib
import io
import pathlib
import sys
import tarfile
import urllib.request

VERSION = "14.3813659.0"
URL = f"https://registry.npmjs.org/@eveshipfit/sde/-/sde-{VERSION}.tgz"
# npm's sha512 integrity for this exact version.
INTEGRITY = "sha512-1Ee1o4LQ3LDVEjXvpmDodHYNu/BVLeCmOu4TrvJTA/QQrPLQ8qb1fJgP/2/XVrGskPs0mUj+5lFbxqhG2lmHvQ=="
FILES = {
    "package/dist/sde.dat": "sde.dat",
    "package/LICENSE": "LICENSE",
    "package/LICENSE.EVE": "LICENSE.EVE",
}


def main() -> None:
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "data/esf")
    req = urllib.request.Request(URL, headers={"User-Agent": "vigil-build (fetch_esf_data.py)"})
    with urllib.request.urlopen(req, timeout=120) as r:
        data = r.read()
    got = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
    if got != INTEGRITY:
        sys.exit(f"checksum mismatch for {URL}: refusing the download")
    out.mkdir(parents=True, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        for member, name in FILES.items():
            f = tar.extractfile(member)
            if f is None:
                sys.exit(f"{member} missing from the package")
            (out / name).write_bytes(f.read())
    (out / "VERSION").write_text(VERSION + "\n", encoding="utf-8")
    sizes = ", ".join(f"{n} {(out / n).stat().st_size:,} bytes" for n in FILES.values())
    print(f"@eveshipfit/sde {VERSION} -> {out}: {sizes}")


if __name__ == "__main__":
    main()
