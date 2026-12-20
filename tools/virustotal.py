"""VirusTotal check for the release workflow (.github/workflows/release.yml). Standard library only.

    python tools/virustotal.py check <file> --report <report.json> [--sums SHA256SUMS.txt]
                                            [--summary <summary.md>] [--dry-run]
        Hashes the file (and checks it against its line in SHA256SUMS.txt when --sums is given),
        asks VirusTotal for the file's report, uploads it only if VirusTotal doesn't know it, waits
        for the analysis (polling every 20 s, up to 15 min), then writes the report as JSON and,
        in Markdown, to the summary file (the job summary in GitHub Actions).
        The key is read from the environment variable VT_API_KEY, sent only in the x-apikey header,
        and never printed or written anywhere.
        Exit 0: a result (even a bad one: the warnings are in the summary and the report).
        Exit 1: no result at all (refused key, network, timeout, wrong hash).

    python tools/virustotal.py notes <report.json> <notes-in.md> <notes-out.md>
        Puts the report's line in the release notes in place of the VirusTotal line of the
        "Check your download" list (or adds it at the end of that list). Nothing else changes.

The public API allows 4 requests a minute: every request here waits until at least 16 s after the
one before, and a 429 waits a minute and tries again.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

API = "https://www.virustotal.com/api/v3"
GUI = "https://www.virustotal.com/gui/file/"
MAX_UPLOAD = 32 * 1024 * 1024
POLL_EVERY = 20  # seconds between polls of the analysis
MIN_GAP = 16  # seconds between any two requests: at most 4 a minute
POLL_FOR = 15 * 60  # seconds to wait for the analysis
RATE_LIMIT_WAIT = 60  # seconds to wait after a 429
NETWORK_TRIES = 3

MICROSOFT = "Microsoft"
MICROSOFT_SUBMIT = ("Submit to Microsoft (microsoft.com/wdsi/filesubmission, Software developer) "
                    "before publishing.")
FLAG = ("malicious", "suspicious")
CLEAN = ("undetected", "harmless")
# Engines counted in "x/y", as on VirusTotal's page: the ones that gave a verdict.
VERDICT = FLAG + CLEAN
# A label with one of these words is a guess (machine learning, heuristic, reputation), not a named
# threat. Compared with the label's words (split on anything but letters and digits), lower case.
GUESS_WORDS = {
    "ml", "ai", "heur", "heuristic", "heuristics", "generic", "gen", "genetic", "suspicious", "score",
    "confidence", "behavior", "behaviour", "unsafe", "malicious", "malware", "reputation", "cloud",
    "artemis", "variant", "static", "attribute", "susgen", "detected", "lowconfidence",
    "highconfidence", "deepscan", "predicted", "probably",
}
GUESS_PARTS = ("aidetect", "confidence", "heur", "generic", "susgen")
VT_LINE = re.compile(r"^- VirusTotal\b")
CHECK_HEADING = "**Check your download**"


class NoResult(Exception):
    """No result at all: the job fails and the owner checks by hand."""


# ---------- reading VirusTotal's answers ----------

def is_guess(label: str | None) -> bool:
    if not label:
        return True
    words = [w for w in re.split(r"[^a-z0-9]+", label.lower()) if w]
    return any(w in GUESS_WORDS for w in words) or any(p in w for w in words for p in GUESS_PARTS)


def parse_report(answer: dict, name: str) -> dict:
    """The parts of a file report (GET /files/{sha256}) the release needs."""
    data = answer.get("data") or {}
    attrs = data.get("attributes") or {}
    sha256 = attrs.get("sha256") or data.get("id") or ""
    stats = {k: int(v) for k, v in (attrs.get("last_analysis_stats") or {}).items()}
    results = attrs.get("last_analysis_results") or {}
    flagged = sorted(
        ({"engine": r.get("engine_name") or engine, "category": r.get("category"), "label": r.get("result") or ""}
         for engine, r in results.items() if r.get("category") in FLAG),
        key=lambda f: (f["category"] != "malicious", f["engine"].lower()))
    ms = results.get(MICROSOFT)
    if ms is None:
        microsoft = {"verdict": "no verdict (not in this scan)", "flagged": False}
    elif ms.get("category") in FLAG:
        microsoft = {"verdict": f"{ms.get('category')}: {ms.get('result') or 'no label'}", "flagged": True}
    elif ms.get("category") in CLEAN:
        microsoft = {"verdict": "clean", "flagged": False}
    else:
        microsoft = {"verdict": f"no verdict ({ms.get('category') or 'unknown'})", "flagged": False}
    report = {
        "file": name,
        "sha256": sha256,
        "link": GUI + sha256,
        "stats": stats,
        "engines": sum(stats.get(k, 0) for k in VERDICT),
        "flagged": flagged,
        "microsoft": microsoft,
        "analysis_date": attrs.get("last_analysis_date"),
    }
    report["warnings"] = warnings(report)
    report["notes_item"] = notes_item(report)
    return report


def warnings(report: dict) -> list[str]:
    out = []
    if report["microsoft"]["flagged"]:
        out.append(f"Microsoft flags the file ({report['microsoft']['verdict']}).")
    if len(report["flagged"]) > 3:
        out.append(f"{len(report['flagged'])} engines flag the file (more than 3).")
    named = [f for f in report["flagged"] if f["category"] == "malicious" and not is_guess(f["label"])]
    if named:
        out.append("Named threat: " + "; ".join(f"{f['engine']} ({f['label']})" for f in named) + ".")
    return out


def has_results(answer: dict) -> bool:
    attrs = (answer.get("data") or {}).get("attributes") or {}
    return bool(attrs.get("last_analysis_results"))


# ---------- the release notes ----------

def notes_item(report: dict) -> list[str]:
    """The notes' VirusTotal item: the count with who flagged it, Microsoft, the link."""
    flagged = report["flagged"]
    head = f"{len(flagged)}/{report['engines']}"
    if flagged:
        shown = ", ".join(f"{f['engine']}: {f['label'] or f['category']}" for f in flagged[:5])
        if len(flagged) > 5:
            shown += f", and {len(flagged) - 5} more"
        head += f" ({shown})"
    ms = report["microsoft"]["verdict"]
    lines = [f"- VirusTotal: {head}. Microsoft: {ms}.", f"  {report['link']}"]
    if report["warnings"]:
        lines.append(f"  ⚠ Owner, remove this line before publishing: {MICROSOFT_SUBMIT}")
    return lines


