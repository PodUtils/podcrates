#!/usr/bin/env python3
"""Check the record of the measured results of each crate.

  python3 -I scripts/check-results.py [--self-test]

A crate that has measured results keeps them in `crates/NAME/RESULTS.md`
(T-824, VF-5 of the ingest study), one table, one row for each result,
with the columns of COLUMNS. A result that is worse than the one before
stays. The check: the file has the table, each row has each column filled,
the date is YYYY-MM-DD, and the commit is a short or full hash. A file
with no row is a fault. A crate in MEASURED with no file is a fault: its
README names results.

A row that names a trial in its Note (`trial: MANIFEST DIR`, two paths
relative to the crate) is bound to the evidence of `pod-trial` (T-2064):
DIR/summary.json is of the schema SUMMARY_SCHEMA, it names the SHA-256 of
MANIFEST, each file of DIR has the SHA-256 that the summary names and DIR
holds no other file, the column Runs is the runs of the manifest, and no
cell is `failed`. `pod-trial check MANIFEST DIR` checks the rest: the
records, each argv, the metrics of the stored output and each statistic.

--self-test runs the check on temporary trees with planted faults.

Exit 0: no fault. Exit 1: a fault, one line for each.
"""

import hashlib
import json
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COLUMNS = ["Date", "Commit", "Host", "Kernel", "Rustc", "Input", "Runs", "Result", "Note"]
# The crates whose results are measured; each keeps a RESULTS.md.
MEASURED = ["pod-link", "pod-ws"]
# The columns that may be empty.
OPTIONAL = {"Note"}

SUMMARY_SCHEMA = "pod-trial.summary.v1"
TRIAL = re.compile(r"trial: (\S+) (\S+)")

DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
COMMIT = re.compile(r"^[0-9a-f]{7,40}$")


def cells(line: str) -> list[str]:
    return [c.strip() for c in line.strip().strip("|").split("|")]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def trial_faults(at: str, crate: Path, manifest: str, evidence: str, runs: str) -> list[str]:
    """The faults of the trial that a row names."""
    m, d = crate / manifest, crate / evidence
    if not m.is_file() or not (d / "summary.json").is_file():
        return [f"{at}: the trial {manifest} {evidence}: the manifest or {evidence}/summary.json is not there"]
    try:
        summary = json.loads((d / "summary.json").read_text(encoding="utf-8"))
        want_runs = json.loads(m.read_text(encoding="utf-8"))["runs"]
    except (ValueError, KeyError, TypeError) as e:
        return [f"{at}: the trial {evidence}: {e}"]
    if not isinstance(summary, dict) or summary.get("schema") != SUMMARY_SCHEMA:
        return [f"{at}: {evidence}/summary.json is not of the schema {SUMMARY_SCHEMA}"]
    out = []
    if summary.get("manifest_sha256") != sha256(m):
        out.append(f"{at}: {evidence}/summary.json is not of the manifest {manifest}")
    named = summary.get("files") or {}
    there = {p.relative_to(d).as_posix() for p in d.rglob("*") if p.is_file()} - {"summary.json"}
    for name in sorted(set(named) | there):
        if name not in there:
            out.append(f"{at}: {evidence}/{name}: the summary names it, and it is not there")
        elif name not in named:
            out.append(f"{at}: {evidence}/{name}: the summary does not name it")
        elif sha256(d / name) != named[name]:
            out.append(f"{at}: {evidence}/{name}: the SHA-256 is not the one of the summary")
    if runs != str(want_runs):
        out.append(f"{at}: the column Runs is {runs!r}, the manifest has {want_runs} runs")
    for cell in summary.get("cells") or []:
        if cell.get("status") == "failed":
            out.append(f"{at}: the cell {cell.get('case')} of the trial failed: {cell.get('reason')}")
    return out


def faults_in(rel: str, text: str, crate: Path | None = None) -> list[str]:
    lines = text.splitlines()
    head = [i for i, line in enumerate(lines) if line.startswith("|") and cells(line) == COLUMNS]
    if len(head) != 1:
        return [f"{rel}: no table with the columns {' | '.join(COLUMNS)}, or more than one"]
    out = []
    rows = 0
    for n, line in enumerate(lines[head[0] + 2 :], start=head[0] + 3):
        if not line.startswith("|"):
            break
        row = cells(line)
        rows += 1
        if len(row) != len(COLUMNS):
            out.append(f"{rel}:{n}: {len(row)} cells, not {len(COLUMNS)}")
            continue
        for name, value in zip(COLUMNS, row):
            if not value and name not in OPTIONAL:
                out.append(f"{rel}:{n}: the column {name} is empty")
        if row[0] and not DATE.match(row[0]):
            out.append(f"{rel}:{n}: the date {row[0]!r} is not YYYY-MM-DD")
        if row[1] and not COMMIT.match(row[1]):
            out.append(f"{rel}:{n}: the commit {row[1]!r} is not a hash")
        named = TRIAL.search(row[-1])
        if named and crate is not None:
            out.extend(trial_faults(f"{rel}:{n}", crate, named.group(1), named.group(2), row[6]))
    if rows == 0:
        out.append(f"{rel}: the table has no row")
    return out


