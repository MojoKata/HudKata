# Developing HudKata

Where the build stands, and the plan of attack. What HudKata does is in the
[requirements](docs/requirements/README.md), and why it is built so in the
[architecture](docs/architecture/README.md). HudKata is free software under the GPL, version 3 or
later ([`LICENSE`](LICENSE)).

## Status

| Area | State |
|---|---|
| Requirements R1 to R10, architecture A1 to A4, mockups | Written; A2 holds what the macOS proof of concept measured; `docs/mockups/hud-mode` draws HUD mode |
| The macOS proof of concept | Run in CI (below), and frozen; the final look on the owner's Mac under way ([#39](https://github.com/MojoKata/HudKata/issues/39)) |
| The stack (A1.1) | Rust, for the core and every driver; the three macOS calls work in Rust |
| Code | The macOS proof of concept, in `poc/`; the Rust workspace, in `crates/`: the core (the HUDs and HUD mode, through one driver trait, A1.2), the macOS driver, and HudKata Next (below), the app, which does all the proof of concept does, in the `next` draft |

## The plan of attack

The hard part of HudKata is what each platform lets one app do to another's window, and that is
found by trying it, not by reading. So the order is:

1. **A macOS proof of concept** (below): an app in Swift, on Apple silicon, that answers the questions
   the architecture leaves open for macOS, and shows that a slide can look like the window moving.
2. **The Rust project:** the workspace (a `core` crate and a `macos` driver crate), its `ci` check,
   the three macOS calls that show whether the macOS driver can be in Rust (A1.1), and the first of
   the core with its tests. If the three calls go badly, only the driver crate becomes Swift. From
   its first build the app is **HudKata Next** (below), installed beside the proof of concept.
3. **The Mac app:** the core and its fake driver (A1.2), and the macOS driver, moved over from the
   proof of concept piece by piece, each with its tests, following the requirements where the two
   differed as the owner settled them (Dec 20): all the proof of concept does, the HUDs kept across a
   restart (R1.4, R2.3) among it, and each HUD on its own display (R4.1, R6.1, R6.5); and beside
   them quitting at logout and shutdown (R7.3), the pictures dropped as a HUD is given back (R8.4),
   names for screen readers (R9.2), and one HudKata at a time (R1.3, but its Settings). Once it does
   all that, and the final look is done again with it, one pull request makes it HudKata,
   `com.mojokata.hudkata`, in the `dev` build, and removes `poc/`.
4. **The rest of the requirements on macOS:** Settings (R7.2) and all that hangs on it (R1.3's,
   R2.4's starting the app, R3.6's choices, R4.3's durations, R4.7's switch, R5.5), reversing a slide
   (R4.6), windows brought back after a crash (R2.7), reduced motion (R9.1), and full-screen apps
   (R6.4, once the final look answers A2.6).
5. **Linux,** in this order, each with a small proof of concept first for what A4 leaves open:
   X11, built for and tested on Linux Mint; KDE Plasma on Wayland, through the KWin script; GNOME on
   Wayland, through the GNOME Shell extension.
6. **Windows,** with a small proof of concept first for A3's open questions (moving once a refresh, a
   DWM thumbnail beyond the display).
7. **The first release:** packaging and signing, with the Intel Mac app beside the Apple silicon one.

**The proof of concept is frozen.** It is the reference the Mac app is held to, so `poc/` gets only
fixes for what gets in the way of using it. Anything new goes into the requirements and is built
once, in Rust. Its `dev` build stays the one to use until step 3 ends, with HudKata Next beside it.
One exception: the HUDs kept across a restart, with their ids and the id picker, and Esc on a shown
HUD (R2.2, R2.3, R2.8, R10.4, R10.6) went into it as well, as rebuilding every HUD by hand after each
update got in the way of using it.

Later: a setting for a HUD's size against its edge (R4.4), once docking at the window's own size
works on every platform.

## HudKata Next

The Rust app, while the proof of concept is still the one to use, is installed beside it on the same
Mac as an app of its own. They run one at a time, as both take the same prefix.

- **Its own app:** `HudKata Next.app`, bundle id `com.mojokata.hudkata.next`, with its own grants of
  Accessibility and Screen Recording and its own menu bar item.
