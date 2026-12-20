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
| Code | The macOS proof of concept, in `poc/`; the Rust workspace, in `crates/`: the core's first modules (ids, the slide, the toggle) and the macOS driver's three calls; HudKata Next (below) next |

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
   proof of concept piece by piece, each with its tests. Once it does all that the proof of concept
   does, one pull request makes it HudKata, `com.mojokata.hudkata`, in the `dev` build, and removes
   `poc/`.
4. **The rest of the requirements on macOS:** Settings (R7.2), reversing a slide (R4.6), the HUDs kept
   across a restart (R1.4, R2.3), windows brought back after a crash (R2.7), reduced motion (R9.1).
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

## Tests

- **Unit tests** run the core against its fake driver (A1.2), with no windows, on Linux and macOS
  runners.
- **End-to-end tests** run the app on a macOS runner, driven by synthetic keys and mouse. They check
  what came of it: the window docked, out of sight, back at its frame, the focus where it belongs.
  A slide's frame times, and the pixels that change at a handover, are kept with each run but fail
  nothing, as they vary with the runner's load.
- **Both run on every pull request,** and both must pass before it merges, through the one check the
  branch requires, `ci`.
- **Coverage:** unit tests reach 80% of each of the core's modules. The drivers are left out: they are
  nearly all system calls, which the end-to-end tests exercise.
- **The check, `ci`** (`.github/workflows/ci.yml`): the format (`cargo fmt`), the lints (`cargo
  clippy`, warnings failing) and the unit tests on Linux and macOS runners, the coverage on Linux
  (`scripts/coverage.sh`), and the end-to-end tests on macOS, what they measured kept as the run's
  `macos-results`. So far those are the three calls of A1.1 (`crates/macos/tests/three_calls.rs`),
  against TextEdit.

**Running them.** Rust comes from [rustup](https://rustup.rs), which installs the version
`rust-toolchain.toml` names. From the repository's top folder:

```sh
cargo test --workspace     # the unit tests
sh scripts/coverage.sh     # their coverage, each of the core's modules (cargo-llvm-cov, jq)
```

On a Mac, with Accessibility and Screen Recording turned on for the terminal (as for the proof of
concept, `poc/README.md`), the end-to-end tests open TextEdit, move its window, and write what they
measured to the folder given:

```sh
cargo test --package hudkata-macos --test three_calls -- results
```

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
