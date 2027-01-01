# Testing

How HudKata's code is tested, so that each piece built is reliable: how the code is shaped for
tests, the rules every test and change follows, coverage, property tests, the link from the
requirements to the tests, and what `ci` runs. How to run the tests is in
[`DEVELOP.md`](../../DEVELOP.md), "Tests".

## Built to be tested

Every piece is shaped so its logic can be tested in milliseconds, with no window, display or Mac.
A piece that can only be shown working on a real Mac is shaped wrongly.

- **The core is plain.** `crates/core` is plain functions and types over plain data: it makes no
  system call, reads no clock, starts no thread and touches no file. Time comes in as a value (a
  slide is asked where it is *at* a time, `slide.rs`), so a test moves the clock by passing another.
- **One way to a platform.** All the core needs of a platform goes through one `Driver` trait
  (A1.2), and a fake driver, whose windows are records, runs the core's tests.
- **A HUD's states are a table.** What each impulse does in each of a HUD's states (R4.10) is
  plain functions of their own (`toggle.rs`), whose tests go through every state and impulse; the
  manager's tests give every impulse to a HUD in every state through the fake driver and check
  where it is once given and once arrived, so the manager follows the table. Nothing waits on a
  slide: the fake's clock moves only when a test moves it, so a test turns a HUD back part way, or
  moves two at once, by giving the impulse at the time it names.
- **Thin drivers.** A driver (`crates/macos`, later Linux's and Windows') holds the system calls and
  the glue between them. Logic in it moves to the core: choosing the window whose frame is nearest
  and the display it is on is `geometry.rs`'s, which the macOS still only feeds. What is truly one
  platform's has unit tests in its driver's crate, run on that platform's runner.
- **The end-to-end tests** run the real driver on a runner (below), for what only the system can
  show.

## The rules

- **A bug fix starts with its test,** seen failing because of the bug, and the test and the fix land
  in the same commit, so the bug can't come back unnoticed.
- **New code comes with its tests** in the same pull request. A module under the bar of "Coverage"
  doesn't merge.
- **Wait for the event, never for a set time.** A test that waits on real work (a thread,
  ScreenCaptureKit's answer, a window moving) waits for the event or state that says it is done,
  under a generous ceiling, 30 seconds, that only a failure ever reaches; it never sleeps a set time
  and hopes. The one fixed wait shows that nothing happens: as short as the claim allows, then a
  check that nothing changed. A pause before a picture kept for a person (a pulse, a fade), which
  no check reads, says so. A wait before a step that isn't met says what it waited for, and the
  check after the step says what came of it. A key sent to a window waits for that window to hold
  the keyboard, as HudKata reports it (`keyboard`): HUD mode's keys for HUD mode open and its HUD
  window holding it, not a time after the prefix. Logic on a clock is tested by passing it times.
- **Names say the behavior,** as a sentence: `reversing_goes_back_from_where_it_is_in_the_time_left_in_proportion`.
- **Fast.** A unit test runs in under 100 ms, and all of them in under 30 seconds, so they can run
  on every save.

## Coverage

`scripts/coverage.py` measures the unit tests of the core with `cargo-llvm-cov`. The drivers are
left out: they are nearly all system calls, which the end-to-end tests exercise.

- **Each module at 80%,** of its lines and of its regions (each part of a line that can run on its
  own: each side of an `a && b`, each arm), before its pull request merges. Regions catch the
  untested half of a condition, which a line's count hides. (True branch coverage needs a nightly
  compiler; regions come with the stable one.)
- **A floor per crate,** in `tests/coverage-floor.json`, for its lines and its regions: a crate below
  its floor fails `ci`. A change that raises a crate's coverage raises its floor in the same change,
  with `scripts/coverage.py floor`, which sets each floor to the measure less 3 lines (and 3
  regions), rounded down to a tenth of a point, so run-to-run jitter doesn't fail it, and never
  lowers one; `ci` warns when a floor could rise. A floor is lowered only by hand, with the reason
  in the commit.
- **By area:** the check prints a table of the areas (below), each one's files, lines and regions,
  and the total, which is also the run's summary.
- **The changed lines:** on a pull request, each stretch of the lines it adds or changes in a
  measured crate that no test reaches is a note on those lines in the pull request's diff.
