#!/usr/bin/env python3
"""coverage.py: the unit tests' coverage of the measured crates (docs/process/testing.md, "Coverage").

    coverage.py check [--base REF]   measure, then fail unless each module reaches 80% of its lines
                                     and of its regions, and each crate its floor; print the table of
                                     the areas (scripts/areas.py), which coverage_impact.py reads; with
                                     --base, a note on each stretch of lines changed since REF that no
                                     test reaches
    coverage.py floor                measure, then raise each crate's floor to it (never lowering one)

Needs cargo-llvm-cov. Writes target/coverage.json, target/lcov.info and the HTML report in
target/llvm-cov/html. On GitHub Actions (GITHUB_ACTIONS set) its findings are also annotations.
"""

import argparse
import json
import math
import os
import re
import subprocess
import sys
from pathlib import Path

import areas

ROOT = Path(__file__).resolve().parent.parent
CRATES = {"hudkata-core": "crates/core"}  # the drivers are left out: their code is system calls
FLOORS = ROOT / "tests" / "coverage-floor.json"
MODULE_MIN = 80.0
SLACK = 3  # a floor sits this many lines (and regions) under the measure, for run-to-run jitter
KINDS = ("lines", "regions")
ACTIONS = bool(os.environ.get("GITHUB_ACTIONS"))


def say(level, text, file=None, line=None, end=None):
    """Print a finding; on GitHub Actions, as an annotation on the file and lines given."""
    print(f"{level}: {text}" if level != "info" else text)
    if ACTIONS and level != "info":
        where = ",".join(
            f"{k}={v}" for k, v in (("file", file), ("line", line), ("endLine", end)) if v
        )
        print(f"::{level} {where}::{text}")


def run(*cmd):
    subprocess.run(cmd, cwd=ROOT, check=True)


def measure():
    """Run the measured crates' tests under coverage; the summary, and the lines each test reached."""
    packages = [a for c in CRATES for a in ("--package", c)]
    run("cargo", "llvm-cov", "clean", "--workspace")
    run("cargo", "llvm-cov", "--no-report", *packages)
    out = ROOT / "target"
    run("cargo", "llvm-cov", "report", "--json", "--summary-only", "--output-path", str(out / "coverage.json"))
    run("cargo", "llvm-cov", "report", "--lcov", "--output-path", str(out / "lcov.info"))
    run("cargo", "llvm-cov", "report", "--html")
    summary = json.loads((out / "coverage.json").read_text())["data"][0]
    return summary, (out / "lcov.info").read_text()


def relative(path):
    return str(Path(path).resolve().relative_to(ROOT))


def crate_of(path):
    return next((c for c, d in CRATES.items() if path.startswith(d + "/")), None)


def percent(covered, count):
    return 100.0 if count == 0 else 100.0 * covered / count


def totals(summary):
    """Each crate's lines and regions: {crate: {kind: (covered, count)}}."""
    out = {c: {k: [0, 0] for k in KINDS} for c in CRATES}
    for f in summary["files"]:
        crate = crate_of(relative(f["filename"]))
        if crate:
            for k in KINDS:
                out[crate][k][0] += f["summary"][k]["covered"]
                out[crate][k][1] += f["summary"][k]["count"]
    return out


def area_table(summary):
    """The table of the areas: each one's files, lines and regions, then the total. An area coverage
    doesn't measure has dashes. Fails when a measured module is in no area, or in one that isn't
    measured."""
    ok, rows = True, {a: [0, 0, 0, 0, 0] for a in areas.AREAS}
    for f in summary["files"]:
        path = relative(f["filename"])
        if not crate_of(path):
            continue
        area = areas.area_of(path)
        if area is None or not areas.measured(area):
            ok = False
            say("error", f"{path} is in no measured area: add it to one in scripts/areas.py", file=path)
            continue
        row = rows[area]
        row[0] += 1
        for i, k in enumerate(KINDS):
            row[1 + 2 * i] += f["summary"][k]["covered"]
            row[2 + 2 * i] += f["summary"][k]["count"]
    total = [sum(r[i] for r in rows.values()) for i in range(5)]
    lines = ["| Area | Files | Lines | Lines reached | Regions | Regions reached |",
             "|---|---|---|---|---|---|"]
    for name, row in list(rows.items()) + [("**all**", total)]:
        if name != "**all**" and not areas.measured(name):
            lines.append(f"| {name} | — | — | — | — | — |")
            continue
        cells = [f"{percent(row[1 + 2 * i], row[2 + 2 * i]):.1f}% | {row[1 + 2 * i]:,} of {row[2 + 2 * i]:,}"
                 for i in range(2)]
        lines.append(f"| {name} | {row[0]} | {cells[0]} | {cells[1]} |")
    table = "\n".join(lines)
    print(table)
    summary_file = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_file:
        with open(summary_file, "a") as out:
            out.write("## Coverage by area\n\n" + table + "\n")
    return ok