def check(root: Path, measured: list[str]) -> list[str]:
    faults = []
    for name in measured:
        if not (root / "crates" / name / "RESULTS.md").is_file():
            faults.append(f"crates/{name}/RESULTS.md: missing; the crate has measured results")
    for path in sorted(root.glob("crates/*/RESULTS.md")):
        rel = path.relative_to(root).as_posix()
        faults.extend(faults_in(rel, path.read_text(encoding="utf-8"), path.parent))
    return faults


GOOD = """# Results

| Date | Commit | Host | Kernel | Rustc | Input | Runs | Result | Note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-11-17 | 957876d | a host | Linux 6.18 | 1.99.1 | 16 MiB | 20 | 521 to 1165 MiB/s | |
"""


def trial_tree(crate: Path, plant: str) -> None:
    """A trial of `pod-trial` in `crate`, with the fault `plant`."""
    manifest = json.dumps({"schema": "pod-trial.manifest.v1", "name": "t", "runs": 20}).encode()
    files = {"commands.jsonl": b"{}\n", "trials.jsonl": b"{}\n", "out/a.1.stdout": b"metric ops 1\n"}
    (crate / "trial" / "ev" / "out").mkdir(parents=True)
    (crate / "trial" / "manifest.json").write_bytes(manifest)
    for name, body in files.items():
        (crate / "trial" / "ev" / name).write_bytes(body)
    status = "failed" if plant == "a failed cell" else "measured"
    summary = {
        "schema": SUMMARY_SCHEMA,
        "name": "t",
        "manifest_sha256": hashlib.sha256(manifest).hexdigest(),
        "files": {name: hashlib.sha256(body).hexdigest() for name, body in files.items()},
        "cells": [{"case": "a", "status": status, "reason": None}],
    }
    if plant == "another manifest":
        (crate / "trial" / "manifest.json").write_bytes(manifest + b" ")
    if plant == "a changed raw file":
        (crate / "trial" / "ev" / "trials.jsonl").write_bytes(b"{} \n")
    if plant == "a file that the summary does not name":
        (crate / "trial" / "ev" / "out" / "extra").write_bytes(b"x")
    if plant == "another schema":
        summary["schema"] = "pod-trial.summary.v2"
    if plant != "no summary":
        (crate / "trial" / "ev" / "summary.json").write_text(json.dumps(summary), encoding="utf-8")


def self_test() -> int:
    def tree(root: Path, text: str | None, plant: str | None = None):
        if text is not None:
            (root / "crates" / "a").mkdir(parents=True)
            (root / "crates" / "a" / "RESULTS.md").write_text(text, encoding="utf-8")
        if plant is not None:
            trial_tree(root / "crates" / "a", plant)

    row = "| 2026-11-17 | 957876d | a host | Linux 6.18 | 1.99.1 | 16 MiB | 20 | 521 MiB/s | |"
    traced = GOOD.replace("| 20 | 521 to 1165 MiB/s | |", "| 20 | 521 to 1165 MiB/s | trial: trial/manifest.json trial/ev |")
    cases = {
        "control": (GOOD, None, 0),
        "no file of a measured crate": (None, None, 1),
        "no table": ("# Results\n\nNone.\n", None, 1),
        "no row": (GOOD.replace(row + "\n", "").replace(GOOD.splitlines()[-1] + "\n", ""), None, 1),
        "an empty column": (GOOD.replace("| 20 |", "|  |"), None, 1),
        "a bad date": (GOOD.replace("2026-11-17", "17.11.2026"), None, 1),
        "a bad commit": (GOOD.replace("957876d", "HEAD"), None, 1),
        "a short row": (GOOD.replace("| 20 |", "|"), None, 1),
        "a trial: control": (traced, "none", 0),
        "a trial: no summary": (traced, "no summary", 1),
        "a trial: another manifest": (traced, "another manifest", 1),
        "a trial: a changed raw file": (traced, "a changed raw file", 1),
        "a trial: a file that the summary does not name": (traced, "a file that the summary does not name", 1),
        "a trial: another schema": (traced, "another schema", 1),
        "a trial: a failed cell": (traced, "a failed cell", 1),
        "a trial: other runs": (traced.replace("| 20 |", "| 19 |"), "none", 1),
    }
    failed = 0
    for name, (text, plant, want) in cases.items():
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tree(root, text, plant)
            got = check(root, ["a"])
            if len(got) != want:
                print(f"self-test {name}: want {want} faults, got {len(got)}: {got}")
                failed += 1
    if failed:
        return 1
    print(f"self-test: {len(cases)} cases agree")
    return 0


def main() -> int:
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    faults = check(ROOT, MEASURED)
    for fault in faults:
        print(fault)
    if faults:
        return 1
    print(f"check-results: {len(list(ROOT.glob('crates/*/RESULTS.md')))} files, no fault")
    return 0


if __name__ == "__main__":
    sys.exit(main())
