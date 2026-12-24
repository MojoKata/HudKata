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
run. An Apple silicon Mac of your own can take those jobs: `scripts/mac-runner.sh` prepares a
macOS 26 virtual machine on it with [Tart](https://tart.run) (Apple's Virtualization framework),
from Cirrus Labs' Tahoe base image, the *golden VM*, and runs each job in a clone of it made for
that job and deleted after it, with GitHub's runner in the clone registered for that one job. The
VM has its own display, keyboard and permissions, so the tests' keys, clicks and screen recordings
stay in it, and the Mac's own session is untouched but for the load. It takes the Apple silicon runs
of `unit` and `macos` (`unit (macos-26)`, `macos (macos-26)`, the names `scripts/ci_gate.py`
groups); the Intel runs and every other job stay on GitHub.

In Terminal on that Mac (macOS 26, logged in), with `gh` logged in as an admin of the repository:

```sh
scripts/mac-runner.sh            # set it up, or again after a change (its header says each step)
scripts/mac-runner.sh --status   # the golden VM, the loop, its clone and runner, and the switch
scripts/mac-runner.sh --stop     # the jobs back on GitHub's Macs, the loop and its clone gone
scripts/mac-runner.sh --remove   # the same, then the golden VM, Softnet and the script's Tart gone
scripts/mac-runner.sh --probe    # the golden VM set up (or the one there), then a clone checked
```

The script picks its tool by the Mac's chip: Tart on Apple silicon, VMware Fusion on an Intel Mac
(below, "An Intel Mac"), and the rest the same on both.

Tart, Softnet, the image (by its digest), GitHub's runner and rustup are pinned in the script and
each download checked by its SHA-256. The golden VM grants Accessibility, Screen Recording and Apple
Events as GitHub's image does, writing them to its TCC databases, which Cirrus Labs' image allows by
having SIP off (if it ever doesn't, the script stops and says what to click, once, in the VM). It
has GitHub's runner installed but none registered, and runs only while the script sets it up, then
shuts down, so it never runs beside a clone (macOS lets a Mac run two macOS VMs at a time).

**The loop**, a LaunchAgent of yours, `com.mojokata.hudkata.mac-runner`, from your login on and
again whenever it stops, over and over: clones the golden VM (`tart clone`, to
`hudkata-mac-job-<time>`) and starts it headless; once it has an IP and SSH (5 minutes each, else it
didn't boot), asks GitHub for a just-in-time runner for one job (the REST API's
["Create configuration for a just-in-time runner for a repository"](https://docs.github.com/en/rest/actions/self-hosted-runners#create-configuration-for-a-just-in-time-runner-for-a-repository):
named as the clone, labelled `self-hosted`, `macOS`, `ARM64` and `hudkata-mac`, the default group)
and puts its configuration in the clone over SSH, where a LaunchAgent in admin's GUI session starts
the runner with it (`run.sh --jitconfig`); waits for that runner's one job, after which GitHub
deregisters it; then deletes the runner on GitHub if it's still there, and stops and deletes the
clone. A clone whose runner is online with no job for an hour (`HUDKATA_JIT_IDLE`, minutes) is
replaced by a fresh one, and so is one whose job runs past an hour (`HUDKATA_JOB_LIMIT`), whose
runner never comes online within 10 minutes, or goes offline for 5 (the Mac slept, say, and GitHub
gave up on the job); a failure waits a minute more each time, up to 10. Its log is
`~/.hudkata-mac-runner/loop.log`. Nothing a job does reaches a later one: the guard, the grants and
everything else come from the golden VM each time, which no job runs in.

**The runner updates itself** past its pin: when GitHub has a newer one, a clone's runner downloads
it from GitHub and restarts on it before its job, a download the script's SHA-256 doesn't check, so
the pin is only the version it starts from. The script leaves that on, as a runner kept back
(`--disableupdate`) gets no jobs from GitHub once it is 30 days behind a release; but the golden VM
keeps the pinned one, so until the pin is raised (and the script run again) every job pays for that
download first. A newer runner's own programs (its Node.js) get no grants of their own; the jobs'
`/bin/bash`, the LaunchAgent's program, has them.

**The switch** is the repository's variable `HUDKATA_MAC_RUNNER`: `self-hosted` sends the jobs to
the clones, and anything else, or none, to GitHub's `macos-26` (`.github/workflows/ci.yml`; GitHub
has no fallback of its own). The script sets it once the loop's first runner is online, and `--stop`
or `--remove` deletes it. **The watchdog**, a LaunchAgent of yours,
`com.mojokata.hudkata.mac-runner.watchdog`, keeps it in step with the loop: every minute, and on
waking, it deletes the variable while the loop isn't running or hasn't seen its runner online on
GitHub in 10 minutes (more than a clone's start takes), and sets it again once both are (its log,
`~/.hudkata-mac-runner/watchdog.log`), so a loop that's stuck sends the jobs back to GitHub's Macs
within minutes rather than leaving them to wait a day. Set by hand, the watchdog puts it back: turn
it off with `--stop`. A job that went to the clones before the watchdog saw the loop stuck waits for
a runner (GitHub fails it after a day), and so does one started while the Mac sleeps, as the
watchdog doesn't run then: cancel it, and on a pull request the gate lets the other Mac's pass
stand, unless the pull request changes Mac code while the switch is still on, when it waits for
Apple silicon's pass: run it again once the Mac is back (`scripts/ci_gate.py`; testing.md, "CI").

**What it costs the Mac:** each job's cold start, a minute or two before its first step: the clone
(seconds, as APFS copies on write), macOS booting and logging in, the runner registering, and the
runner's update when the pin is behind; the job then installs the toolchain and restores its cache
from GitHub as on GitHub's own runners. 4 CPUs and 8 GB of memory while a clone runs
(`HUDKATA_VM_CPUS`, `HUDKATA_VM_MEMORY` in MB), busy only during a job. Disk: the golden VM, a
100 GB disk (`HUDKATA_VM_DISK`) filled only as far as macOS and its tools fill it, plus one clone at
a time, which takes only what its job writes (its toolchain, its build) and gives it back when it's
deleted, on top of the image Tart keeps in `~/.tart` (about 27 GB to download, more on disk). The
loop keeps the Mac from sleeping when idle (`caffeinate -i`; its display still sleeps;
`HUDKATA_VM_AWAKE=0` lets the Mac sleep, and the jobs wait for it). A laptop's closed lid still
sleeps it: `--stop` first, or the job running then is likely lost and the ones started meanwhile
wait for it to wake. The size variables apply when the script runs; the disk only grows.

**The network:** each clone, and the golden VM while it's set up, runs on Tart's
[Softnet](https://github.com/openai/softnet), a packet filter between the VM and the Mac's network
that by default lets the VM send only to globally routable IPv4 addresses and to the Mac's side of
the VM network. Softnet filters by address, not by host name, and the hosts the jobs use (GitHub,
its actions, artifact and cache storage, crates.io, `static.rust-lang.org`, PyPI) are served from
CDNs' and clouds' shared ranges, so the policy can't be cut down to them. It keeps the VM off what
isn't the internet instead: on top of that default, the VM may open no connection to the Mac but
for DNS, which the Mac answers for it, nor to `10/8`, `172.16/12`, `192.168/16`, `169.254/16`,
`100.64/10` (carrier-grade NAT, and Tailscale's addresses), multicast (`224/4`) or any of the
Mac's own addresses, so no job reaches your local network, the Mac's own services or a tailnet;
the Mac's SSH into it stays open. Softnet passes no IPv6 at all. It has to run as root to make the
VM's network: the script installs it once, with your password for `sudo`, root's and set-user-ID in
a folder of root's (`/usr/local/libexec/hudkata-softnet-<version>`), as Tart itself would, and the
loop checks it (its owner, mode and SHA-256) before each clone. Softnet also shortens macOS's DHCP
leases for VMs to 10 minutes, a setting of the Mac's.

**The guards:** the runner is trusted to the owner alone, as `HUDKATA_MAC_TRUSTED` lists him: the
logins `dongryphon` and `donclaudio777`, his agent's account, whose fork his pull requests come from
(one setting: the script's `HUDKATA_MAC_TRUSTED`, space separated, which it writes to the golden
VM's guard and, as a JSON array, to the repository's variable of the same name, which `ci.yml`
reads). The workflow sends a job to the clones only in MojoKata/HudKata: on a push to master, a run
by hand by a listed login, or a pull request by the repository's owner (author association `OWNER`)
or by a listed login from a listed login's repository; an organization's member or a collaborator is
not enough. An admin's approval before a fork's pull request runs is no barrier to count on:
GitHub's default asks it only of a first-time contributor, and this repository's setting
(`scripts/repo-admin.sh`) of anyone outside the organization. As a pull request runs its own copy of
the workflow, the barrier is the runner's own check: its job-started hook, in the golden VM, which
no job can change, fails any job that isn't `ci.yml`'s `unit` or `macos` of this repository under
the same rule. A job runs as the clone's admin, with sudo, but with nothing of yours in it: no
secrets but its own runner's one-job registration and what the workflow gives it, nothing left by
the job before it, and only the network above. The VMs' SSH takes the script's own key alone
(`~/.hudkata-mac-runner/id_ed25519`), its password and keyboard-interactive login turned off once
that key is in, so the image's documented `admin`/`admin` gets no one in over the network.

**Turning it off:** `scripts/mac-runner.sh --stop` (back on with `scripts/mac-runner.sh`), or
`--remove` to take it all away; Tart itself stays if it was yours. The script records the golden VM
it clones (`~/.hudkata-mac-runner/vm`) and configures, resizes, stops or deletes no other, stopping
at a VM of that name it didn't make (`HUDKATA_VM` names another), and deletes only the clones and
runners it made; `--remove` deletes the image from Tart's cache only if that clone pulled it, not
one that was there already. A VM the script made before per-job clones, which ran every job in
turn, is deleted and cloned again from the image the first time the new script sets up, and its one
runner, `hudkata-mac`, deregistered.

### An Intel Mac

Tart can't run a macOS VM on an Intel Mac (Apple's Virtualization framework runs macOS guests only
on Apple silicon), so there the script uses [VMware Fusion](https://www.vmware.com/products/desktop-hypervisor/workstation-and-fusion),
free from Broadcom, which runs macOS 26 (Tahoe) guests only on Intel. Everything but the tool is
the same: the golden VM's setting up over SSH, the just-in-time runner, the guard, the grants, the
loop and the watchdog. It doesn't take any jobs yet. The jobs it would take are the Intel ones
(`macos-26-intel`), with its own switch, `HUDKATA_MAC_RUNNER_INTEL`, and its runners labelled `X64`
and `hudkata-mac-intel`, but `ci.yml` doesn't read either yet. Fusion has no Softnet, so **its clones
are not isolated from the Mac's local network or its own services**. Until a packet filter takes
Softnet's place, setting it up stops once the golden VM is ready, the loop refuses to run a job on
Fusion, and `--status` and `--probe` both say so. The guard would still refuse any job that isn't
from this repository's trusted logins.

What to install first, on the Intel Mac (macOS 26, 64 GB is room for two VMs):

1. VMware Fusion, from Broadcom's support portal (a free Broadcom account), into `/Applications`
   (`HUDKATA_FUSION_APP` names another place). Open it once, and give it the permissions it asks
   for. The script doesn't install it, and stops without it, saying where to get it.
2. Apple's installer for macOS 26: in Terminal, `softwareupdate --list-full-installers` lists them,
   and `softwareupdate --fetch-full-installer --full-installer-version 26.x` (the newest 26 it
   lists) puts *Install macOS Tahoe* in `/Applications` (`HUDKATA_MACOS_INSTALLER` names another).
3. `gh`, logged in as an admin of the repository, as on Apple silicon.

Then run `scripts/mac-runner.sh --probe` in Terminal. There is no pinned Intel image like Cirrus
Labs', so the first time, the script makes the golden VM itself in `~/.hudkata-mac-runner/fusion`:

- **An install image**, made from the installer with `createinstallmedia` (sudo asks for your
  password, and macOS may ask to let Terminal reach a removable volume). It is a little larger than
  the installer, and deleted once the golden VM is ready.
- **A disk**, `HUDKATA_VM_DISK` GB (100 by default), set when it's made: once clones link to the VM
  its disk can't grow.
- **A `.vmx`** for macOS (guest type `darwin25-64`; `HUDKATA_FUSION_GUEST_OS=darwin24-64` if your
  Fusion doesn't know it) of `HUDKATA_VM_CPUS` CPUs (4) and `HUDKATA_VM_MEMORY` MB (16384, so two VMs
  fit in 64 GB). It is on Fusion's NAT, with no shared folders, drag and drop or clipboard.

It then starts the VM in Fusion's window, for what Cirrus Labs' image templates did for Tart. You
do this once, by hand, as the script prints it:

1. At the installer's first screen, open Utilities > Terminal and type `csrutil disable` (SIP off,
   so the grants can be written), then quit Terminal. In Disk Utility, erase the VMware disk as
   APFS, named Macintosh HD, then install macOS Tahoe onto it.
2. In Setup Assistant, create an account with the full name `admin`, the account name `admin` and
   the password `admin`, the image's documented user on Apple silicon too. The script turns SSH by
   password off once its key is in, and logs admin in by itself. Skip the Apple Account, and leave
   FileVault off.
3. In System Settings > General > Sharing, turn Remote Login on.
4. From Fusion's menu, Virtual Machine > Install VMware Tools, and run its installer in the VM
   (it's what tells Fusion the VM's IP). Allow its system software in System Settings > Privacy &
   Security if asked, then restart the VM.

The script waits up to 3 hours for the VM's SSH, then goes on by itself. Stopped, it leaves the VM
running, and picks up from there when run again. Next it sets the VM up over SSH, as on Apple
silicon:

- passwordless sudo for admin
- a check that FileVault is off
- sleep and the screen lock off
- the command line tools, from Apple's software update
- python.org's Python (pinned by its SHA-256, as the macOS Python is too old for the packaging)
- the Intel builds of rustup and GitHub's runner
- the guard, the LaunchAgent and the grants

Then it shuts the VM down from inside, detaches and deletes the install image, takes the snapshot
`hudkata-ready` that each clone links to (`vmrun clone ... linked`: a clone takes only what its job
writes), and records it as ready. A later `--probe` reuses it, and `scripts/mac-runner.sh` sets it
up again.

**What `--probe` reports**, a line for each step, `ok`, `FAIL` with what to do, or `WARN`:

1. The Mac: its chip, macOS, the login session, and Fusion's version and `vmrun`.
2. `gh`: an admin of the repository, by its own login. A FAIL here doesn't stop the probe, which
   changes nothing on GitHub.
3. The golden VM: ready from before, or set up as above.
4. A clone of it, linked to the snapshot: cloned, started headless (`vmrun start ... nogui`), its
   IP from VMware Tools (`vmrun getGuestIPAddress`) and its SSH, each within 5 minutes, by the
   script's key and the golden VM's host key.
5. In the clone: macOS 26 on `x86_64`, SIP off, admin logged in by itself, SSH by key alone, the
   tools the jobs use, GitHub's runner with none registered, the guard, and the runner's
   LaunchAgent in admin's GUI session.
6. The 30 grants in each of TCC's two databases, and the grants as macOS applies them. A one-shot
   LaunchAgent in admin's GUI session runs `/bin/bash`, as the runner's does, and asks for
   Accessibility, Screen Recording and Apple Events to System Events.
7. That the clone reaches GitHub.
8. The network: `WARN`, not isolated, as above.
9. The clone stopped (`vmrun stop ... hard`) and deleted (`vmrun deleteVM`).

It ends with `ok the probe: every step ok`, or a `FAIL` and exit status 1. `--status` shows the
golden VM (and whether it's waiting for you in its window), the network as not isolated, and
`HUDKATA_MAC_RUNNER_INTEL`. `--remove` deletes the golden VM, its clones and the install image, and
leaves Fusion, the installer and the trusted logins (`HUDKATA_MAC_TRUSTED`, the Apple silicon Mac's
to delete). `--stop` and `--remove` touch only the Intel switch, never the Apple silicon Mac's.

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
