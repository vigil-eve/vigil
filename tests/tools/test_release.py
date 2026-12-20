"""Tests for tools/release.py's files step: the fixed-name copy for the website's direct link.

    python -m unittest discover -s tests/tools
"""

import contextlib
import hashlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import release  # noqa: E402


class FilesTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.version = release.versions()["src-tauri/tauri.conf.json"]
        self.tag = f"v{self.version}"
        self.folder = Path(self.tmp.name) / "release"
        self.folder.mkdir()
        self.exe = self.folder / f"Vigil_{self.version}_x64-setup.exe"
        self.exe.write_bytes(b"MZ example installer bytes")
        (self.folder / (self.exe.name + ".sig")).write_text("example-signature\n", encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def run_files(self):
        with contextlib.redirect_stdout(io.StringIO()):
            release.files(self.folder, self.tag, "vigil-eve/vigil")

    def sums(self):
        lines = (self.folder / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines()
        return {name: digest for digest, name in (line.split("  ") for line in lines)}

    def test_fixed_copy_is_identical_and_in_the_sums(self):
        self.run_files()
        fixed = self.folder / release.FIXED
        self.assertEqual(fixed.read_bytes(), self.exe.read_bytes())
        sums = self.sums()
        self.assertEqual(sums[release.FIXED], sums[self.exe.name])
        self.assertEqual(sums[release.FIXED], hashlib.sha256(self.exe.read_bytes()).hexdigest())
        self.assertEqual(set(sums), {release.FIXED, self.exe.name, self.exe.name + ".sig", "latest.json"})

    def test_updater_keeps_the_versioned_installer(self):
        self.run_files()
        latest = json.loads((self.folder / "latest.json").read_text(encoding="utf-8"))
        for platform in latest["platforms"].values():
            self.assertTrue(platform["url"].endswith(f"/{self.tag}/{self.exe.name}"))
            self.assertEqual(platform["signature"], "example-signature")
        self.assertNotIn(release.FIXED, json.dumps(latest))

    def test_running_again_is_the_same(self):
        self.run_files()
        first = self.sums()
        self.run_files()  # the copy from the first run is not taken for a second installer
        self.assertEqual(self.sums()[release.FIXED], first[release.FIXED])

    def test_notes_name_the_copy(self):
        self.run_files()
        notes = (self.folder.parent / "release-notes.md").read_text(encoding="utf-8")
        self.assertIn(f"`Vigil-setup.exe` is the same file as `Vigil_{self.version}_x64-setup.exe`", notes)


if __name__ == "__main__":
    unittest.main()
