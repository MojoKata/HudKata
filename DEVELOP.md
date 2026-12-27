# Developing HudKata

Where the build stands, and the plan of attack. What HudKata does is in the
[requirements](docs/requirements/README.md), and why it is built so in the
[architecture](docs/architecture/README.md). HudKata is free software under the GPL, version 3 or
later ([`LICENSE`](LICENSE)).

## Status

| Area | State |
|---|---|
| Requirements R1 to R10, architecture A1 to A4, mockups | Written; A2 holds what the macOS proof of concept measured; `docs/mockups/hud-mode` draws HUD mode, `docs/mockups/rolodex` the rolodex |
| The macOS proof of concept | HudKata-POC since Dec 21 (below): kept in `poc/`, not built |
| The stack (A1.1) | Rust, for the core and every driver; the three macOS calls work in Rust |
| Code | The Rust workspace, in `crates/`: the core (the HUDs and HUD mode, through one driver trait, A1.2), the macOS and Linux drivers, and the app, HudKata, in the `dev` draft as a `.dmg` for each Mac and an x86_64 AppImage (`packaging/appimage.sh`); HudKata-POC in `poc/` |
| Next | Linux on X11 ([#54](https://github.com/MojoKata/HudKata/issues/54)): HudKata binds and slides there, through the core, on the Linux driver (`crates/linux`), with HUD mode, the id picker, frames and popup menus; and Settings ([#53](https://github.com/MojoKata/HudKata/issues/53)) on both platforms, in two tabs: the prefix (a modifier's double tap, Scroll Lock, Pause or None, with R3.6's notes on macOS), starting at login (the system's own), and on macOS the permissions; and the HUDs, chosen in the id picker, each with its edge, display, pin, duration, sliding out when the focus leaves, and title pattern, which HudKata learns, and whether its id starts its app; launchers ([#33](https://github.com/MojoKata/HudKata/issues/33)), HUDs set up there for an app, with no window yet, whose id starts the app and slides its window in (R2.4); the tray icon (StatusNotifierItem); the same driver on Linux Mint 27 with KDE Plasma 6.6's KWin on X11 ([#59](https://github.com/MojoKata/HudKata/issues/59)), its tests on CI's `linux-mint` job |

## The plan of attack

The hard part of HudKata is what each platform lets one app do to another's window, and that is
found by trying it, not by reading. So the order is:

1. **A macOS proof of concept** (below): an app in Swift, on Apple silicon, that answers the questions
   the architecture leaves open for macOS, and shows that a slide can look like the window moving.
2. **The Rust project:** the workspace (a `core` crate and a `macos` driver crate), its `ci` check,
   the three macOS calls that show whether the macOS driver can be in Rust (A1.1), and the first of
   the core with its tests. If the three calls go badly, only the driver crate becomes Swift. From
   its first build the app was HudKata Next, installed beside the proof of concept (below).
3. **The Mac app:** done (Dec 21). The core and its fake driver (A1.2), and the macOS driver, moved
   over from the proof of concept piece by piece, each with its tests, following the requirements
   where the two differed as the owner settled them (Dec 20). Its look on the owner's Mac
   ([#48](https://github.com/MojoKata/HudKata/issues/48)) was good enough to go on: HudKata Next
   became HudKata, and the proof of concept HudKata-POC (below).
4. **Linux, on X11 first,** with **Settings** (R7.2,
   [#53](https://github.com/MojoKata/HudKata/issues/53)) built with it, on Linux and macOS: Ubuntu
   22.04 with its stock KDE Plasma 5.24, in its X11 session
   ([#54](https://github.com/MojoKata/HudKata/issues/54)), with a small proof of concept first for
   what A4.1 leaves open. As the owner settled it (Dec 21): the slide is a picture in HudKata's
   overlay, as on the Mac; HudKata draws its own windows in Rust (`tiny-skia`, `cosmic-text`);
   Settings is `egui`; the prefix is Ctrl, Ctrl by default; the end-to-end tests run in a container
   (Ubuntu 22.04, KWin on a virtual display), here and on CI, and the feel on the owner's machine;
   each build is an x86_64 AppImage in the `dev` draft, beside the `.dmg`. Then Linux Mint, its current release with the latest KDE Plasma it can
   run, on X11 ([#59](https://github.com/MojoKata/HudKata/issues/59)); KDE Plasma 6 on Wayland,
   through the KWin script ([#60](https://github.com/MojoKata/HudKata/issues/60)); GNOME on Wayland,
   through the GNOME Shell extension ([#61](https://github.com/MojoKata/HudKata/issues/61)).
5. **The rest of the requirements,** for later, each with its issue: windows brought back after a
   crash (R2.7, [#56](https://github.com/MojoKata/HudKata/issues/56)), reduced motion (R9.1,
   [#57](https://github.com/MojoKata/HudKata/issues/57)), and full-screen apps (R6.4,
   [#58](https://github.com/MojoKata/HudKata/issues/58)): built on Linux, where a HUD slides in over
   one; on macOS a HUD goes to its own Space, built and waiting on the owner's Mac to confirm it
   (A2.6).
6. **Windows,** with a small proof of concept first for A3's open questions (moving once a refresh, a
   DWM thumbnail beyond the display).
7. **The first release:** packaging and signing, with the Intel Mac app beside the Apple silicon one.

**The proof of concept is HudKata-POC,** kept but not built (Dec 21): `poc/` stays, but nothing
builds it unless the owner asks to bring it back, when `.github/workflows/poc.yml` is run by hand.
It is the reference HudKata was held to, and gets no changes.

Later: a setting for a HUD's size against its edge (R4.4), once docking at the window's own size
works on every platform.

## HudKata and HudKata-POC

The Rust app is **HudKata** (Dec 21): `HudKata.app`, bundle id `com.mojokata.hudkata`, its HUDs in
`~/Library/Application Support/HudKata/`, in the `dev` draft pre-release. Until then it was HudKata
Next, installed beside the proof of concept; the proof of concept is now **HudKata-POC**.

- **HudKata-POC:** `HudKata-POC.app`, bundle id `com.mojokata.hudkata.poc`, its HUDs in
  `HudKata-POC/`, its draft `poc`. It is not built (above).
- **One at a time.** Both take the same prefix. Started while HudKata-POC runs, HudKata says to quit
  it from its menu bar item first, and exits, doing nothing to it. When HudKata-POC starts while
  HudKata runs, HudKata steps aside: it brings its windows back, keeps its HUDs, says why, and quits.
- **HudKata Next's HUDs, carried over once:** on HudKata's first start, HudKata Next's `huds.json`
  takes the place of the proof of concept's in `HudKata/`, which is kept beside it as
  `huds.poc.json`; HudKata Next's is renamed `huds.carried.json`, so it happens once
  (`crates/app/src/carry.rs`).
- **The prefix is Cmd, Cmd** (either side) and nothing else (R3.6's default), until Settings (R7.2)
  lets it be changed.
- **The `dev` draft pre-release:** each push to master whose run passes, with the Rust app changed
  since the commit the draft was built from (so a push whose run failed is caught up by the next),
  replaces it with a
  `.dmg` of `HudKata.app` for each Mac, Apple silicon (`-arm64`) and Intel (`-x86_64`), both on
  macOS 26, the one version supported (`packaging/release-dev.sh`), signed with the development certificate
  "HudKata Dev (CI)" (A2.7), so its grants last from build to build, and carry over from the proof
  of concept, which had the same id and certificate. Its packaging is the top-level `packaging/`.

**Built:** all the proof of concept does, as the requirements have it since the owner settled where
the two differed (Dec 20): the prefix and HUD mode, binding, sliding out and in, parking and hiding,
staying docked, the frame and its tab, the id picker, the focus, each HUD on its own display, the
HUDs kept across a restart, the windows out of sight written down and brought back after a crash
(R2.7, [#56](https://github.com/MojoKata/HudKata/issues/56)), the menus, quitting at logout and shutdown, and one at a time beside
HudKata-POC; and since, HUD mode waiting when clicked open, hover and labels on its rings, and the
rolodex (R10.7, [#38](https://github.com/MojoKata/HudKata/issues/38)): the prefix, then TAB, shows
every HUD as a card in 3D, on macOS and on Linux; reduced motion (R9.1,
[#57](https://github.com/MojoKata/HudKata/issues/57)): with the system's setting or HudKata's own on,
a HUD fades where it is instead of sliding; and full-screen apps (R6.4,
[#58](https://github.com/MojoKata/HudKata/issues/58)): on Linux a HUD slides in over one, and on
macOS it goes to its own Space, which waits on the owner's Mac to confirm it; and several HUDs
moving at once (R4.10), each HUD in one of four states moved by impulses, nothing waiting on a
slide; and Settings' last fields (R7.2, [#53](https://github.com/MojoKata/HudKata/issues/53)): the
way each HUD slides (R5.5), on Linux a live picture or a still, on macOS a still alone, and the
prefix's side, either, left or right (R3.6). The
core's manager does it through the macOS driver (`crates/core`, `crates/macos`);
`crates/app/tests/huds.rs` drives it on CI's Mac as a person would, and
`crates/app/tests/one_at_a_time.rs` keeps it out of HudKata-POC's way.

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
cargo test --package hudkata-app --test one_at_a_time   # HudKata beside a HudKata-POC stand-in
```

On any machine with Docker, the Linux tests run in a container like CI's Ubuntu 22.04 runner, KWin
on a virtual display (`tests/linux/Dockerfile`), or like its `linux-mint` job, Linux Mint 27 with KDE
Plasma 6.6's KWin (`tests/linux/mint27.Dockerfile`):

```sh
scripts/linux.sh                       # the unit tests, then the X11 calls, results in linux-results/
scripts/linux.sh bash                  # a shell in its X11 session
HUDKATA_DISTRO=mint27 scripts/linux.sh # the same on Linux Mint 27, its build in target/mint27
```

HudKata itself, from source: `cargo run --package hudkata-app`; packaged as its `.dmg`, as CI
does, `packaging/package.sh` (its header says what it needs).

## A Mac of your own as CI's Mac runner

GitHub's Apple silicon runners (`macos-26`) are often not given, so the end-to-end tests rarely
run, and its Intel image (`macos-26-intel`) doesn't grant Accessibility, so on Intel they don't run
at all. A Mac of the owner's can take either Mac's jobs instead: the runs of `unit` and `macos` on
that Mac (`unit (macos-26)` and `macos (macos-26)`, or `unit (macos-26-intel)` and
`macos (macos-26-intel)`, the names `scripts/ci_gate.py` groups), each in a fresh macOS 26 VM
cloned for that job and deleted after it, with a just-in-time runner for that one job and no reach
into the Mac's local network; every other job stays on GitHub. On the owner's Intel Mac, whose VMs
grant Accessibility and Screen Recording as the Apple silicon ones do, `macos` runs the end-to-end
tests too. The script that does it, `mac/runner.sh`, lives in its own repository,
[MojoKata/build-mojo](https://github.com/MojoKata/build-mojo), whose
[`mac/README.md`](https://github.com/MojoKata/build-mojo/blob/master/mac/README.md) says how to set
up each Mac, what each step does, and its `--probe`, `--status`, `--stop` and `--remove`. It serves
the projects of the MojoKata organization (its `BUILD_MOJO_ORG`, by default) that build-mojo's
projects files list, HudKata among them, its runners the organization's.

- **An Apple silicon Mac** runs the VMs with Tart, Softnet keeping them off the Mac's network; its
  clones' runners are labelled `hudkata-mac`.
- **An Intel Mac** runs them with VMware Fusion. Its clones are on a host-only network that the
  Mac's own kernel NATs and filters (a pf anchor), in Softnet's place, so they reach GitHub but not
  the Mac's local network or its own services (`mac/README.md`, "The network on Intel"); its
  clones' runners are labelled `hudkata-mac-intel`.

HudKata's CI sends its jobs there by build-mojo's routing action, which the `tested` job of
`.github/workflows/ci.yml` runs from the `build-mojo/` submodule (the workflow's header says how;
build-mojo's `README.md`, "The routing action"). The action reads HudKata's projects file,
[`projects/hudkata.json`](https://github.com/MojoKata/build-mojo/blob/master/projects/hudkata.json),
from build-mojo's `master` as each run goes: the Macs it lists (`macs`) take their jobs on a
trusted run (a push to master, a run by hand by a login the file trusts, or a pull request by a
trusted login from this repository or a trusted login's fork, its actor and triggering actor
trusted too), and every other run's Mac jobs go to
GitHub's own (`macos-26`, `macos-26-intel`); `tested`'s `mac` and `mac_intel` outputs carry where.
It needs no repository variable, so a pull request from the owner's agent's fork reaches the
owner's Macs too. The routing is static: there is no switch, so while a listed Mac is down (asleep,
its loop stopped) its jobs wait for it, and GitHub fails them after a day; to send them to GitHub's
meanwhile, that Mac comes out of the file's `macs` in build-mojo, for the runs that start after
that. The repository's variables `HUDKATA_MAC_RUNNER`, `HUDKATA_MAC_RUNNER_INTEL` and
`HUDKATA_MAC_TRUSTED`, which CI read before, are no longer read, and the owner deletes them. On a
pull request that changes Mac code, the gate waits for the runs of each Mac whose jobs went to the
owner's Mac, cancelled ones failing it; otherwise it lets either Mac's pass stand
(`scripts/ci_gate.py`; testing.md, "CI").

What the Mac jobs need is baked into the owner's Macs, so a job there doesn't download it each time:
[`.build-mojo/project.json`](.build-mojo/project.json) names the toolchain (`rust-toolchain.toml`,
so the version is written once). build-mojo's setup reads it from this repository's `master` when
the owner runs `mac/runner.sh` (build-mojo's `README.md`, "Job needs"). A change to
`rust-toolchain.toml` works at once: a job installs the toolchain the Mac doesn't have yet, only more
slowly, until the owner runs `mac/runner.sh` again, which `--status` says. It lists no `cargo install`
tools, as the Mac jobs install none (`cargo-llvm-cov` runs on Linux only); one a Mac job comes to
install goes in its `cargo-install` too.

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
session on the owner's Mac, with what is now HudKata-POC (`poc/README.md`).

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
the final look is the rest. What it found went into A2 and the requirements. Its code stays in
`poc/` as HudKata-POC, not built.
