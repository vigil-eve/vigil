"""Tests for tools/virustotal.py, from saved example answers (tests/tools/virustotal/, invented in
VirusTotal's API v3 format). No network.

    python -m unittest discover -s tests/tools
"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
import urllib.error
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import virustotal as vt  # noqa: E402

DATA = Path(__file__).resolve().parent / "virustotal"
SHA = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"


def saved(name: str) -> dict:
    return json.loads((DATA / name).read_text(encoding="utf-8"))


def template_notes(version="0.1.5", repo="vigil-eve/vigil") -> str:
    text = (ROOT / ".github" / "release-notes.md").read_text(encoding="utf-8")
    return text.replace("{version}", version).replace("{repo}", repo)


class Answer:
    def __init__(self, body: dict, status=200):
        self.status = status
        self._body = json.dumps(body).encode()

    def read(self):
        return self._body

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


class FakeVT:
    """Answers requests in order from a script of (expected method and path start, status, file)."""

    def __init__(self, script):
        self.script = list(script)
        self.seen = []
        self.now = 0.0

    def clock(self):
        return self.now

    def sleep(self, s):
        self.now += s

    def open(self, req, timeout=None):
        assert req.get_header("X-apikey") == "test-key"
        assert "test-key" not in req.full_url
        self.seen.append((req.get_method(), req.full_url.removeprefix(vt.API), self.now))
        want, status, name = self.script.pop(0)
        assert f"{req.get_method()} {req.full_url.removeprefix(vt.API)}".startswith(want), (want, req.full_url)
        body = saved(name) if name else {}
        if status >= 400:
            raise urllib.error.HTTPError(req.full_url, status, "x", {}, io.BytesIO(json.dumps(body).encode()))
        return Answer(body, status)

    def client(self):
        return vt.Client("test-key", opener=self.open, sleep=self.sleep, clock=self.clock, log=lambda *a: None)


class ReportTests(unittest.TestCase):
    def test_one_machine_learning_guess(self):
        r = vt.parse_report(saved("file_report_one_ml.json"), "Vigil_0.1.5_x64-setup.exe")
        self.assertEqual(r["engines"], 68)  # malicious + suspicious + undetected + harmless
        self.assertEqual([(f["engine"], f["label"]) for f in r["flagged"]], [("Trapmine", "Suspicious.low.ml.score")])
        self.assertEqual(r["microsoft"], {"verdict": "clean", "flagged": False})
        self.assertEqual(r["warnings"], [])
        self.assertEqual(r["link"], vt.GUI + SHA)
        self.assertEqual(r["notes_item"], [
            "- VirusTotal: 1/68 (Trapmine: Suspicious.low.ml.score). Microsoft: clean.",
            f"  https://www.virustotal.com/gui/file/{SHA}",
        ])

    def test_flagged_by_microsoft_and_many(self):
        r = vt.parse_report(saved("file_report_flagged.json"), "Vigil_0.1.5_x64-setup.exe")
        self.assertEqual(r["engines"], 68)
        self.assertEqual(len(r["flagged"]), 5)
        self.assertEqual(r["flagged"][-1]["category"], "suspicious")  # malicious first
        self.assertTrue(r["microsoft"]["flagged"])
        self.assertEqual(r["microsoft"]["verdict"], "malicious: Trojan:Win32/Exampleware.A")
        w = " ".join(r["warnings"])
        self.assertIn("Microsoft flags", w)
        self.assertIn("5 engines", w)
        self.assertIn("ExampleAV (Trojan.Win32.Exampleware.abc)", w)
        self.assertNotIn("Trapmine", w)  # a guess, not a named threat
        self.assertNotIn("CrowdStrike", w)
        self.assertIn("⚠", r["notes_item"][-1])
        self.assertIn("microsoft.com/wdsi/filesubmission", r["notes_item"][-1])

    def test_named_threat_alone_warns(self):
        a = saved("file_report_one_ml.json")
        a["data"]["attributes"]["last_analysis_results"]["Trapmine"]["result"] = "Trojan.Win32.Exampleware"
        r = vt.parse_report(a, "x.exe")
        self.assertEqual(len(r["warnings"]), 1)
        self.assertIn("Named threat", r["warnings"][0])

    def test_microsoft_without_verdict(self):
        a = saved("file_report_one_ml.json")
        a["data"]["attributes"]["last_analysis_results"]["Microsoft"]["category"] = "timeout"
        self.assertEqual(vt.parse_report(a, "x.exe")["microsoft"]["verdict"], "no verdict (timeout)")
        del a["data"]["attributes"]["last_analysis_results"]["Microsoft"]
        self.assertFalse(vt.parse_report(a, "x.exe")["microsoft"]["flagged"])

    def test_guess_labels(self):
        for label in ["Suspicious.low.ml.score", "win/malicious_confidence_60% (W)", "ML.Attribute.HighConfidence",
                      "Static AI - Suspicious PE", "W32.AIDetectMalware", "Unsafe", "Artemis!0A1B2C3D4E5F",
                      "Gen:Variant.Example.1", "Trojan.GenericKD.1234", "Malicious (score: 99)", "Heur.Suspicious.PE",
                      "Trojan:Win32/Wacatac.B!ml", "", None]:
            self.assertTrue(vt.is_guess(label), label)
        for label in ["Trojan.Win32.Exampleware.abc", "Trojan:Win32/Exampleware.A", "PUA:Win32/Presenoker",
                      "Win32.Backdoor.Example"]:
            self.assertFalse(vt.is_guess(label), label)

    def test_many_flagged_are_shortened_in_the_notes(self):
        a = saved("file_report_flagged.json")
        res = a["data"]["attributes"]["last_analysis_results"]
        for i in range(3):
            res[f"Extra{i}"] = {"category": "suspicious", "engine_name": f"Extra{i}", "result": "Heur.X"}
        line = vt.parse_report(a, "x.exe")["notes_item"][0]
        self.assertIn("and 3 more", line)


class NotesTests(unittest.TestCase):
    ITEM = ["- VirusTotal: 1/68 (Trapmine: Suspicious.low.ml.score). Microsoft: clean.",
            f"  https://www.virustotal.com/gui/file/{SHA}"]

    def test_template_line_replaced_and_nothing_else(self):
        before = template_notes()
        after = vt.replace_notes_line(before, self.ITEM)
        b, a = before.splitlines(), after.splitlines()
        old = [line for line in b if line not in a]
        self.assertEqual(len(old), 2)  # the template's placeholder item and its second line
        self.assertTrue(old[0].startswith("- VirusTotal"))
        self.assertTrue(old[1].startswith("  "))
        self.assertEqual([line for line in a if line not in b], self.ITEM)
        self.assertLess(a.index(self.ITEM[0]), a.index(next(x for x in a if x.startswith("Until code signing"))))
        self.assertEqual(vt.replace_notes_line(after, self.ITEM), after)  # running twice changes nothing

    def test_hand_written_line_with_continuation(self):
        before = ("Vigil 0.1.4\n\n**Check your download** (optional):\n- SHA-256: x\n  more\n"
                  "- VirusTotal report: \n   https://www.virustotal.com/gui/file/old\n\nUntil code signing\n")
        after = vt.replace_notes_line(before, self.ITEM)
        self.assertEqual(after, "Vigil 0.1.4\n\n**Check your download** (optional):\n- SHA-256: x\n  more\n"
                                + "\n".join(self.ITEM) + "\n\nUntil code signing\n")

    def test_no_line_adds_it_at_the_end_of_the_list(self):
        before = "A\r\n\r\n**Check your download** (optional):\r\n- SHA-256: x\r\n  y\r\n\r\nB\r\n"
        after = vt.replace_notes_line(before, self.ITEM)
        self.assertEqual(after, "A\r\n\r\n**Check your download** (optional):\r\n- SHA-256: x\r\n  y\r\n"
                                + "\r\n".join(self.ITEM) + "\r\n\r\nB\r\n")

    def test_virustotal_outside_the_list_is_left_alone(self):
        before = "**Check your download**\n- SHA-256: x\n\n- VirusTotal elsewhere\n"
        after = vt.replace_notes_line(before, self.ITEM)
        self.assertIn("- VirusTotal elsewhere", after)
        self.assertEqual(after.count("- VirusTotal"), 2)

    def test_notes_command_keeps_crlf(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            (d / "r.json").write_text(json.dumps({"notes_item": self.ITEM}), encoding="utf-8")
            (d / "in.md").write_bytes(template_notes().replace("\r\n", "\n").replace("\n", "\r\n").encode())
            vt.main(["notes", str(d / "r.json"), str(d / "in.md"), str(d / "out.md")])
            out = (d / "out.md").read_bytes()
            self.assertIn(("\r\n".join(self.ITEM) + "\r\n").encode(), out)
            self.assertNotIn(b"\n", out.replace(b"\r\n", b""))

    def test_no_section(self):
        with self.assertRaises(ValueError):
            vt.replace_notes_line("no list here\n", self.ITEM)


class ScanTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.file = Path(self.tmp.name) / "Vigil_0.1.5_x64-setup.exe"
        self.file.write_bytes(b"example")

    def tearDown(self):
        self.tmp.cleanup()

    def run_scan(self, fake):
        return vt.scan(fake.client(), self.file, SHA, clock=fake.clock, log=lambda *a: None)

    def test_known_file_is_not_uploaded(self):
        fake = FakeVT([("GET /files/" + SHA, 200, "file_report_one_ml.json")])
        self.run_scan(fake)
        self.assertEqual([m for m, *_ in fake.seen], ["GET"])

    def test_upload_then_poll(self):
        fake = FakeVT([
            ("GET /files/", 404, "not_found.json"),
            ("POST /files", 200, "upload.json"),
            ("GET /analyses/", 200, "analysis_queued.json"),
            ("GET /analyses/", 429, "quota.json"),
            ("GET /analyses/", 200, "analysis_completed.json"),
            ("GET /files/" + SHA, 200, "file_report_one_ml.json"),
        ])
        answer = self.run_scan(fake)
        self.assertTrue(vt.has_results(answer))
        times = [t for *_, t in fake.seen]
        gaps = [b - a for a, b in zip(times, times[1:])]
        self.assertTrue(all(g >= vt.MIN_GAP for g in gaps), gaps)  # never more than 4 a minute
        for i in range(len(times)):  # and never 5 within any minute
            self.assertLessEqual(sum(1 for t in times if times[i] <= t < times[i] + 60), 4)

    def test_known_but_pending_polls_the_file(self):
        fake = FakeVT([
            ("GET /files/", 200, "file_report_pending.json"),
            ("GET /files/", 200, "file_report_pending.json"),
            ("GET /files/", 200, "file_report_one_ml.json"),
        ])
        self.assertTrue(vt.has_results(self.run_scan(fake)))
        self.assertNotIn("POST", [m for m, *_ in fake.seen])

    def test_timeout_is_no_result(self):
        fake = FakeVT([("GET /files/", 404, "not_found.json"), ("POST /files", 200, "upload.json")]
                      + [("GET /analyses/", 200, "analysis_queued.json")] * 100)
        with self.assertRaises(vt.NoResult) as e:
            self.run_scan(fake)
        self.assertIn("15 minutes", str(e.exception))

    def test_wrong_key_is_no_result_and_hides_the_key(self):
        fake = FakeVT([("GET /files/", 401, "wrong_key.json")])
        with self.assertRaises(vt.NoResult) as e:
            self.run_scan(fake)
        self.assertIn("WrongCredentialsError", str(e.exception))
        self.assertNotIn("test-key", str(e.exception))

    def test_network_error_retries_then_gives_up(self):
        calls = []

        def broken(req, timeout=None):
            calls.append(1)
            raise urllib.error.URLError("down")

        c = vt.Client("test-key", opener=broken, sleep=lambda s: None, clock=lambda: 0.0, log=lambda *a: None)
        with self.assertRaises(vt.NoResult):
            vt.scan(c, self.file, SHA, clock=lambda: 0.0, log=lambda *a: None)
        self.assertEqual(len(calls), vt.NETWORK_TRIES)

    def test_upload_is_multipart_with_the_file(self):
        body, ctype = vt.multipart('a "b".exe', b"\x00bytes")
        boundary = ctype.split("boundary=")[1]
        self.assertTrue(body.startswith(f"--{boundary}\r\n".encode()))
        self.assertIn(b'name="file"; filename="a__b_.exe"', body)
        self.assertTrue(body.endswith(f"\r\n--{boundary}--\r\n".encode()))


class CheckTests(unittest.TestCase):
    def test_sums_mismatch_is_no_result(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "x.exe"
            f.write_bytes(b"a")
            sums = Path(d) / "SHA256SUMS.txt"
            sums.write_text("00  x.exe\n", encoding="utf-8")
            with self.assertRaises(vt.NoResult):
                vt.check_sums(f, "ab", sums)
            sums.write_text("ab  other.exe\n", encoding="utf-8")
            with self.assertRaises(vt.NoResult):
                vt.check_sums(f, "ab", sums)
            sums.write_text("AB  x.exe\n", encoding="utf-8")
            vt.check_sums(f, "ab", sums)

    def test_sums_with_the_fixed_name_copy(self):
        # From 0.1.5 SHA256SUMS.txt also lists Vigil-setup.exe, the same file under a fixed name.
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "Vigil_0.1.5_x64-setup.exe"
            f.write_bytes(b"a")
            sums = Path(d) / "SHA256SUMS.txt"
            sums.write_text("ab  Vigil-setup.exe\nab  Vigil_0.1.5_x64-setup.exe\n"
                            "cd  Vigil_0.1.5_x64-setup.exe.sig\nef  latest.json\n", encoding="utf-8")
            vt.check_sums(f, "ab", sums)
            sums.write_text("ab  Vigil-setup.exe\n00  Vigil_0.1.5_x64-setup.exe\n", encoding="utf-8")
            with self.assertRaises(vt.NoResult):
                vt.check_sums(f, "ab", sums)  # the copy's line never stands in for the installer's

    def test_summary_shows_counts_microsoft_and_engines(self):
        r = vt.parse_report(saved("file_report_flagged.json"), "Vigil_0.1.5_x64-setup.exe")
        md = vt.summary_markdown(r, dry_run=False)
        self.assertIn("**5/68** engines flag", md)
        self.assertIn("**Microsoft:** malicious: Trojan:Win32/Exampleware.A", md)
        self.assertIn("| ExampleAV | malicious | `Trojan.Win32.Exampleware.abc` |", md)
        self.assertIn("> [!WARNING]", md)
        self.assertIn("Submit to Microsoft", md)
        self.assertIn("Dry run", vt.summary_markdown(r, dry_run=True))

    def test_missing_key_fails_with_a_message(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "x.exe"
            f.write_bytes(b"a")
            summary = Path(d) / "summary.md"
            env = vt.os.environ.pop("VT_API_KEY", None)
            try:
                with contextlib.redirect_stdout(io.StringIO()) as out:
                    code = vt.main(["check", str(f), "--report", str(Path(d) / "r.json"), "--summary", str(summary)])
            finally:
                if env is not None:
                    vt.os.environ["VT_API_KEY"] = env
            self.assertEqual(code, 1)
            self.assertIn("VT_API_KEY is not set", summary.read_text(encoding="utf-8"))
            self.assertIn("::error::", out.getvalue())


if __name__ == "__main__":
    unittest.main()
