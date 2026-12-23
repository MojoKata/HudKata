#!/usr/bin/env python3
"""HudKata's areas: the subjects its code is split into, which code each holds, and whether the
unit tests' coverage measures it (docs/process/testing.md, "Areas"). Coverage is reported by area
(scripts/coverage.py), and a pull request's coverage impact lists the areas it touches
(scripts/coverage_impact.py). Every module of a measured crate is in exactly one area:
coverage.py fails on one that isn't. A pull request that adds a module puts it in an area here, or
starts one.

    area_of("crates/core/src/slide.rs") == "slide"

Run as a script, it prints the areas one per line, in AREAS' order.

Paths are from the repository's root, with "/". A pattern is an fnmatch one, so `*` crosses
folders."""

import fnmatch
import sys

# each area: its patterns, and whether coverage measures it (the drivers are system calls, which the
# end-to-end tests exercise: docs/process/testing.md, "Coverage")
AREAS = {
    "geometry": (["crates/core/src/geometry.rs", "crates/core/src/frame.rs", "crates/core/src/places.rs"], True),
    "ids": (["crates/core/src/id.rs", "crates/core/src/picker.rs"], True),
    "slide": (["crates/core/src/slide.rs", "crates/core/src/slide/*"], True),
    "huds": (["crates/core/src/manager.rs", "crates/core/src/toggle.rs", "crates/core/src/fingerprint.rs", "crates/core/src/pattern.rs",
              "crates/core/src/store.rs", "crates/core/src/driver.rs"], True),
    "hud mode": (["crates/core/src/prefix.rs", "crates/core/src/rings.rs", "crates/core/src/rolodex.rs"], True),
    "settings": (["crates/core/src/settings.rs"], True),
    "test support": (["crates/core/src/props.rs", "crates/core/src/fake.rs", "crates/core/src/manager_tests.rs"], True),
    "macos": (["crates/macos/*"], False),
    "linux": (["crates/linux/*"], False),
    "app": (["crates/app/*"], False),
}


def area_of(path):
    """The area a file of code is in, or None."""
    found = [name for name, (patterns, _) in AREAS.items()
             if any(fnmatch.fnmatch(path, p) for p in patterns)]
    return found[0] if found else None


def measured(area):
    """Whether coverage measures the area."""
    return AREAS[area][1]


if __name__ == "__main__":
    print("\n".join(AREAS))
    sys.exit(0)