def floor_for(covered, count):
    """The floor a measure sets: SLACK fewer covered, rounded down to a tenth of a point."""
    return max(0.0, math.floor(percent(max(covered - SLACK, 0), count) * 10) / 10)


def modules(summary):
    """Every module under 80% of its lines or regions fails."""
    ok = True
    for f in sorted(summary["files"], key=lambda f: f["filename"]):
        path = relative(f["filename"])
        if not crate_of(path):
            continue
        parts = []
        for k in KINDS:
            p = f["summary"][k]["percent"]
            parts.append(f"{k} {p:6.2f}%")
            if p < MODULE_MIN:
                ok = False
                say("error", f"{path}: {k} {p:.2f}%, under {MODULE_MIN:.0f}%", file=path)
        say("info", f"  {'  '.join(parts)}  {path}")
    return ok


def floors(measured):
    """Every crate under its floor fails; one well over it is told to raise it."""
    ok = True
    kept = json.loads(FLOORS.read_text()) if FLOORS.exists() else {}
    for crate, kinds in measured.items():
        for k, (covered, count) in kinds.items():
            have, floor = percent(covered, count), kept.get(crate, {}).get(k, 0.0)
            say("info", f"  {crate} {k}: {have:.2f}% (floor {floor:.1f}%)")
            if have < floor:
                ok = False
                say("error", f"{crate}: {k} {have:.2f}%, under its floor of {floor:.1f}%")
            elif floor_for(covered, count) > floor:
                say("warning", f"{crate}: {k} {have:.2f}% is over its floor of {floor:.1f}%: "
                    "raise it in this change (scripts/coverage.py floor)")
    return ok


def line_hits(lcov):
    """How often the tests ran each line: {file: {line: hits}}."""
    out, current = {}, None
    for row in lcov.splitlines():
        if row.startswith("SF:"):
            current = out.setdefault(relative(row[3:]), {})
        elif row.startswith("DA:") and current is not None:
            line, hits = row[3:].split(",")[:2]
            current[int(line)] = int(hits)
    return out


def changed(base):
    """The lines added or changed since `base` in the measured crates: {file: set of lines}."""
    dirs = list(CRATES.values())
    diff = subprocess.run(["git", "diff", "-U0", f"{base}...HEAD", "--", *dirs],
                          cwd=ROOT, check=True, capture_output=True, text=True).stdout
    out, current = {}, None
    for row in diff.splitlines():
        if row.startswith("+++ "):
            current = row[6:] if row.startswith("+++ b/") else None
        elif row.startswith("@@") and current:
            m = re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", row)
            start, count = int(m.group(1)), int(m.group(2) or 1)
            out.setdefault(current, set()).update(range(start, start + count))
    return out


def stretches(lines):
    """Sorted line numbers as runs: [(first, last), ...]."""
    out = []
    for n in sorted(lines):
        if out and n == out[-1][1] + 1:
            out[-1] = (out[-1][0], n)
        else:
            out.append((n, n))
    return out


def notes(base, lcov):
    """A note on each stretch of changed lines no test reaches."""
    hits, total, reached = line_hits(lcov), 0, 0
    for path, lines in sorted(changed(base).items()):
        measured = {n: h for n, h in hits.get(path, {}).items() if n in lines}
        gaps = {n for n, h in measured.items() if h == 0}
        total, reached = total + len(measured), reached + len(measured) - len(gaps)
        for first, last in stretches(gaps):
            what = f"line {first}" if first == last else f"lines {first}-{last}"
            say("notice", f"{path}: {what} changed, and no test reaches it",
                file=path, line=first, end=last)
    if total:
        say("info", f"  changed lines the tests reach: {reached} of {total}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["check", "floor"])
    parser.add_argument("--base", help="the commit the change is measured from, for its notes")
    args = parser.parse_args()
    summary, lcov = measure()
    measured = totals(summary)
    if args.command == "floor":
        kept = json.loads(FLOORS.read_text()) if FLOORS.exists() else {}
        for crate, kinds in measured.items():
            for k, (covered, count) in kinds.items():
                was = kept.setdefault(crate, {}).get(k, 0.0)
                kept[crate][k] = max(was, floor_for(covered, count))
                say("info", f"  {crate} {k}: floor {was:.1f}% -> {kept[crate][k]:.1f}%")
        FLOORS.parent.mkdir(exist_ok=True)
        FLOORS.write_text(json.dumps(kept, indent=2, sort_keys=True) + "\n")
        return 0
    say("info", "Modules (each needs 80% of its lines and of its regions):")
    ok = modules(summary)
    say("info", "Areas (scripts/areas.py):")
    ok = area_table(summary) and ok
    say("info", "Crates (each needs its floor, tests/coverage-floor.json):")
    ok = floors(measured) and ok
    if args.base:
        say("info", f"Changed since {args.base}:")
        notes(args.base, lcov)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