def replace_notes_line(notes: str, item: list[str]) -> str:
    """Put the item in place of the VirusTotal item of the "Check your download" list (the
    "- VirusTotal" line and its indented continuation lines), or add it at the end of that list."""
    nl = "\r\n" if "\r\n" in notes else "\n"
    lines = notes.split(nl)
    try:
        start = next(i for i, line in enumerate(lines) if line.startswith(CHECK_HEADING))
    except StopIteration:
        raise ValueError(f"the notes have no {CHECK_HEADING} section") from None
    end = start + 1
    while end < len(lines) and lines[end].strip():
        end += 1  # the list ends at the first blank line
    for i in range(start + 1, end):
        if VT_LINE.match(lines[i]):
            j = i + 1
            while j < end and lines[j].startswith((" ", "\t")):
                j += 1
            return nl.join(lines[:i] + item + lines[j:])
    return nl.join(lines[:end] + item + lines[end:])


# ---------- talking to VirusTotal ----------

class Client:
    def __init__(self, key: str, opener=urllib.request.urlopen, sleep=time.sleep, clock=time.monotonic, log=print):
        self._key = key
        self._open = opener
        self._sleep = sleep
        self._clock = clock
        self._log = log
        self._last = None

    def _pace(self):
        if self._last is not None:
            wait = MIN_GAP - (self._clock() - self._last)
            if wait > 0:
                self._sleep(wait)
        self._last = self._clock()

    def request(self, method: str, path: str, body: bytes | None = None, ctype: str | None = None,
                deadline: float | None = None) -> tuple[int, dict]:
        """(status, JSON answer). 404 is returned; 429 waits and retries; other failures raise NoResult."""
        tries = 0
        while True:
            self._pace()
            req = urllib.request.Request(API + path, data=body, method=method)
            req.add_header("x-apikey", self._key)
            req.add_header("accept", "application/json")
            if ctype:
                req.add_header("content-type", ctype)
            try:
                with self._open(req, timeout=120) as r:
                    return r.status, json.loads(r.read() or b"{}")
            except urllib.error.HTTPError as e:
                code = e.code
                try:
                    err = (json.loads(e.read() or b"{}").get("error") or {}).get("code", "")
                except ValueError:
                    err = ""
                if code == 404:
                    return 404, {}
                if code == 429:
                    if deadline is not None and self._clock() + RATE_LIMIT_WAIT > deadline:
                        raise NoResult("VirusTotal kept answering 429 (rate limit) until the time ran out") from None
                    self._log(f"VirusTotal: 429 {err} (rate limit), waiting {RATE_LIMIT_WAIT} s")
                    self._sleep(RATE_LIMIT_WAIT)
                    continue
                if code in (401, 403):
                    raise NoResult(f"VirusTotal refused the key ({code} {err}); check the VT_API_KEY secret") from None
                if code >= 500 and tries + 1 < NETWORK_TRIES:
                    tries += 1
                    self._log(f"VirusTotal: {code} {err}, trying again")
                    continue
                raise NoResult(f"VirusTotal answered {code} {err} to {method} {path.split('/')[1]}") from None
            except (urllib.error.URLError, TimeoutError, OSError) as e:
                tries += 1
                if tries >= NETWORK_TRIES:
                    raise NoResult(f"could not reach VirusTotal ({type(e).__name__})") from None
                self._log(f"VirusTotal: network error ({type(e).__name__}), trying again")