- **Its own HUDs,** and its own list of windows out of sight, in
  `~/Library/Application Support/HudKata Next/`. It never reads or writes the proof of concept's.
- **One at a time.** Started while the proof of concept (`com.mojokata.hudkata`) runs, it says to
  quit HudKata from its menu bar item first, and exits, doing nothing to it. When the proof of
  concept starts while it runs, it steps aside: it brings its windows back, keeps its HUDs, says why,
  and quits.
- **The prefix is Cmd, Cmd** (either side) and nothing else (R3.6's default), until Settings (R7.2)
  lets it be changed in step 4. The proof of concept takes Ctrl, Ctrl and Option, Option as well, and
  keeps doing so until it is removed.
- **The `next` draft pre-release:** each push to master that changes the Rust app replaces it with a
  `.dmg` of `HudKata Next.app`, signed with the development certificate "HudKata Dev (CI)" (A2.7), so
  its grants last from build to build. Its packaging is the top-level `packaging/`, begun from a copy
  of the proof of concept's. The `dev` draft stays the proof of concept's.
- **At the end of step 3,** the pull request that removes `poc/` makes it HudKata: `HudKata.app`,
  `com.mojokata.hudkata`, its HUDs in `HudKata/`, in the `dev` draft, and `next` goes.
  `packaging/dmg_art.py` began as a copy of `poc/packaging/dmg_art.py`; the mockup draws through the
  top-level one, whose window has room for Finder's bars (#48, 3.6), and the frozen copy keeps the
  proof of concept's.

**Built** (step 3): all the proof of concept does, as the requirements have it since the owner
settled where the two differed (Dec 20): the prefix and HUD mode, binding, sliding out and in,
parking and hiding, staying docked, the frame and its tab, the id picker, the focus, each HUD on its
own display, the HUDs kept across a restart, the menus, quitting at logout and shutdown, and one at a
time beside the proof of concept. The core's manager does it through the macOS driver
(`crates/core`, `crates/macos`); `crates/app/tests/huds.rs` drives it on CI's Mac as a person would,
and `crates/app/tests/one_at_a_time.rs` keeps it out of the proof of concept's way. What only a real
Mac shows (the slide at 120 Hz, real keyboards and displays of other scales, Spaces) is the final
look, done again with it before it replaces the proof of concept.

## Tests

How the code is tested, and what `ci` runs on every pull request, is
[`docs/process/testing.md`](docs/process/testing.md): the core shaped to be tested without a Mac,
the rules every test follows, coverage (80% of each module's lines and regions, and a floor per crate
that only rises), property tests, and which requirements the tests name.

**Running them.** Rust comes from [rustup](https://rustup.rs), which installs the version
`rust-toolchain.toml` names. From the repository's top folder:

```sh
cargo test --workspace                 # the unit tests, the properties 64 cases each
HUDKATA_DEEP=1 cargo test --workspace  # the properties 10,000 cases each, from a random seed
python3 scripts/coverage.py check      # the coverage, against 80% and the floors (cargo-llvm-cov)
python3 scripts/coverage.py floor      # raise the floors to what it measures
python3 scripts/requirements.py        # the built requirement items no test names
python3 scripts/areas.py               # the areas the code is split into
python3 scripts/coverage_impact.py --pr N  # a pull request's test coverage impact, once ci passed
```

On a Mac, with Accessibility and Screen Recording turned on for the terminal (as for the proof of
concept, `poc/README.md`), the end-to-end tests open TextEdit, move its window, and write what they
measured to the folder given:

```sh
cargo test --package hudkata-macos --test three_calls -- results
cargo test --package hudkata-app --test one_at_a_time   # HudKata Next beside a stand-in
```

HudKata Next itself, from source: `cargo run --package hudkata-app`; packaged as its `.dmg`, as CI
does, `packaging/package.sh` (its header says what it needs).

## The macOS proof of concept

One app, as small as it can be, that binds the front window to one hotkey and slides it from the
top edge and back. Each question below is a spike: a few lines that answer it, with what was
measured written down.

**Where it runs.** On GitHub's Apple silicon runners, in a workflow that builds the app, starts it
straight from a step (so it runs with the Accessibility and Screen Recording that the runner's
image grants its agent and `/bin/bash`), opens the test apps (TextEdit, Safari and an Electron app),
presses the hotkeys with synthetic key events, and keeps what each spike measured, with recordings
of each slide and every frame's change counted, as the run's artifacts. A runner is a virtual
machine with one display at 60 Hz, so what needs real hardware waits for **the final look**: one
session on the owner's Mac, with HudKata.app from the `dev` draft release, or `HudKata hud` built
from source (`poc/README.md`).

| Spike | What it found | Architecture | Where |
|---|---|---|---|
| Permissions | Both reach an app started from a step | A2.2, A2.4 | CI |
| Hotkey | `RegisterEventHotKey` toggles reliably; the double-tap chord (Cmd, Cmd+1) toggles and swallows its key, and every near miss passes through | A2.1 | CI |
| Accessibility | A position set takes 0.1–2.6 ms; one a frame keeps up | A2.2 | CI |
| The walls | No edge lets a window go: the menu bar, 40 points left and right, 87 at the bottom | A2.2 | CI; two displays at the final look |
| Out of sight | An app's only window: its app hidden, through Accessibility, no animation. One of several: parked in the right-most display's bottom-right corner (40 × 87 points stay on screen) under the HUD tab, its app and other windows untouched; minimizing plays the genie on a real Mac | A2.3 | CI; the genie and the tab on the owner's Mac |
| Pictures | 10–15 ms, 1:1 with the window's shadow from a display filter of the one window; only windows in view; not while the same process streams | A2.4 | CI |
| The slide | A picture in an overlay below the Dock, out of and into all four edges at 60 frames a second | A2.5 | CI; 120 Hz ProMotion at the final look |
| The handover | 0–8 pixels with one shadow at a time; Electron's shadow swap about 1,300 | A2.5 | CI, frame by frame; the final look |
| Staying docked | Every drag ends docked; macOS 15's tiling undone | A2.8 | CI, synthetic drags; real ones at the final look |
| HUD mode | The prefix (Cmd, Cmd; Ctrl, Ctrl; Option, Option) opened it, with its rings; ↑ bound a window, ⌫ gave it back at its first frame; 1 slid it out and in; a click on the HUD window opened it with the HUD staying in view, and a sector slid it out and in | A2.1, A2.10 | CI, synthetic keys; a real keyboard at the final look |
| The frame | Three sides and the numbered tab; the tab resized the window (661 × 433 to 741 × 455, centered), its own edge didn't | A2.11 | CI, synthetic drags; a real mouse at the final look |
| Sliding out when the focus leaves | The focus moving to Finder slid the HUD out | R4.7 | CI |
| Spaces | With a second Space, made through Mission Control: a HUD left on the first was put away there, and its sector, clicked on the second, slid it in and went to its Space | A2.6 | CI, one display; full screen and two displays at the final look |
| Signing | Not run: a runner is new each time | A2.7 | The final look |

**The final look,** on the owner's Mac with HudKata.app, is recorded in
[#39](https://github.com/MojoKata/HudKata/issues/39), and done once more with the Rust app before it
replaces the proof of concept. It covers the slide at 120 Hz on ProMotion; a HUD on a second display,
and on an edge two displays share; a HUD over a full-screen app, and with its window on another
Space; real drags, and tiling; the prefix and HUD mode on a real keyboard, and the HUD window's click
while secure input is on; the frame and its tab with a real mouse; the HUD window, and a parked
window (back at its size), on displays of other sizes and arrangements; whether Electron's shadow
swap can be seen; and whether the grants last across builds signed with the development
certificate.

**Done** when the hotkey slides a bound window of each of the three test apps out of the top edge
and back, ten times in a row, the recordings show no jump, flash or double, and at the final look
the owner can't tell that a picture moved instead of the window. In CI, TextEdit (with a second
window) and Safari each made ten toggles, and the Electron window went out of and into every edge;
the final look is the rest. What it finds goes into A2 and the requirements. Its code stays in `poc/`
until the Mac app replaces it (step 3 of the plan).
