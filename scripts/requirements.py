#!/usr/bin/env python3
"""requirements.py: which built requirement items no test names (docs/process/testing.md,
"Requirements"). A report: it never fails.

A test names the items it shows in its doc comment's first line, before a colon:
`/// R4.6: reversing goes back from where it is.` or `/// R4.2, R4.4: ...`. The built items are
tests/requirements-built.txt's. It also lists ids a test names that no requirement has. On GitHub
Actions (GITHUB_ACTIONS set) each finding is also a warning annotation.
"""

import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ID = r"R\d+(?:\.\d+)+"
NAMED = re.compile(rf"^\s*///\s*({ID}(?:\s*,\s*{ID})*)\s*:")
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


def named():
    """Each id tests name: {id: [(file, line), ...]}. A doc comment counts when the next line
    that isn't one is a test's attribute."""
    out = {}
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        rows = path.read_text().splitlines()
        for i, row in enumerate(rows):
            m = NAMED.match(row)
            if not m or (i and rows[i - 1].strip().startswith("///")):
                continue
            j = i + 1
            while j < len(rows) and rows[j].strip().startswith("///"):
                j += 1
            if j < len(rows) and rows[j].strip().startswith("#[test]"):
                for found in re.findall(ID, m.group(1)):
                    out.setdefault(found, []).append((str(path.relative_to(ROOT)), i + 1))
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