def multipart(name: str, content: bytes) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    safe = re.sub(r'[^A-Za-z0-9._-]', "_", name)
    head = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe}\"\r\n"
            "Content-Type: application/octet-stream\r\n\r\n").encode()
    return head + content + f"\r\n--{boundary}--\r\n".encode(), f"multipart/form-data; boundary={boundary}"


def scan(client: Client, path: Path, sha256: str, clock=time.monotonic, log=print) -> dict:
    """The file report: the one VirusTotal has, or after uploading and waiting for the analysis."""
    deadline = clock() + POLL_FOR + 5 * 60
    status, answer = client.request("GET", f"/files/{sha256}", deadline=deadline)
    if status == 200 and has_results(answer):
        log("VirusTotal already knows this file: no upload.")
        return answer
    if status == 404:
        content = path.read_bytes()
        if len(content) > MAX_UPLOAD:
            raise NoResult(f"{path.name} is over 32 MB, too big for a simple upload")
        body, ctype = multipart(path.name, content)
        log(f"Uploading {path.name} ({len(content)} bytes).")
        _, up = client.request("POST", "/files", body, ctype, deadline=deadline)
        analysis = (up.get("data") or {}).get("id")
        if not analysis:
            raise NoResult("VirusTotal's upload answer has no analysis ID")
        poll = f"/analyses/{analysis}"
    else:
        log("VirusTotal knows this file but has no finished analysis yet: waiting.")
        poll = f"/files/{sha256}"
    stop = clock() + POLL_FOR
    while True:
        client._sleep(POLL_EVERY)
        if clock() > stop:
            raise NoResult("VirusTotal's analysis did not finish within 15 minutes")
        status, answer = client.request("GET", poll, deadline=deadline)
        if poll.startswith("/analyses/"):
            state = ((answer.get("data") or {}).get("attributes") or {}).get("status")
            log(f"Analysis: {state}")
            if state == "completed":
                break
        elif has_results(answer):
            return answer
    status, answer = client.request("GET", f"/files/{sha256}", deadline=deadline)
    if status != 200 or not has_results(answer):
        raise NoResult("the analysis finished but VirusTotal has no file report")
    return answer


# ---------- output ----------

