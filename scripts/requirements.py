#!/usr/bin/env python3
"""requirements.py: which built requirement items no test names (docs/process/testing.md,
"Requirements"). A report: it never fails.

A test names the items it shows in its doc comment's first line, before a colon:
`/// R4.6: reversing goes back from where it is.` or `/// R4.2, R4.4: ...`. The line may also name
the architecture the test relies on, its A ids in any order among the R ids
(`/// R5.2, A4.1: ...`); only the R ids count, and a line of A ids alone names no item. The built
items are tests/requirements-built.txt's. It also lists R ids a test names that no requirement
has. On GitHub Actions (GITHUB_ACTIONS set) each finding is also a warning annotation.
"""

import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ID = r"R\d+(?:\.\d+)+"
# An R id or an architecture id (docs/architecture/: A4.1)
ANY_ID = r"[RA]\d+(?:\.\d+)+"
NAMED = re.compile(rf"^\s*///\s*({ANY_ID}(?:\s*,\s*{ANY_ID})*)\s*:")
ITEM = re.compile(rf"^({ID})\.\s")
ACTIONS = bool(os.environ.get("GITHUB_ACTIONS"))


def requirement_ids():
    """Every item id the requirements define."""
    ids = set()
    for path in (ROOT / "docs" / "requirements").rglob("R*.md"):
        for row in path.read_text().splitlines():
            m = ITEM.match(row)
            if m:
                ids.add(m.group(1))
    return ids


def built():
    rows = (ROOT / "tests" / "requirements-built.txt").read_text().splitlines()
    return [r.split()[0] for r in rows if r.strip() and not r.startswith("#")]


def line_ids(row):
    """The R ids a doc comment line names before its colon: [] when it names none, A ids alone
    included."""
    m = NAMED.match(row)
    return re.findall(ID, m.group(1)) if m else []


def named_in(rows):
    """The R ids a file's lines name, each with its line number: [(id, line), ...]. A doc
    comment's first line counts when the next line that isn't one is a test's attribute."""
    out = []
    for i, row in enumerate(rows):
        ids = line_ids(row)
        if not ids or (i and rows[i - 1].strip().startswith("///")):
            continue
        j = i + 1
        while j < len(rows) and rows[j].strip().startswith("///"):
            j += 1
        if j < len(rows) and rows[j].strip().startswith("#[test]"):
            out.extend((found, i + 1) for found in ids)
    return out


def named():
    """Each R id tests name: {id: [(file, line), ...]}."""
    out = {}
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        for found, line in named_in(path.read_text().splitlines()):
            out.setdefault(found, []).append((str(path.relative_to(ROOT)), line))
    return out


def warn(text, file=None, line=None):
    print(f"  {text}")
    if ACTIONS:
        where = f" file={file},line={line}" if file else ""
        print(f"::warning{where}::{text}")


def main():
    defined, tests = requirement_ids(), named()
    print("Built requirement items, and the tests that name them:")
    for item in built():
        count = len(tests.get(item, []))
        if item not in defined:
            warn(f"{item} is listed as built but no requirement has it", "tests/requirements-built.txt")
        elif count:
            print(f"  {item}: {count} test{'s' if count > 1 else ''}")
        else:
            warn(f"{item} is built but no test names it")
    for item, places in sorted(tests.items()):
        if item not in defined:
            for file, line in places:
                warn(f"{item} is named by a test but no requirement has it", file, line)
    return 0


if __name__ == "__main__":
    sys.exit(main())
