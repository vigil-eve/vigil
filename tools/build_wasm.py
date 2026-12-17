"""Builds the share page's WebAssembly file from crates/share-wasm (docs/design/SHARE.md).

    python tools/build_wasm.py

web/share/vigil.wasm is not committed: the Pages workflow builds it too.
Needs once: rustup target add wasm32-unknown-unknown
"""

import os
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target" / "web"
# Small rather than fast: one d-scan takes no time either way.
ENV = os.environ | {
    "CARGO_PROFILE_RELEASE_OPT_LEVEL": "z",
    "CARGO_PROFILE_RELEASE_LTO": "true",
    "CARGO_PROFILE_RELEASE_PANIC": "abort",
    "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1",
    "CARGO_PROFILE_RELEASE_STRIP": "true",
}
subprocess.run(
    ["cargo", "build", "--locked", "--release", "-p", "share-wasm", "--target", "wasm32-unknown-unknown", "--target-dir", str(TARGET)],
    cwd=ROOT, env=ENV, check=True,
)
out = ROOT / "web" / "share" / "vigil.wasm"
shutil.copyfile(TARGET / "wasm32-unknown-unknown" / "release" / "share_wasm.wasm", out)
print(f"{out.relative_to(ROOT)}: {out.stat().st_size // 1024} KB")