def summary_markdown(report: dict, dry_run: bool) -> str:
    s = report["stats"]
    out = ["## VirusTotal" + (" (dry run)" if dry_run else ""), ""]
    if report["warnings"]:
        out += ["> [!WARNING]", "> ⚠ " + " ".join(report["warnings"]), f"> {MICROSOFT_SUBMIT}", ""]
    out += [
        f"**{len(report['flagged'])}/{report['engines']}** engines flag `{report['file']}` · "
        f"[report]({report['link']})", "",
        f"**Microsoft:** {report['microsoft']['verdict']}", "",
        "| malicious | suspicious | undetected | harmless | no verdict |",
        "|---:|---:|---:|---:|---:|",
        f"| {s.get('malicious', 0)} | {s.get('suspicious', 0)} | {s.get('undetected', 0)} | {s.get('harmless', 0)} | "
        f"{sum(v for k, v in s.items() if k not in VERDICT)} |", "",
    ]
    if report["flagged"]:
        out += ["| Engine | Says | Label |", "|---|---|---|"]
        out += [f"| {f['engine']} | {f['category']} | `{f['label'] or '-'}` |" for f in report["flagged"]]
        out.append("")
    out += ["SHA-256: `" + report["sha256"] + "`", ""]
    if dry_run:
        out += ["Dry run: no release notes changed. Their VirusTotal line would be:", ""]
    else:
        out += ["The draft's notes now say:", ""]
    out += ["```", *report["notes_item"], "```", ""]
    return "\n".join(out)


def check_sums(path: Path, sha256: str, sums: Path) -> None:
    for line in sums.read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[1].lstrip("*") == path.name:
            if parts[0].lower() != sha256:
                raise NoResult(f"{path.name} does not match its line in {sums.name}")
            return
    raise NoResult(f"{path.name} has no line in {sums.name}")


def check(args) -> int:
    path = Path(args.file)
    try:
        if not path.is_file():
            raise NoResult(f"{path} is not a file")
        sha256 = hashlib.sha256(path.read_bytes()).hexdigest()
        print(f"{path.name}: SHA-256 {sha256}")
        if args.sums:
            check_sums(path, sha256, Path(args.sums))
            print(f"Matches {Path(args.sums).name}.")
        key = os.environ.get("VT_API_KEY", "").strip()
        if not key:
            raise NoResult("VT_API_KEY is not set")
        answer = scan(Client(key), path, sha256)
        report = parse_report(answer, path.name)
        if report["sha256"] and report["sha256"] != sha256:
            raise NoResult("VirusTotal's report is for another file")
        report["sha256"], report["link"] = sha256, GUI + sha256
        report["notes_item"] = notes_item(report)
    except NoResult as e:
        msg = f"No VirusTotal result: {e}. The draft stays as it is; check the installer by hand."
        print(f"::error::{msg}")
        if args.summary:
            with open(args.summary, "a", encoding="utf-8") as f:
                f.write(f"## VirusTotal\n\n> [!CAUTION]\n> {msg}\n\n")
        return 1
    Path(args.report).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    md = summary_markdown(report, args.dry_run)
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as f:
            f.write(md + "\n")
    print(md)
    for w in report["warnings"]:
        print(f"::warning::VirusTotal: {w} {MICROSOFT_SUBMIT}")
    return 0


def notes(args) -> int:
    report = json.loads(Path(args.report).read_text(encoding="utf-8"))
    with open(args.notes_in, encoding="utf-8", newline="") as f:
        old = f.read()  # line endings kept as GitHub gave them
    new = replace_notes_line(old, report["notes_item"])
    Path(args.notes_out).write_text(new, encoding="utf-8", newline="")
    return 0


def main(argv=None) -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check")
    c.add_argument("file")
    c.add_argument("--report", required=True)
    c.add_argument("--sums")
    c.add_argument("--summary")
    c.add_argument("--dry-run", action="store_true")
    n = sub.add_parser("notes")
    n.add_argument("report")
    n.add_argument("notes_in")
    n.add_argument("notes_out")
    args = p.parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    return check(args) if args.cmd == "check" else notes(args)


if __name__ == "__main__":
    sys.exit(main())