- The report, as HTML, is the run's `coverage` artifact.

## Areas

The code is split into **areas** by subject, in `scripts/areas.py`: today `geometry`, `ids`,
`slide`, `toggle` and `test support` in the core, one module each; and `macos`, the driver, and
`app`, the app, which coverage doesn't measure. As the core grows an area holds several modules
(`hud`, say, once there are a HUD's state and settings). Every module of a measured crate is in
exactly one measured area, and the coverage check fails on one that isn't: a pull request that adds
a module puts it in an area, or starts one.

## A pull request's coverage impact

Every pull request's description ends with its **Test coverage impact**, which
`scripts/coverage_impact.py --pr N` prints once its `ci` run has passed: each area's lines and
regions before (master's last green run) and after (the pull request's; when the CI shortcut
passed it, the run that tested the same tree), and the gain. The rows are
each area the pull request's files are in, however little it moved; any other area that moved half
a point or more; and the total, always. Each figure after carries its band's mark: ⭐ from 95%, 🟢
from 80%, 🟡 from 60%, 🔴 under it. With `--all` it lists every area, for a full report.

## Property tests

Where a rule holds for every input, a property states it and `proptest` tries inputs, shrinking a
failure to its smallest case: a slide's progress stays between its ends and only moves toward its
end; a reversal never jumps; an id reads back from how it is shown; a docked window that fits stays
in its area. Example tests stay for the cases a requirement names.

- **Every run:** a fixed seed and 64 cases a property (`crates/core/src/props.rs`), so a run is fast
  and never flaky. A property names no count of its own: the deep run's would then be no larger.
- **Deep:** 10,000 cases a property from a random seed (`HUDKATA_DEEP`), in the weekly `deep`
  workflow and by hand before a release.
- **A failure found is kept:** proptest writes its case to `proptest-regressions/` beside the
  module, the deep run keeps those as its artifact, and checked in, each runs first in every run
  after. The fix follows the rules: the case is the bug's failing test.

## Requirements

A test that shows a requirement says so in its doc comment's first line, before a colon:
`/// R4.6: reversing goes back from where it is.` (several: `/// R4.2, R4.4: ...`). The line may
also name the architecture the test relies on, by its ids in `docs/architecture/`:
`/// R5.2, A4.1: ...`. Those count for no requirement, and a line of them alone names none.
`tests/requirements-built.txt` lists the items whose code is built, and a change that builds one,
whole or in part, adds it. `scripts/requirements.py` lists each built item no test names, and each
requirement id a test names that no requirement has; `ci` prints it, and it fails nothing.

## Mutation testing

Not yet: coverage is the measure. It is taken up when the owner raises it, starting from the shared
`mutation` skill (`agents/skills/mutation`).

## CI

The `ci` workflow (`.github/workflows/ci.yml`) runs on every pull request and push to master, and
its `ci` job is the one check the master branch requires.

- **`tested`,** first: the pr-stack skill's CI shortcut (`agents/skills/pr-stack`). On a pull
  request whose tree (the pull request merged into master) a passing run of its head commit, or of
  the head's parents, already tested, it answers `true` (`agents/skills/pr-stack/same_tree.py`),
  and the jobs below are skipped: master merged into a stacked pull request after the squash below
  it, or an empty commit, changes nothing they would test. Any doubt answers `false`, and a push to
  master always runs in full.
- **`unit`,** on Linux and macOS: the format (`cargo fmt --check`), the lints (`cargo clippy`, its
  warnings failing) and the unit tests; on Linux, the coverage, the scripts' own tests and the
  requirements' report above. Its Mac runs are on macOS 26, Apple silicon and Intel (see `ci`).
  Each Mac's runs of `unit` and `macos` go to a Mac of the owner's own, a fresh macOS 26 VM for
  each job with the same grants, when build-mojo's routing action, which `tested` runs from the
  `build-mojo/` submodule, sends them there (`tested`'s `mac` and `mac_intel`): on a trusted run,
  for each Mac that HudKata's projects file in
  [MojoKata/build-mojo](https://github.com/MojoKata/build-mojo), `projects/hudkata.json`, lists,
  read from build-mojo's master as the run goes. The routing is static, with no switch: while a
  listed Mac is down its jobs wait for it, until it's taken out of the file's `macs`. The
  repository's variables `HUDKATA_MAC_RUNNER`, `HUDKATA_MAC_RUNNER_INTEL` and `HUDKATA_MAC_TRUSTED`
  are no longer read (`mac/runner.sh`, in build-mojo; DEVELOP.md, "A Mac of your own as CI's Mac
  runner").
- **`macos`,** the end-to-end tests on macOS 26, on Apple silicon and on Intel, where the Mac grants
  Accessibility and Screen Recording: GitHub's Apple silicon image and the owner's VMs on either
  Mac do, GitHub's Intel image doesn't, so there the same job runs without them (Dec 22; what only a
  real Intel Mac shows is on #48's checklist). Each packages its own `.dmg` (`-arm64`, `-x86_64`)
  for the `dev` draft. Those Macs grant Accessibility and Screen Recording to `/bin/bash` and the
  runner's agent, so each is started straight from a step.
  They check what came of what they did (the window moved, the still's size, HudKata refusing
  to start beside HudKata-POC and stepping aside when it starts); what they measured
  (times, pixels) is kept as the run's `macos-results` and fails nothing, as it varies with the
  runner's load. `crates/app/tests/huds.rs` runs HudKata as the app, with TextEdit and Finder,
  pressing the keys and the mouse through the HID event tap as a person would (`crates/macos/src/synth.rs`),
  and reads what came of each step from the windows, through Accessibility, and from the state the
  app writes for the tests (`HUDKATA_REPORT`); the run is filmed, and fails if the app ever
  panicked. A HUD's window closed, TextEdit still running, its id asks TextEdit for a window and
  slides the one it makes in (R2.4). With Reduce motion on, saved as the Settings window saves it,
  its id fades it out and in where it is (R9.1). Killed with SIGKILL, as a crash would end it, with HUD 5 out of
  sight, HudKata leaves TextEdit hidden and written down; started again, it shows TextEdit first,
  then HUD 5 takes it out of sight again (R2.7, R2.8). It ends with the Settings window
  (`hudkata settings`): it opens, Discard closes it with nothing written, and Save writes the
  settings and closes it; and a launcher for TextEdit, saved as the Settings window saves one,
  TextEdit quit, its id starting TextEdit and sliding its window in. Then it packages HudKata's `.dmg`
  (`packaging/package.sh`), so a change that breaks the packaging fails before it merges, and checks
  Start at login on the app as installed, in Applications: turned on, read back from the system
  (`SMAppService`), and turned off (`hudkata --login`).
- **`dev`,** on a push to master that changes the Rust app or its packaging: that `.dmg` as the
  draft pre-release `dev` (`packaging/release-dev.sh`; DEVELOP.md, "HudKata and HudKata-POC").
- **`linux`,** on GitHub's Ubuntu 22.04 runner, the first Linux target's system (#54): the X11 calls
  of A4.1 (`crates/linux/tests/x11_calls.rs`) in an X11 session like KDE Plasma 5.24's, KWin on a
  virtual display (`scripts/linux-session.sh`, with the packages of `scripts/linux-packages.txt`).
  They open KWrite and check what HudKata relies on (its frame, moving it, minimizing and showing
  it, the focus there and back, Ctrl, Ctrl from the raw key events, its picture, and made smaller on
  the X server as the rolodex's cards are, a still of it, its pixmap copied into one of HudKata's,
  showing what it shows (R5.4), first the window manager's way with a parked window, found as the
  driver finds it with a window of HudKata's own, three quarters of the display's usable area and mapped
  straight at the parking spot, its size and where it settled kept (moved under KWin and xfwm4, withdrawn under
  Muffin, Marco and Openbox), then its slide out of the top and back in HudKata's overlay, parked, or,
  where the window manager keeps a parked window in view, withdrawn and mapped back at its frame
  under a still of it (R5.2), staying docked when moved, and in full screen: filling the display,
  HudKata's own window showing over it, another window given the focus going over it as it stays in
  full screen, and the focus back putting it on top again; then withdrawing under every window
  manager: let go, marked and in the save-set, mapped back where it showed with its app's size
  hints its own again, maximized and kept on top kept across it, and withdrawn by a HudKata (the
  test run again as a child) killed with SIGKILL, the X server mapping it back where it showed,
  its mark on it for the next start, which puts back what withdrawing changed), and keep what KWin did and how
  the slide's frames were timed as the run's `linux-results`. Then `crates/app/tests/linux_huds.rs`
  runs HudKata itself as the app with KWrite, typing through XTEST as a keyboard would: Ctrl, Ctrl
  and ↑ bind it, its title its title pattern, its id slides it out (parked past the display, out of
  the taskbar, or withdrawn where the window manager keeps a parked window in view, at once, its
  frame, watched from a connection of the test's, never moved toward the corner first, and then,
  mapped again by the test as its app would, withdrawn again once still) and back, a click
  on the HUD window opens HUD mode and the mouse on a sector gives its label, the prefix closes it;
  with a second KWrite as HUD 2, slid out, the prefix and TAB show the rolodex, every HUD a card,
  drawn (its panel kept as `rolodex.png`), ↓, Shift+TAB and TAB roll it, Enter slides in the HUD
  selected, Esc and a click outside close it, with HUD 2's window focused TAB opens it on HUD 2's
  card (TAB and Shift+TAB open on the card of the HUD shown with the focus, else the first or the
  last), and a click on a card chooses it;
  with another KWrite in full screen (R6.4), the HUD window and HUD mode show over it, HUD 1's id
  slides HUD 1 in over it with the focus, stacked over it, and out again, the focus back to it, on
  top, still in full screen;
  Settings… in the HUD window's menu opens the Settings window, drawn, on its Settings tab and on the
  HUD whose window had the focus, and again brings the same one to the front, Discard closes it with
  nothing written; Reduce motion is turned on on its Settings tab; its HUDs tab draws the id picker
  (HUD 1's id in its color, an id no HUD has dim), HUD 1's slide is set there to 0 ms and to stay
  when the focus leaves, Save writes it all and closes it, HudKata takes it, and its id then hides
  and shows the window at once; with Reduce motion on, and then with KDE's animations at Instant
  (`kdeglobals`, as its System Settings writes it), HUD 1's id fades it out and in where it is, its
  picture in the overlay, watched from a connection of the test's own, only ever over its frame and
  seen part way faded (R9.1), and, pressed again while it fades out (HudKata started with fades a
  second long, `HUDKATA_TEST_FADE_MS`), turns it back in from the alpha it has, where it was (R4.6);
  Start at login stays on
  as the autostart entry made elsewhere says; a title pattern saved is taken, set by hand; a tray
  started after HudKata (the test plays KDE's StatusNotifierWatcher on D-Bus) hears it register, with
  HudKata's icon and title, and its menu lists HUD 1, Settings… and Quit HudKata, HUD 1's row sliding
  it out and in; the settings saved, the requests' file is
  taken and made once, and at the bottom its tab dragged up makes it taller, still docked; Alt, Alt
  and then Scroll Lock, tapped once, become the prefix; with the right side set, the right Ctrl's
  taps are the prefix and the left's aren't (R3.6); HUD 1 set to slide by a still picture slides
  out and back in by it, never at once (R5.5); with the
  keyboard held by another client no menu opens, a panel mapped along the bottom after HudKata
  leaves the HUD window over it, and the HUD window's menu stays above the panel; Quit HudKata in the
  HUD window's menu brings the window back, and so does SIGTERM, as at logout. Killed with SIGKILL,
  as a crash would end it, with HUD 1 out of sight, the window stays out of sight and written down,
  or, withdrawn, the X server maps it back at once, still written down (R2.7); started again,
  HudKata brings it back first, then HUD 1 takes it out of sight again (R2.8);
  killed again, with its HUDs' file gone too, the list alone brings KWrite's window back into view,
  in the taskbar, and is left empty; started again, a launcher for KWrite saved as the Settings
  window saves one (R2.4), KWrite closed, its id starts KWrite from its desktop entry and slides its
  window in, docked at the top.
  Then `linux_huds` runs again on two displays side by side (R6.1, R6.2, R6.5), in a session of
  its own on TigerVNC's Xvnc in Xvfb's place (`HUDKATA_XSERVER=xvnc`, on display 98), whose screens
  it lays out as a VNC viewer does (RFB's SetDesktopSize), each an output of RandR's as a desktop's
  displays are (#128): two of 1920 x 1080, the left the main one; HudKata's HUD window in the right
  one's corner; KWrite bound there docks at its top and goes out and in there; moved to its left
  edge, the one it shares with the main display, its slide out and back in shows only on its own
  display, every overlay it's drawn in within it (R4.2.1); that display unplugged (the screen shrunk
  to the main one, as a desktop shrinks it), the HUD window goes to the main one's corner and the
  shown HUD docks at the top of the main one, HudKata moving it itself, as xfwm4 and Openbox leave a
  window from a display gone barely in view; plugged back, both go back; out of sight as the
  display goes, its window stays out of sight, parked again at the corner the displays have now, and
  its id slides it in on the main one; out of sight as it comes back, its id slides it in on it
  again. What it saw is kept in `linux-results/two-displays` (`linux-two-displays.json`), with known
  gaps of its own (`<name>-linux_huds_two_displays.txt`).
  Then it builds HudKata's AppImage (`packaging/appimage.sh`), so a change that breaks the
  packaging fails before it merges, and starts it once in the session (`packaging/appimage-check.sh`:
  it answers whether it starts at login, puts up its HUD window, and quits on SIGTERM), twice:
  unpacked (`APPIMAGE_EXTRACT_AND_RUN`), then as a desktop opens it, mounted through FUSE
  (`HUDKATA_FUSE=1`, with Ubuntu 22.04's `fuse3`), the check also seeing the mount while the app
  runs. It keeps it as `hudkata-appimage`, which the `dev` job puts in the `dev` draft on a push to
  master.
  `scripts/linux.sh` runs the same in a container on any machine with Docker
  (`tests/linux/Dockerfile`).
- **`linux-mint`,** the same tests, two displays too, on the second Linux set-up (#59): Linux Mint
  27 with KDE Plasma 6.6's KWin on X11 and Breeze's window decoration (`kwin-style-breeze`), so KWin draws title
  bars round the windows as on a KDE desktop (the X11 calls keep `_NET_FRAME_EXTENTS` as
  `its decoration`), in a container of Mint's own image on GitHub's Ubuntu 24.04 runner
  (`tests/linux/mint27.Dockerfile`, with the packages of `scripts/linux-packages-mint27.txt`), run
  by `scripts/linux.sh` with `HUDKATA_DISTRO=mint27`, as on any machine with Docker; what they
  measured kept as the run's `linux-mint-results`. On Mint the X11 calls also find KWrite's icon
  through its desktop file, as KDE Frameworks 6's apps set none on their window (A4.1).
- **`appimage-mint`,** the AppImage people download on Mint (#59): the one `linux` built on Ubuntu
  22.04 and kept as `hudkata-appimage`, started in `linux-mint`'s container by
  `packaging/appimage-check.sh`, as in `linux`: it answers whether it starts at login, puts up its
  HUD window, and quits on SIGTERM, unpacked and then mounted through FUSE, as a Mint desktop opens
  it (Mint's `fuse3`; `scripts/linux.sh` gives the container the runner's `/dev/fuse` with
  `HUDKATA_FUSE=1`). It waits for `linux`, so it is a job of its own, and `linux-mint`'s tests
  don't wait with it.
- **`linux-wm`,** `linux-mint`'s two tests under the other window managers that follow EWMH, which
  R1.1 promises HudKata runs under, each in KWin's place in the same Mint 27 container
  (`scripts/linux-session.sh`, `HUDKATA_WM`), one job each: Muffin (`muffin`), Cinnamon's, Linux
  Mint's own desktop; xfwm4 (`xfwm4`), Xfce's; Marco (`marco`), MATE's, each compositing; and
  Openbox (`openbox`), which doesn't. What they measured is kept as the run's
  `linux-wm-<name>-results`. Under xfwm4 every check passes. Under the others HudKata has gaps,
  known and written down (Dec 30), each listed as the checks it fails in
  `tests/linux/known-gaps/<name>-<test>.txt` with why (`crates/linux/src/known_gaps.rs`), and
  the job holds to exactly them: a listed check failing is printed `KNOWN`; one not listed failing
  fails the job, and so does a listed one that passes, or that the run never reaches, so a list only
  shrinks as its gaps are fixed. Under KWin no list is read. Muffin and Marco keep a window wholly on
  the display, and Openbox keeps 67 to 115 pixels of it there, more than the HUD window covers at the
  parking corner, so under all three a parked window is withdrawn (R5.2, Dec 31), which their
  parking checks hold to. The gaps, in the X11 calls alone:
  - **Muffin and Marco**: a window's picture there holds the frame's invisible border, 10 pixels
    round it, which the picture's checks don't expect.
  - **Openbox**: a window moved back from past the display ends a few pixels from where it was asked
    to go.
- **`linux-scale`,** HudKata's own windows at a desktop's display scale of 2 (R6.6), in the same
  Mint 27 container with KWin: `scripts/linux-session.sh` sets `Xft.dpi` to 192 among the root
  window's X resources (`HUDKATA_SCALE=2`, which `scripts/linux.sh` passes on), as KDE, GNOME and
  Cinnamon set a desktop's scale: before KWin starts, and again once it's up, as KWin 6.6 clears the
  X resources as it starts (Dec 31). `crates/app/tests/linux_huds.rs`, seeing the
  scale, checks only those windows, with HudKata alone: the session's scale read back as 2; the
  HUD window 128 x 216 pixels in the display's corner by X11's own geometry while HudKata's report
  says 64 x 108 points; a click on it opening HUD mode 1240 pixels square in the corner for its 620
  points, and again closing it; its right-click menu twice its points in pixels, on the display, and
  Esc closing it; each of the three drawn at 2x, its pixels those of its drawing at 2x
  (`crates/linux/src/draw.rs`), not a drawing at 1x made larger; and HudKata quitting on SIGTERM,
  never having panicked. What it saw is kept as the run's `linux-scale-results` (`linux-scale.json`
  and the windows' pictures). At a scale of 1, the default, every other run is as it was.
- **`ci`** passes only when every job before it did, or when `tested` answered `true`
  (`scripts/ci_gate.py`, which reads the run's jobs). On master a Mac job must pass on both Macs.
  On a pull request it passes when it passed on either and failed on neither: GitHub's Mac runners
  are often short, and a Mac given no runner (cancelled) doesn't count against it (the owner,
  Dec 22). But when the owner's Mac took one Mac's jobs, a pull request that changes Mac code
  waits for them: when this run's Apple silicon jobs went to the owner's Mac (`tested`'s `mac`,
  their runs-on holding `self-hosted`), `unit (macos-26)` and `macos (macos-26)` must pass, Intel's
  passing or given no runner, and cancelled ones fail it; and the same for Intel, by `tested`'s
  `mac_intel`, `unit (macos-26-intel)` and `macos (macos-26-intel)` passing. When the owner's Macs
  took both, both must pass. Mac code is
  `ci_gate.py`'s `MAC_CODE`: `crates/macos/`, the app's macOS-only sources
  (`crates/app/src/mac*.rs`, the files gated `#[cfg(target_os = "macos")]` whole), its Mac tests
  (`crates/app/tests/huds.rs`, `one_at_a_time.rs`) and the `.dmg`'s packaging (`packaging/package.sh`, `Info.plist`,
  `dmg_art.py`, `dmg_settings.py`, `fix-mac-wont-open.txt`). `tested` finds the files a pull
  request changes (`git diff --name-only` of the merge against its base, its first parent, in its
  checkout) and answers in its output `mac_code` (`ci_gate.py mac-code`),
  which `ci` passes to the gate; when git can't say, it counts as Mac code. A run `tested` passed
  (`true`) still passes before the gate. If master's Mac job gets no runner, its run is started again by hand
  (`workflow_dispatch`), or the owner's Macs take its jobs (above). On a pull
  request it then keeps the tree it passed as the artifact `tested-tree`, which `tested` reads, and
  on a run `tested` passed, also `run`, the run whose tree it matched: such a run builds nothing, so
  a tool after what a full run built follows `run`; a failed run keeps none, so the run after it
  runs in full.

The `deep` workflow (`.github/workflows/deep.yml`) runs the property tests deep, weekly.
