#!/bin/sh
# mac-runner.sh [--status | --stop | --remove [--force]]: CI's Apple silicon Mac jobs (`unit` and
# `macos` on macos-26) on a Mac of your own, each in a fresh macOS 26 virtual machine made for it and
# deleted after it, when GitHub's own Apple silicon runners are short (DEVELOP.md, "A Mac of your own
# as CI's Mac runner"). Run it in Terminal on an Apple silicon Mac on macOS 26, logged in (Tart needs
# the login session and its keychain), with gh logged in as an admin of the repository. It needs
# nothing else: macOS's own curl, shasum, ssh and jq, and your password for sudo once (step 2).
#
#     mac-runner.sh            set it up, or again after a change: each step below checks first
#     mac-runner.sh --status   the golden VM, the loop, its clone and runner, and the switch
#     mac-runner.sh --stop     the switch off (the jobs back on GitHub's Macs), then the loop stopped
#                              and its clone deleted
#     mac-runner.sh --remove   the same, then the golden VM and the image (if the script made the one
#                              and pulled the other), Softnet, its key and the script's Tart deleted
#     mac-runner.sh --loop     the loop (step 7: its LaunchAgent runs it)
#     mac-runner.sh --watchdog the watchdog's check, once (step 8: its LaunchAgent runs it)
#
# Setting it up, --stop and --remove each turn the switch (step 8) off first, so no job lands while
# they work, then refuse while a clone's runner is running a job, unless --force, leaving it as it was.
#
# Each job runs in a clone of one prepared VM, the golden VM, made for that job and deleted after it:
# nothing a job does reaches a later one, as the guard (below), the grants and all the rest come
# from the golden VM each time, and no job runs in that.
#
# Setting it up:
#   1. Tart (Cirrus Labs, now OpenAI; Apple's Virtualization framework), the version below: the one
#      on PATH if it is that version, else its release, checked by its SHA-256, in ~/.hudkata-mac-runner.
#   2. Softnet (github.com/openai/softnet), Tart's network isolation (the network, below), the version
#      below, its release checked by its SHA-256, into /usr/local/libexec/hudkata-softnet-<version>:
#      root's and set-user-ID root, as Tart itself sets it, since it makes the VM's network as root
#      before it drops to you. sudo asks for your password for that, once. The loop checks it (its
#      owner, mode and SHA-256) before each clone.
#   3. The golden VM, $HUDKATA_VM, cloned from Cirrus Labs' macOS 26 (Tahoe) base image, pinned by its
#      digest (about 27 GB to download, once): auto-login as admin, passwordless sudo, Homebrew and its
#      tools, and SIP off, as their image templates make it (github.com/cirruslabs/macos-image-templates).
#      Its size is set from the variables below; its disk only ever grows. The script records the VM
#      it clones (~/.hudkata-mac-runner/vm) and configures, resizes, stops or deletes no other: a VM
#      of that name it didn't make stops it. A VM it made before per-job clones, which ran every job in
#      turn, is deleted and cloned again from the image, as those jobs could have left anything in it.
#      --remove deletes the image from Tart's cache only if the script's clone pulled it.
#   4. The golden VM started headless (`tart run --no-graphics`, on Softnet), its IP (`tart ip`), then
#      SSH as the image's documented user, admin (password admin): once with the password, to put a
#      key of the script's own in, then with that key; step 5 then turns off the VM's password and
#      keyboard-interactive SSH login, so the key alone gets in.
#   5. In it: the disk grown to the VM's size; rustup, its release checked by its SHA-256 (a job
#      installs the toolchain rust-toolchain.toml names); GitHub's runner (actions/runner), its
#      release checked by its SHA-256, with no runner registered (each clone gets its own, step 7);
#      a LaunchAgent in admin's GUI session that, at login, waits for a just-in-time configuration
#      and starts the runner with it, for one job; a job-started hook (the guard, below); and the
#      grants the end-to-end tests need, written to the system's and admin's TCC databases as Cirrus
#      Labs' and GitHub's images write theirs (SIP being off): Accessibility, Screen Recording and
#      posting events for /bin/bash, the runner's own programs and osascript, and Apple Events from
#      them to System Events, Finder and TextEdit.
#   6. The golden VM shut down from inside (so what step 5 wrote is on its disk) and recorded as
#      ready, which the loop waits for: it runs only while this sets it up, so it and a clone never
#      run at once (macOS lets a Mac run two macOS VMs at a time, and Tart counts only running ones).
#   7. The loop, a LaunchAgent of yours, com.mojokata.hudkata.mac-runner, a copy of this script in
#      ~/.hudkata-mac-runner run from your login on and again whenever it stops, over and over:
#      a. `tart clone` of the golden VM to a throwaway name, $HUDKATA_VM-job-<time>;
#      b. the clone started headless, on Softnet (the network, below);
#      c. its IP and its SSH (by the golden VM's host key), each within 5 minutes, else it didn't boot;
#      d. a just-in-time runner for one job from GitHub (REST, "Create configuration for a just-in-time
#         runner for a repository": named as the clone, labelled self-hosted, macOS, ARM64 and
#         hudkata-mac, in the default group), its configuration put in the clone over SSH, where the
#         LaunchAgent of step 5 starts the runner with it in admin's GUI session;
#      e. waiting for that runner's one job, which GitHub deregisters it after; it ends too when the
#         runner is online with no job for $HUDKATA_JIT_IDLE minutes (60: a fresh clone then), its
#         job passes $HUDKATA_JOB_LIMIT minutes (60), it never comes online within 10 minutes, or it
#         goes offline for 5 (the Mac slept, say, and GitHub gave up on the job);
#      f. the runner deleted on GitHub if it's still there, so no job lands on it, then the clone
#         stopped and deleted, and again from a. A failure waits a minute more each time, up to 10.
#      The Mac is kept from sleeping when idle while the loop runs (caffeinate -i; HUDKATA_VM_AWAKE=0
#      not; a closed laptop lid still sleeps it). Its log is ~/.hudkata-mac-runner/loop.log, and the
#      clones' Tart's clone.log.
#   8. The watchdog, a LaunchAgent of yours, com.mojokata.hudkata.mac-runner.watchdog: every minute
#      (and on waking), the copy of this script deletes the repository's variable HUDKATA_MAC_RUNNER
#      while the loop isn't running or hasn't seen its runner online on GitHub in 10 minutes, so the
#      jobs go to GitHub's Macs rather than wait a day for it, and sets it to `self-hosted` again once
#      both are, which sends the Apple silicon Mac jobs to the clones (.github/workflows/ci.yml); its
#      log is ~/.hudkata-mac-runner/watchdog.log. --stop and --remove stop it first; it can't run
#      while the Mac sleeps, so a job started then waits for the Mac to wake.
#
# The network: each clone, and the golden VM while it's set up, runs on Softnet, a packet filter
# between the VM and the Mac's network that, by default, lets the VM send only to globally routable
# IPv4 addresses and to the Mac's side of the VM network (Tart's `tart run --help`, Softnet's
# README). Softnet filters by address, not by host name, so the policy can't be cut down to the hosts
# the jobs use (GitHub, its actions, artifact and cache storage, crates.io, static.rust-lang.org,
# PyPI), which are served from CDNs' and clouds' shared ranges. It keeps the VM off what isn't the
# internet instead: on top of that default, the VM may open no connection to the Mac but for DNS,
# which the Mac answers for it, nor to 10/8, 172.16/12, 192.168/16, 169.254/16, 100.64/10 (carrier-
# grade NAT, and Tailscale's addresses), multicast (224/4) or any of the Mac's own addresses; the
# Mac's SSH into it stays open. Softnet passes no IPv6 at all.
#
# The guard: the runner runs a job only from ci.yml's `unit` and `macos` jobs of $REPO, on a push to
# master, a run by hand by one of the trusted logins below, or a pull request by the repository's
# owner (author association OWNER) or by a trusted login from a trusted login's repository (the
# owner's pull requests come from the fork donclaudio777/HudKata, his agent's); any other fails at
# its start. It lives in the golden VM, so neither a pull request nor a job can change it. The same
# list goes to the repository's variable HUDKATA_MAC_TRUSTED, by which ci.yml chooses the runner.
#
# A failed download stops it, naming the host that refused it.
set -eu

# --- what it pins and makes ---------------------------------------------------------------------
REPO=MojoKata/HudKata
TART_VERSION=2.43.0
TART_URL=https://github.com/openai/tart/releases/download/$TART_VERSION/tart.tar.gz
TART_SHA256=5816bc7d7c292bea1255a0f6a394d3765b07fe776ed899cf8e8de4459a2c1411
# Softnet, the release current when that Tart was (Nov 17, 2026), and its program in the archive
SOFTNET_VERSION=0.26.0
SOFTNET_URL=https://github.com/openai/softnet/releases/download/$SOFTNET_VERSION/softnet.tar.gz
SOFTNET_SHA256=8469759f9cdfaaba52a150b629877985129308461702bc074c3ad7727837db82
SOFTNET_BIN_SHA256=2ea5572268f814317bc3944d1352032f1f4dafe00bfe453eefc64e9dc32627a3
SOFTNET_DIR=/usr/local/libexec/hudkata-softnet-$SOFTNET_VERSION
SOFTNET=$SOFTNET_DIR/softnet
# ghcr.io/cirruslabs/macos-tahoe-base:latest as it was on Dec 22, 2026 (built Dec 5)
IMAGE=ghcr.io/cirruslabs/macos-tahoe-base@sha256:f747a1980f560701c3f91ea5559371df4d12d2ff78a4b0bf34ba2d48135bb51a
# The runner's version as installed: it updates itself from GitHub past this (DEVELOP.md)
RUNNER_VERSION=2.339.1
RUNNER_SHA256=7858ee3f0b31047857e4d2a5ab1858ac57dc585152033cc3c806434376826962
RUSTUP_VERSION=1.29.4
RUSTUP_SHA256=217d1f3386b158fa54c14e234bf59b060abfb955d511e2603e94ace0467796f8
# The VM's size: CPUs, memory in MB, disk in GB, display in points
CPUS=${HUDKATA_VM_CPUS:-4}
MEMORY=${HUDKATA_VM_MEMORY:-8192}
DISK=${HUDKATA_VM_DISK:-100}
DISPLAY_SIZE=${HUDKATA_VM_DISPLAY:-1920x1080}
# 1 (the default): keep the Mac from sleeping when idle while the loop runs (caffeinate -i), as a
# sleeping Mac takes no job; its display still sleeps, and a closed laptop lid still sleeps the Mac.
# 0: let it sleep
AWAKE=${HUDKATA_VM_AWAKE:-1}
VM=${HUDKATA_VM:-hudkata-mac}
# The loop's limits, in minutes: a clone's runner online with no job, and its job
IDLE=${HUDKATA_JIT_IDLE:-60}
JOB_LIMIT=${HUDKATA_JOB_LIMIT:-60}
# The logins trusted with the runner (the guard, above): the owner and his agent's account, which
# owns the fork his pull requests come from. The one list, for the VM's guard and for ci.yml (the
# repository's variable of the same name)
TRUSTED=$(printf '%s' "${HUDKATA_MAC_TRUSTED:-dongryphon donclaudio777}" | tr '[:upper:]' '[:lower:]')
TRUSTED_VAR=HUDKATA_MAC_TRUSTED
# The one runner the script registered before per-job clones: setup and --remove deregister it
OLD_RUNNER=hudkata-mac
LABEL=hudkata-mac
# Each clone's runner's labels: the ones config.sh gives a Mac's runner, and ci.yml's
LABELS="self-hosted macOS ARM64 $LABEL"
RUNNER_GROUP=1 # the repository's Default group
SWITCH=HUDKATA_MAC_RUNNER
STATE=$HOME/.hudkata-mac-runner
AGENT=com.mojokata.hudkata.mac-runner
AGENT_PLIST=$HOME/Library/LaunchAgents/$AGENT.plist
WATCHDOG=$AGENT.watchdog
WATCHDOG_PLIST=$HOME/Library/LaunchAgents/$WATCHDOG.plist
# The network (above), as Softnet's rules (its `softnet --help`): what the VM may and may not reach
NET_ALLOW='in proto tcp @host port 22,out proto udp @host port 53,out proto tcp @host port 53'
NET_BLOCK='out @host,out 10.0.0.0/8,out 172.16.0.0/12,out 192.168.0.0/16,out 169.254.0.0/16,out 100.64.0.0/10,out 224.0.0.0/4'
# ------------------------------------------------------------------------------------------------

say() { echo "mac-runner.sh: $*" >&2; }
die() { say "$*"; exit 1; }
usage() { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
now() { date +%s; }
log() { say "$(date '+%F %T'): $*"; }

case $TRUSTED in
    *[!a-z0-9\ -]* | '' | ' ') die "HUDKATA_MAC_TRUSTED: GitHub logins, space separated, not '$TRUSTED'" ;;
esac
case $IDLE$JOB_LIMIT in
    *[!0-9]*) die "HUDKATA_JIT_IDLE, HUDKATA_JOB_LIMIT: minutes, not '$IDLE' and '$JOB_LIMIT'" ;;
esac

ACTION=setup FORCE=
for arg in "$@"; do
    case $arg in
        --status) ACTION=status ;;
        --stop) ACTION=stop ;;
        --remove) ACTION=remove ;;
        --loop) ACTION=loop ;;
        --watchdog) ACTION=watchdog ;;
        --force) FORCE=1 ;;
        *) usage ;;
    esac
done

# fetch URL FILE SHA256: URL to FILE, failing on its HTTP status, naming the host that refused it,
# and checked by its SHA-256. (The VM's provisioning, below, has its own copy.)
fetch() {
    if ! got=$(curl -fsSL --retry 3 --connect-timeout 20 -w '%{url_effective}' -o "$2" "$1"); then
        host=$(printf '%s\n' "${got:-$1}" | sed -n 's|^[a-z]*://\([^/:]*\).*|\1|p')
        die "the download of $1 failed at $host (curl, above)"
    fi
    sum=$(shasum -a 256 "$2" | cut -d' ' -f1)
    [ "$sum" = "$3" ] || die "$1: SHA-256 $sum, not the pinned $3"
}

on_this_mac() {
    [ "$(uname -s)/$(uname -m)" = Darwin/arm64 ] || die "this runs on an Apple silicon Mac"
    v=$(sw_vers -productVersion)
    [ "${v%%.*}" -ge 26 ] || die "macOS $v: a macOS 26 VM needs macOS 26 or later on the Mac"
    command -v gh >/dev/null || die "gh isn't installed (https://cli.github.com)"
    [ "$(gh api "repos/$REPO" --jq .permissions.admin)" = true ] ||
        die "gh isn't logged in as an admin of $REPO (gh auth login)"
    launchctl print "gui/$(id -u)" >/dev/null 2>&1 ||
        die "no login session: run it in Terminal on the Mac, logged in, not over SSH"
    # the loop and the watchdog read gh's stored login, not a GH_TOKEN of this shell's
    [ "$(env -i HOME="$HOME" PATH="$PATH" GH_CONFIG_DIR="${GH_CONFIG_DIR:-}" \
        gh api "repos/$REPO" --jq .permissions.admin 2>/dev/null)" = true ] ||
        die "gh works here only by this shell's environment (GH_TOKEN?): the loop needs gh's own login (gh auth login)"
}

# Tart, the pinned version: the one on PATH, or the script's own copy
tart_path() {
    if command -v tart >/dev/null && [ "$(tart --version 2>/dev/null)" = "$TART_VERSION" ]; then
        command -v tart
    else
        echo "$STATE/tart-$TART_VERSION/tart.app/Contents/MacOS/tart"
    fi
}
TART=$(tart_path)

install_tart() {
    [ -x "$TART" ] && return
    say "Tart $TART_VERSION, into $STATE/tart-$TART_VERSION"
    mkdir -p "$STATE/tart-$TART_VERSION"
    fetch "$TART_URL" "$STATE/tart.tar.gz" "$TART_SHA256"
    tar -xzf "$STATE/tart.tar.gz" -C "$STATE/tart-$TART_VERSION"
    rm -f "$STATE/tart.tar.gz"
    [ "$("$TART" --version)" = "$TART_VERSION" ] || die "$TART isn't Tart $TART_VERSION"
}

# Softnet as step 2 installs it: the pinned program, root's, set-user-ID, in a folder of root's
softnet_ok() {
    [ -f "$SOFTNET" ] && [ "$(stat -f '%u %Mp%Lp' "$SOFTNET")" = "0 4755" ] &&
        [ "$(stat -f '%u' "$SOFTNET_DIR")" = 0 ] &&
        [ "$(shasum -a 256 "$SOFTNET" | cut -d' ' -f1)" = "$SOFTNET_BIN_SHA256" ]
}

install_softnet() {
    softnet_ok && return
    say "Softnet $SOFTNET_VERSION, into $SOFTNET_DIR, root's and set-user-ID (it makes the VMs' network as root, then drops to you): sudo asks for your password"
    mkdir -p "$STATE"
    rm -rf "$STATE/softnet.x"
    mkdir "$STATE/softnet.x"
    fetch "$SOFTNET_URL" "$STATE/softnet.tar.gz" "$SOFTNET_SHA256"
    tar -xzf "$STATE/softnet.tar.gz" -C "$STATE/softnet.x" softnet
    sum=$(shasum -a 256 "$STATE/softnet.x/softnet" | cut -d' ' -f1)
    [ "$sum" = "$SOFTNET_BIN_SHA256" ] || die "softnet in $SOFTNET_URL: SHA-256 $sum, not the pinned $SOFTNET_BIN_SHA256"
    sudo install -d -o root -g wheel -m 755 "$SOFTNET_DIR"
    sudo install -o root -g wheel -m 4755 "$STATE/softnet.x/softnet" "$SOFTNET"
    rm -rf "$STATE/softnet.x" "$STATE/softnet.tar.gz"
    echo "$SOFTNET_DIR" > "$STATE/softnet"
    softnet_ok || die "$SOFTNET isn't root's, set-user-ID and the pinned one after its install"
}

# What the VM may not reach (the network, above): the rules, and the Mac's own addresses
net_block() {
    printf '%s' "$NET_BLOCK"
    ifconfig | awk '$1 == "inet" && $2 !~ /^127\./ { printf ",out %s/32", $2 }'
}

# tart run NAME, headless, on Softnet (Tart finds it on PATH), in place of the shell it's run in
# (run in the background, $! is tart's own PID). `tart stop` stops it (SIGINT, a hard stop)
tart_run() {
    PATH=$SOFTNET_DIR:$PATH exec "$TART" run --no-graphics \
        --net-softnet-allow="$NET_ALLOW" --net-softnet-block="$(net_block)" "$1"
}

vm_exists() { [ -x "$TART" ] && "$TART" get "$1" >/dev/null 2>&1; }
vm_running() { vm_exists "$1" && [ "$("$TART" get "$1" --format json | jq -r .Running)" = true ]; }

# ip_wait NAME SECONDS [PID]: the VM's IP, within SECONDS while tart's PID runs
ip_wait() {
    deadline=$(($(now) + $2))
    until ip=$("$TART" ip "$1" 2>/dev/null); do
        [ "$(now)" -lt "$deadline" ] || return 1
        if [ -n "${3:-}" ] && ! kill -0 "$3" 2>/dev/null; then return 1; fi
        nap 5
    done
    echo "$ip"
}

# A sleep that a signal ends, so the loop's trap runs at once
NAP=
nap() {
    sleep "$1" &
    NAP=$!
    wait "$NAP" || true
    NAP=
}

# The golden VM this script made, recorded in its state folder as it clones it: it configures,
# resizes, stops and deletes no other, as a VM of the same name may be someone else's. GOLDEN records
# one made for per-job clones, which no job ran in; READY, that its setup finished and it shut down
# cleanly, so the loop clones it.
OWNED=$STATE/vm
GOLDEN=$STATE/golden
READY=$STATE/ready
ours() { [ -f "$OWNED" ] && [ "$(cat "$OWNED")" = "$VM" ]; }
golden_made() { ours && [ "$(cat "$GOLDEN" 2>/dev/null)" = "$VM" ]; }
golden_ok() { golden_made && [ "$(cat "$READY" 2>/dev/null)" = "$VM" ]; }
same_vm() {
    if [ -f "$OWNED" ] && ! ours; then
        die "this script's VM is $(cat "$OWNED"), not $VM: run it with HUDKATA_VM=$(cat "$OWNED")"
    fi
}
claim() {
    same_vm
    vm_exists "$VM" && ! ours || return 0
    # made by this script before it kept the record: its LaunchAgent runs it, and its key reached it
    if [ -f "$KEY" ] && [ -f "$STATE/known_hosts" ] && [ -f "$AGENT_PLIST" ] &&
        grep -qF "<string>$VM</string>" "$AGENT_PLIST"; then
        echo "$VM" > "$OWNED"
        return
    fi
    die "a VM $VM is there that this script didn't make, which it won't configure: set HUDKATA_VM to another name"
}

# The switch's value, or nothing
switch() { if v=$(gh api "repos/$REPO/actions/variables/$SWITCH" --jq .value 2>/dev/null); then echo "$v"; fi; }
# The same, failing when GitHub doesn't answer
switch_strict() {
    if out=$(gh api "repos/$REPO/actions/variables/$SWITCH" --jq .value 2>&1); then
        echo "$out"
    else
        case $out in *"HTTP 404"*) ;; *) return 1 ;; esac
    fi
}

switch_off() {
    if [ -n "$(switch)" ]; then
        gh api -X DELETE "repos/$REPO/actions/variables/$SWITCH"
        say "$SWITCH deleted: the Apple silicon Mac jobs run on GitHub's macos-26 again"
    fi
}

# The trusted logins as ci.yml reads them, a JSON array
trusted_json() {
    # shellcheck disable=SC2086 # its words
    printf '%s\n' $TRUSTED | jq -R . | jq -sc .
}

# The switch on, and the trusted logins beside it
switch_on() {
    gh variable set "$TRUSTED_VAR" -R "$REPO" --body "$(trusted_json)"
    gh variable set "$SWITCH" -R "$REPO" --body self-hosted
}

# A runner by its ID as GitHub sees it, "STATUS BUSY", or "gone"; fails when GitHub doesn't answer
runner_state() {
    if out=$(gh api "repos/$REPO/actions/runners/$1" --jq '"\(.status) \(.busy)"' 2>&1); then
        echo "$out"
    else
        case $out in *"HTTP 404"*) echo gone ;; *) return 1 ;; esac
    fi
}

# The just-in-time runners the loop got from GitHub, an ID a line, each deleted with its clone (one
# GitHub didn't delete stays, to be tried again)
RUNNERS=$STATE/runners
runners_forget() {
    [ -s "$RUNNERS" ] || { rm -f "$RUNNERS"; return 0; }
    left=
    ids=$(cat "$RUNNERS")
    for id in $ids; do
        if ! out=$(gh api -X DELETE "repos/$REPO/actions/runners/$id" 2>&1); then
            case $out in
                *"HTTP 404"*) ;;
                *) left="$left $id"; say "the runner $id isn't deleted on GitHub, tried again later: $out" ;;
            esac
        fi
    done
    # shellcheck disable=SC2086 # its words
    if [ -n "$left" ]; then printf '%s\n' $left > "$RUNNERS"; else rm -f "$RUNNERS"; fi
}

# The runner the script registered before per-job clones, "ID BUSY", or nothing
old_runner() {
    gh api --paginate "repos/$REPO/actions/runners" \
        --jq ".runners[] | select(.name == \"$OLD_RUNNER\") | \"\(.id) \(.busy)\""
}
old_runner_off() {
    r=$(old_runner)
    [ -n "$r" ] || return 0
    gh api -X DELETE "repos/$REPO/actions/runners/${r%% *}"
    say "the runner $OLD_RUNNER, from before per-job clones, is deregistered"
}

# Whether a runner of the script's is running a job
busy() {
    ids=$(cat "$RUNNERS" 2>/dev/null || true)
    for id in $ids; do
        case $(runner_state "$id" 2>/dev/null) in *" true") return 0 ;; esac
    done
    case $(old_runner) in *" true") return 0 ;; esac
    return 1
}

# The jobs held off the runner while this changes it: the watchdog stopped and the switch off first,
# so no job lands between the busy check and what stops the loop (which follows at once). If a
# runner is running a job (and no --force), it's left as it was (the watchdog, or a switch set by
# hand) and this stops; a setup that fails after it leaves the switch off, the jobs on GitHub's Macs.
hold() {
    if watchdog_loaded; then held=watchdog; else held=$(switch); fi
    watchdog_off
    switch_off
    if busy; then
        [ -n "$FORCE" ] && return
        case $held in
            watchdog) launchctl bootstrap "gui/$(id -u)" "$WATCHDOG_PLIST" ;;
            self-hosted) switch_on ;;
        esac
        die "a runner of this script's is running a job (its run fails if it stops): again once it's done, or with --force"
    fi
}

# --- the loop (step 7) --------------------------------------------------------------------------
CLONE=$STATE/clone       # the clone the loop made, by name, until it's deleted
HEALTHY=$STATE/healthy   # touched whenever the loop sees its runner online on GitHub
PHASE=$STATE/phase       # what the loop is doing, for --status
LOOP_PID=$STATE/loop.pid
TART_PID=

phase() { echo "$(date '+%F %T') $*" > "$PHASE"; log "$*"; }
fresh() { [ -f "$1" ] && [ $(($(now) - $(stat -f %m "$1"))) -lt "$2" ]; }

# The clone gone, its runner first, so no job lands on a runner whose VM is going. Only the VM
# recorded, of the clones' names, is deleted; until it is, its record stays and no clone is made.
clone_down() {
    runners_forget
    [ -f "$CLONE" ] || return 0
    name=$(cat "$CLONE")
    case $name in "$VM"-job-*) ;; *) rm -f "$CLONE"; return 0 ;; esac
    if vm_running "$name"; then "$TART" stop --timeout 30 "$name" || true; fi
    if [ -n "$TART_PID" ]; then
        deadline=$(($(now) + 30))
        while kill -0 "$TART_PID" 2>/dev/null; do
            if [ "$(now)" -ge "$deadline" ]; then kill -KILL "$TART_PID" 2>/dev/null || true; break; fi
            sleep 1
        done
        wait "$TART_PID" 2>/dev/null || true
    fi
    TART_PID=
    if vm_exists "$name"; then
        "$TART" delete "$name" || { say "tart delete $name failed (above)"; return 1; }
    fi
    rm -f "$CLONE"
}

# SSH into the VM at IP within SECONDS
ssh_up() {
    deadline=$(($(now) + $1))
    until nc -z -G 5 "$IP" 22 2>/dev/null && vm_ssh true < /dev/null 2>/dev/null; do
        [ "$(now)" -lt "$deadline" ] || return 1
        if [ -n "$TART_PID" ] && ! kill -0 "$TART_PID" 2>/dev/null; then return 1; fi
        nap 5
    done
}

# One clone, for one job (step 7, a to e): fails when it didn't get as far as a runner online
one_job() {
    name=$VM-job-$(date +%Y%m%d-%H%M%S)
    echo "$name" > "$CLONE"
    phase "$name: cloned from $VM"
    # set, even empty, it keeps tart from pruning other images and VMs for room
    TART_NO_AUTO_PRUNE='' "$TART" clone "$VM" "$name" || { log "$name: tart clone failed (above)"; return 1; }
    tart_run "$name" >> "$STATE/clone.log" 2>&1 &
    TART_PID=$!
    phase "$name: booting"
    IP=$(ip_wait "$name" 300 "$TART_PID") || { log "$name: no IP within 5 minutes: it didn't boot ($STATE/clone.log)"; return 1; }
    ssh_up 300 || { log "$name: no SSH at $IP within 5 minutes: it didn't boot"; return 1; }
    set --
    for l in $LABELS; do set -- "$@" -f "labels[]=$l"; done
    jit=$(gh api -X POST "repos/$REPO/actions/runners/generate-jitconfig" -f name="$name" \
        -F runner_group_id="$RUNNER_GROUP" -f work_folder=_work "$@" \
        --jq '"\(.runner.id) \(.encoded_jit_config)"') ||
        { log "$name: GitHub gave no just-in-time runner (gh, above)"; return 1; }
    id=${jit%% *}
    echo "$id" >> "$RUNNERS"
    # its configuration, the runner's credentials for this one job, to admin alone
    # shellcheck disable=SC2016 # expanded in the VM
    printf '%s' "${jit#* }" | vm_ssh 'umask 077; cat > "$HOME/.hudkata-jitconfig.new" &&
            mv "$HOME/.hudkata-jitconfig.new" "$HOME/.hudkata-jitconfig"' ||
        { jit=; log "$name: its runner's configuration didn't reach it"; return 1; }
    jit=
    phase "$name: runner $id, waiting for a job"
    start=$(now) seen='' job='' off=''
    while :; do
        if ! kill -0 "$TART_PID" 2>/dev/null; then
            log "$name: the VM stopped ($STATE/clone.log)"
            [ -n "$seen" ]; return
        fi
        if s=$(runner_state "$id"); then
            case $s in
                gone)
                    if [ -z "$seen" ]; then log "$name: its runner is gone from GitHub before it came online"; return 1; fi
                    log "$name: GitHub deregistered its runner: its job is done"
                    return 0 ;;
                "online true")
                    seen=1 off=
                    touch "$HEALTHY"
                    if [ -z "$job" ]; then job=$(now); phase "$name: runner $id running a job"; fi ;;
                "online false") seen=1 off=; touch "$HEALTHY" ;;
                *) if [ -n "$seen" ] && [ -z "$off" ]; then off=$(now); fi ;;
            esac
        fi
        # shellcheck disable=SC2016 # expanded in the VM
        if vm_ssh 'test -f "$HOME/.hudkata-jit-done"' < /dev/null 2>/dev/null; then
            log "$name: its runner exited"
            return 0
        fi
        t=$(now)
        if [ -z "$seen" ] && [ $((t - start)) -ge 600 ]; then
            log "$name: its runner didn't come online within 10 minutes (in it: ~/hudkata-runner/_diag)"
            return 1
        elif [ -n "$off" ] && [ $((t - off)) -ge 300 ]; then
            log "$name: its runner has been offline for 5 minutes (the Mac slept?)"
            return 0
        elif [ -z "$job" ] && [ $((t - start)) -ge $((IDLE * 60)) ]; then
            log "$name: no job within $IDLE minutes: a fresh clone"
            return 0
        elif [ -n "$job" ] && [ $((t - job)) -ge $((JOB_LIMIT * 60)) ]; then
            log "$name: its job ran past $JOB_LIMIT minutes"
            return 0
        fi
        nap 20
    done
}

loop() {
    echo $$ > "$LOOP_PID"
    if [ "$AWAKE" = 1 ]; then caffeinate -i -w $$ & fi
    # launchd's SIGTERM (--stop, setup, a logout): the clone gone, then out
    trap 'trap - TERM INT HUP; if [ -n "$NAP" ]; then kill "$NAP" 2>/dev/null || true; fi
        log "stopping"; clone_down || true; rm -f "$LOOP_PID"; exit 0' TERM INT HUP
    SSH_STRICT=yes # a clone has the golden VM's host key
    fails=0
    while :; do
        for f in "$STATE/loop.log" "$STATE/clone.log"; do
            if [ -f "$f" ] && [ "$(wc -c < "$f")" -gt 1000000 ]; then : > "$f"; fi
        done
        if ! clone_down; then
            fails=$((fails + 1))
        elif ! vm_exists "$VM" || ! golden_ok; then
            log "no golden VM $VM of this script's, set up: mac-runner.sh sets it up"
            nap 300; continue
        elif vm_running "$VM"; then
            log "the golden VM is running (mac-runner.sh setting it up?): no clone beside it"
            nap 30; continue
        elif ! softnet_ok; then
            log "$SOFTNET isn't the pinned Softnet, root's and set-user-ID: mac-runner.sh installs it"
            nap 300; continue
        elif one_job; then
            fails=0
            clone_down || fails=1
        else
            fails=$((fails + 1))
            clone_down || true
        fi
        if [ "$fails" -gt 0 ]; then
            w=$((fails * 60))
            [ "$w" -le 600 ] || w=600
            log "again in $w seconds"
            nap "$w"
        fi
    done
}

# The script's copy, which the loop and the watchdog run, so they don't hang on a checkout that
# moves or changes branch; they read gh's stored login (on_this_mac checks it)
script_copy() {
    mkdir -p "$STATE"
    cp "$0" "$STATE/mac-runner.sh.new" && mv "$STATE/mac-runner.sh.new" "$STATE/mac-runner.sh"
}
xml() { printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'; }
# A LaunchAgent's plist: LABEL, ACTION and what follows ProgramArguments
agent_plist() {
    cat <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>$1</string>
    <key>ProgramArguments</key>
    <array><string>/bin/sh</string><string>$STATE/mac-runner.sh</string><string>$2</string></array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>PATH</key><string>$(xml "$PATH")</string>
        <key>HUDKATA_VM</key><string>$VM</string>
        <key>HUDKATA_MAC_TRUSTED</key><string>$TRUSTED</string>
        <key>HUDKATA_VM_AWAKE</key><string>$(xml "$AWAKE")</string>
        <key>HUDKATA_JIT_IDLE</key><string>$IDLE</string>
        <key>HUDKATA_JOB_LIMIT</key><string>$JOB_LIMIT</string>
        <key>GH_CONFIG_DIR</key><string>$(xml "${GH_CONFIG_DIR:-}")</string>
    </dict>
$3
    <key>RunAtLoad</key><true/>
    <key>StandardOutPath</key><string>$STATE/$4</string>
    <key>StandardErrorPath</key><string>$STATE/$4</string>
</dict>
</plist>
EOF
}

loop_loaded() { launchctl print "gui/$(id -u)/$AGENT" >/dev/null 2>&1; }
loop_running() { launchctl print "gui/$(id -u)/$AGENT" 2>/dev/null | grep -q '^[[:space:]]*pid = '; }

# The loop's LaunchAgent: started again whenever it exits (KeepAlive); launchd's SIGTERM has it
# delete its clone, within ExitTimeOut. tart stays in the agent's process group (no `set -m`), so if
# launchd kills the shell (SIGKILL, past ExitTimeOut) it kills tart and caffeinate with it rather
# than leave them running unseen, and the next start deletes the clone.
loop_on() {
    script_copy
    mkdir -p "$(dirname "$AGENT_PLIST")"
    agent_plist "$AGENT" --loop '    <key>KeepAlive</key><true/>
    <key>ExitTimeOut</key><integer>150</integer>
    <key>ProcessType</key><string>Interactive</string>' loop.log > "$AGENT_PLIST"
    launchctl bootstrap "gui/$(id -u)" "$AGENT_PLIST"
}

# The loop stopped, and anything it left: its clone, its runner. (The LaunchAgent of the same name
# before per-job clones ran the one VM: its shell stops tart as launchd stops it.)
loop_off() {
    if loop_loaded; then launchctl bootout "gui/$(id -u)/$AGENT" || true; fi
    deadline=$(($(now) + 180))
    while loop_running || { [ -f "$LOOP_PID" ] && kill -0 "$(cat "$LOOP_PID")" 2>/dev/null; }; do
        [ "$(now)" -lt "$deadline" ] || die "the loop hasn't stopped after 3 minutes"
        sleep 3
    done
    rm -f "$LOOP_PID"
    clone_down || die "the loop's clone couldn't be deleted (above)"
    if ours && vm_running "$VM"; then
        "$TART" stop --timeout 60 "$VM" || true
    fi
}

# The watchdog (step 8)
watchdog_loaded() { launchctl print "gui/$(id -u)/$WATCHDOG" >/dev/null 2>&1; }
watchdog_off() {
    if watchdog_loaded; then launchctl bootout "gui/$(id -u)/$WATCHDOG" || true; fi
}
watchdog_on() {
    script_copy
    mkdir -p "$(dirname "$WATCHDOG_PLIST")"
    agent_plist "$WATCHDOG" --watchdog '    <key>StartInterval</key><integer>60</integer>
    <key>ProcessType</key><string>Background</string>' watchdog.log > "$WATCHDOG_PLIST"
    watchdog_off
    launchctl bootstrap "gui/$(id -u)" "$WATCHDOG_PLIST"
}

# The watchdog's check: the switch on while the loop runs and has seen its runner online in the
# last 10 minutes (more than a clone's start takes), else off; when GitHub doesn't answer, nothing
# changes
watchdog() {
    wlog=$STATE/watchdog.log
    if [ -f "$wlog" ] && [ "$(wc -c < "$wlog")" -gt 1000000 ]; then : > "$wlog"; fi
    v=$(switch_strict) || { log "GitHub didn't answer (gh)"; return 0; }
    if loop_running && fresh "$HEALTHY" 600; then
        if [ "$v" != self-hosted ]; then
            switch_on
            log "the loop runs and its runner is online: $SWITCH is self-hosted"
        fi
    elif [ -n "$v" ]; then
        log "the loop $(loop_running && echo "runs, its runner not online in 10 minutes" || echo "isn't running")"
        switch_off
    fi
}

# --- the golden VM (steps 3 to 6) ---------------------------------------------------------------
KEY=$STATE/id_ed25519
SSH_STRICT=accept-new
# SSH as admin by the script's key; the host key is known by the golden VM's name, which its clones share
vm_ssh() {
    ssh -F /dev/null -i "$KEY" -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=10 \
        -o ServerAliveInterval=30 -o UserKnownHostsFile="$STATE/known_hosts" -o HostKeyAlias="$VM" \
        -o StrictHostKeyChecking="$SSH_STRICT" "admin@$IP" "$@"
}

# SSH as admin: the script's own key, put in once with the image's password, which the VM's sshd
# then refuses (the provisioning, below)
vm_reach() {
    [ -f "$KEY" ] || ssh-keygen -q -t ed25519 -N '' -C "mac-runner.sh" -f "$KEY"
    deadline=$(($(now) + 300))
    until nc -z -G 5 "$IP" 22 2>/dev/null; do
        [ "$(now)" -lt "$deadline" ] || die "no SSH at admin@$IP after 5 minutes"
        sleep 5
    done
    vm_ssh true 2>/dev/null && return
    askpass=$STATE/askpass
    printf '#!/bin/sh\necho admin\n' > "$askpass"
    chmod 700 "$askpass"
    SSH_ASKPASS=$askpass SSH_ASKPASS_REQUIRE=force DISPLAY=none \
        ssh -F /dev/null -o PubkeyAuthentication=no -o PreferredAuthentications=keyboard-interactive,password \
        -o NumberOfPasswordPrompts=1 -o ConnectTimeout=10 -o HostKeyAlias="$VM" \
        -o UserKnownHostsFile="$STATE/known_hosts" -o StrictHostKeyChecking=accept-new "admin@$IP" \
        'mkdir -p ~/.ssh && chmod 700 ~/.ssh && cat >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys' \
        < "$KEY.pub"
    rm -f "$askpass"
    vm_ssh true || die "admin@$IP doesn't take the script's key, $KEY (and, once set up, no password)"
}

# What runs in the golden VM, as admin, after the values the host gives it (a function, not a
# $(...): macOS's /bin/sh, bash 3.2, misreads quotes in a here-document inside one)
guest_script() {
    cat <<'GUEST_EOF'
set -eu
rm -f "$0"
say() { echo "mac-runner.sh, in the VM: $*" >&2; }
die() { say "$*"; exit 1; }
fetch() {
    if ! got=$(curl -fsSL --retry 3 --connect-timeout 20 -w '%{url_effective}' -o "$2" "$1"); then
        host=$(printf '%s\n' "${got:-$1}" | sed -n 's|^[a-z]*://\([^/:]*\).*|\1|p')
        die "the download of $1 failed at $host (curl, above)"
    fi
    sum=$(shasum -a 256 "$2" | cut -d' ' -f1)
    [ "$sum" = "$3" ] || die "$1: SHA-256 $sum, not the pinned $3"
}
PATH=$HOME/.cargo/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
export PATH
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
# What changed, said at the end
CHANGED=
changed() { CHANGED="$CHANGED $*"; }
# put FILE NEW: NEW over FILE when they differ
put() { if ! cmp -s "$2" "$1"; then cp "$2" "$1"; changed "${1##*/}"; fi; }

# macOS 26, SIP off (exit 3: the host says how), admin logging in by itself
v=$(sw_vers -productVersion)
[ "${v%%.*}" = 26 ] || die "macOS $v, not 26"
csrutil status | grep -q disabled || exit 3
if [ "$(defaults read /Library/Preferences/com.apple.loginwindow autoLoginUser 2>/dev/null)" != admin ]; then
    # as Cirrus Labs' vanilla template does it: the password admin, obscured, in kcpassword
    echo '00000000: 1ced 3f4a bcbc ba2c caca 4e82' | sudo xxd -r - /etc/kcpassword
    sudo defaults write /Library/Preferences/com.apple.loginwindow autoLoginUser admin
    changed auto-login
    say "admin logs in by itself from the next start"
fi

# SSH by the host's key alone, now that it's in (this runs by it): no password or keyboard-interactive
# login, which would take the image's documented admin/admin from anyone who reaches the VM. sshd
# takes the first value it reads of each, and this file comes before macOS's own in
# sshd_config.d; it starts per connection, so the next one reads it.
conf=/etc/ssh/sshd_config.d/000-hudkata.conf
printf '%s\n' "# Written by HudKata's scripts/mac-runner.sh: SSH by key alone" \
    'PasswordAuthentication no' 'KbdInteractiveAuthentication no' > "$TMP/sshd.conf"
if ! sudo cmp -s "$TMP/sshd.conf" "$conf"; then
    sudo install -m 644 -o root -g wheel "$TMP/sshd.conf" "$conf"
    sudo /usr/sbin/sshd -t || { sudo rm -f "$conf"; die "sshd doesn't take $conf (above)"; }
fi
sshd_now=$(sudo /usr/sbin/sshd -T 2>/dev/null)
for o in passwordauthentication kbdinteractiveauthentication; do
    printf '%s\n' "$sshd_now" | grep -qx "$o no" || die "sshd still has $o on: /etc/ssh/sshd_config doesn't read $conf"
done
say "SSH takes the host's key alone"

# The disk grown to what the VM has (Cirrus Labs' Packer plugin does the same over SSH)
store=$(diskutil info / | sed -n 's/^ *APFS Physical Store: *//p')
if [ -n "$store" ]; then
    yes | sudo diskutil repairDisk "${store%s*}" >/dev/null 2>&1 || true
    sudo diskutil apfs resizeContainer "$store" 0 >/dev/null 2>&1 ||
        say "the disk didn't grow: Tart's FAQ, 'Disk resizing', says how by hand (tart run --recovery)"
fi
say "free on /: $(df -g / | awk 'NR == 2 { print $4 }') GB"

# What the jobs use beyond the image's own: jq, a Python with venv (3.10 or later, for the
# packaging's Pillow), the command line tools' compiler, git
for t in jq git python3; do command -v "$t" >/dev/null || die "no $t in the image"; done
python3 -c 'import sys, venv; sys.exit(sys.version_info < (3, 10))' ||
    die "$(command -v python3) is $(python3 --version 2>&1): the packaging needs 3.10 or later"
xcrun --find clang >/dev/null 2>&1 || die "no command line tools (xcode-select --install)"

# rustup, with no toolchain: each job installs the one rust-toolchain.toml names
if ! command -v rustup >/dev/null; then
    fetch "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/aarch64-apple-darwin/rustup-init" \
        "$TMP/rustup-init" "$RUSTUP_SHA256"
    chmod +x "$TMP/rustup-init"
    "$TMP/rustup-init" -y --no-modify-path --default-toolchain none --profile minimal >/dev/null
fi

# GitHub's runner, with no runner registered: each clone gets its own, for one job
ROOT=$HOME/hudkata-runner
if [ ! -x "$ROOT/config.sh" ]; then
    fetch "https://github.com/actions/runner/releases/download/v$RUNNER_VERSION/actions-runner-osx-arm64-$RUNNER_VERSION.tar.gz" \
        "$TMP/runner.tar.gz" "$RUNNER_SHA256"
    mkdir -p "$ROOT"
    tar -xzf "$TMP/runner.tar.gz" -C "$ROOT"
    changed runner
fi
cd "$ROOT"
rm -rf .runner .credentials .credentials_rsaparams _work _diag "$HOME/.hudkata-jitconfig" \
    "$HOME/.hudkata-jitconfig.new" "$HOME/.hudkata-jit-done"
echo "$PATH" > "$TMP/path"
put .path "$TMP/path"

# The guard: the job-started hook (docs.github.com, "Running scripts before or after a job")
sed -e "s|@REPO@|$REPO|g" -e "s|@TRUSTED@|$TRUSTED|g" > "$TMP/guard" <<'HOOK_EOF'
#!/bin/sh
# Written by HudKata's scripts/mac-runner.sh: this runner runs only ci.yml's unit and macos jobs of
# @REPO@, on a push to master, a run by hand by a trusted login, or a pull request by the
# repository's owner or by a trusted login from a trusted login's repository. A nonzero exit fails
# the job before it starts.
set -eu
TRUSTED="@TRUSTED@"
no() { echo "hudkata-guard: $*: this runner takes only @REPO@'s ci.yml unit and macos jobs, from its owner ($TRUSTED)" >&2; exit 1; }
trusted() {
    l=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    for t in $TRUSTED; do [ "$t" = "$l" ] && return 0; done
    return 1
}
[ "${GITHUB_REPOSITORY:-}" = "@REPO@" ] || no "repository ${GITHUB_REPOSITORY:-?}"
case ${GITHUB_WORKFLOW_REF:-} in "@REPO@/.github/workflows/ci.yml@"*) ;; *) no "workflow ${GITHUB_WORKFLOW_REF:-?}" ;; esac
case ${GITHUB_JOB:-} in unit | macos) ;; *) no "job ${GITHUB_JOB:-?}" ;; esac
case ${GITHUB_EVENT_NAME:-} in
    push) [ "${GITHUB_REF:-}" = refs/heads/master ] || no "a push to ${GITHUB_REF:-?}" ;;
    workflow_dispatch) trusted "${GITHUB_TRIGGERING_ACTOR:-}" || no "a run by hand by ${GITHUB_TRIGGERING_ACTOR:-?}" ;;
    pull_request)
        who=$(jq -r '.pull_request.author_association // ""' "$GITHUB_EVENT_PATH")
        user=$(jq -r '.pull_request.user.login // ""' "$GITHUB_EVENT_PATH")
        from=$(jq -r '.pull_request.head.repo.owner.login // ""' "$GITHUB_EVENT_PATH")
        [ "$who" = OWNER ] || { trusted "$user" && trusted "$from"; } ||
            no "a pull request by ${user:-?} ($who) from ${from:-?}'s repository" ;;
    *) no "event ${GITHUB_EVENT_NAME:-?}" ;;
esac
HOOK_EOF
put hudkata-guard.sh "$TMP/guard"
chmod 755 hudkata-guard.sh
touch .env
grep -v '^ACTIONS_RUNNER_HOOK_JOB_STARTED=' .env > "$TMP/env" || true
echo "ACTIONS_RUNNER_HOOK_JOB_STARTED=$ROOT/hudkata-guard.sh" >> "$TMP/env"
put .env "$TMP/env"

# In a clone, the runner for one job: at admin's login, a LaunchAgent in that GUI session (the
# runner's own svc.sh writes one too, but with a new security session; this one stays in the
# login's) waits for the just-in-time configuration the host puts in, then runs the runner with it
# (actions/runner's run.sh --jitconfig), which takes one job and exits. In the golden VM itself it
# waits for nothing, as the host puts none there.
cat > "$TMP/jit" <<'JIT_EOF'
#!/bin/bash
# Written by HudKata's scripts/mac-runner.sh: the runner for one job, by the just-in-time
# configuration the host puts in ~/.hudkata-jitconfig; ~/.hudkata-jit-done once it has exited
cd "$(dirname "$0")" || exit 1
f=$HOME/.hudkata-jitconfig
until [ -s "$f" ]; do sleep 2; done
jit=$(cat "$f")
rm -f "$f"
./run.sh --jitconfig "$jit"
echo "$?" > "$HOME/.hudkata-jit-done"
JIT_EOF
put hudkata-jit.sh "$TMP/jit"
chmod 755 hudkata-jit.sh
mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs/hudkata-runner"
cat > "$TMP/runner.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>com.mojokata.hudkata.runner</string>
    <key>ProgramArguments</key><array><string>/bin/bash</string><string>$ROOT/hudkata-jit.sh</string></array>
    <key>WorkingDirectory</key><string>$ROOT</string>
    <key>RunAtLoad</key><true/>
    <key>LimitLoadToSessionType</key><string>Aqua</string>
    <key>ProcessType</key><string>Interactive</string>
    <key>StandardOutPath</key><string>$HOME/Library/Logs/hudkata-runner/stdout.log</string>
    <key>StandardErrorPath</key><string>$HOME/Library/Logs/hudkata-runner/stderr.log</string>
</dict>
</plist>
EOF
put "$HOME/Library/LaunchAgents/com.mojokata.hudkata.runner.plist" "$TMP/runner.plist"

# The grants, as Cirrus Labs' update-tcc-database.sh and GitHub's configure-tccdb-macos.sh write
# theirs: to the shell the jobs run (and the LaunchAgent's program), the runner's programs and
# osascript, by path
node=$ROOT/externals/$(sed -n 's/^nodever="\(.*\)"/\1/p' bin/runsvc.sh)/bin/node
clients="/bin/bash $node $ROOT/bin/Runner.Listener $ROOT/bin/Runner.Worker /usr/bin/osascript"
sql=$TMP/grants.sql
for c in $clients; do
    for s in Accessibility ScreenCapture PostEvent; do
        echo "INSERT OR REPLACE INTO access (service, client_type, client, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('kTCCService$s', 1, '$c', 2, 0, 1, NULL, 'UNUSED');"
    done
    for a in com.apple.systemevents com.apple.finder com.apple.TextEdit; do
        echo "INSERT OR REPLACE INTO access (service, client_type, client, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('kTCCServiceAppleEvents', 1, '$c', 2, 0, 1, 0, '$a');"
    done
done > "$sql"
grants() {
    for db in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
        sudo sqlite3 "$db" "SELECT service, client, auth_value, indirect_object_identifier FROM access ORDER BY 1, 2, 4" 2>/dev/null || true
    done
}
grants > "$TMP/grants.before"
for db in "/Library/Application Support/com.apple.TCC/TCC.db" "$HOME/Library/Application Support/com.apple.TCC/TCC.db"; do
    # shellcheck disable=SC2024 # the SQL is admin's own file; only sqlite3 needs root
    sudo sqlite3 "$db" < "$sql" || die "the grants couldn't be written to $db"
done
grants | cmp -s - "$TMP/grants.before" || changed grants
# macOS 15 and later also ask again, now and then, before a screen capture outside ScreenCaptureKit's
# picker; GitHub's image puts that off for its agent, by the responsible program's path
approvals="$HOME/Library/Group Containers/group.com.apple.replayd/ScreenCaptureApprovals.plist"
mkdir -p "$(dirname "$approvals")" 2>/dev/null || true
before=$(defaults read "$approvals" 2>/dev/null || true)
for c in $clients; do
    defaults write "$approvals" "$c" -date "3024-01-01 00:00:00 +0000" 2>/dev/null ||
        { say "couldn't put off macOS's screen capture reminder for $c"; break; }
done
[ "$(defaults read "$approvals" 2>/dev/null || true)" = "$before" ] || changed screen-capture
say "Accessibility, Screen Recording and Apple Events granted"
if [ -n "$CHANGED" ]; then say "changed:$CHANGED"; else say "nothing changed"; fi
GUEST_EOF
}

provision() {
    # Run from a file, not from its stdin, which a command in it could read; whole (its last line
    # there), else not at all. The script deletes the file as it starts, and the shell around it on
    # every way out, a signal or a dropped connection's SIGHUP included.
    rc=0
    # shellcheck disable=SC2016 # expanded in the VM
    {
        printf "REPO='%s' TRUSTED='%s'\n" "$REPO" "$TRUSTED"
        printf "RUNNER_VERSION='%s' RUNNER_SHA256='%s' RUSTUP_VERSION='%s' RUSTUP_SHA256='%s'\n" \
            "$RUNNER_VERSION" "$RUNNER_SHA256" "$RUSTUP_VERSION" "$RUSTUP_SHA256"
        guest_script
        echo '# hudkata-provision: the end'
    } | vm_ssh 'umask 077; f=$HOME/.hudkata-provision.sh; trap "rm -f $f" EXIT; trap "rm -f $f; exit 129" HUP INT TERM PIPE
            cat > "$f" && tail -n 1 "$f" | grep -qx "# hudkata-provision: the end" && sh "$f" < /dev/null; rc=$?
            rm -f "$f"; exit $rc' || rc=$?
    case $rc in
        0) ;;
        3) cat >&2 <<EOF
mac-runner.sh: SIP is on in the golden VM, so the grants can't be written. Turn it off once, by hand,
  once this has shut the VM down:
    $TART run --recovery $VM
  In its window: Options, Continue; Utilities > Terminal; type   csrutil disable   then y, and the
  password admin; then   halt. Then run mac-runner.sh again.
EOF
            exit 1 ;;
        *) die "the golden VM's provisioning failed (above)" ;;
    esac
}

# The golden VM: one made for per-job clones, else cloned from the image (step 3)
golden_make() {
    if vm_exists "$VM" && ours && ! golden_made; then
        say "the VM $VM ran every job in turn (before per-job clones), so a job could have left anything in it: it's cloned again from the image"
        if vm_running "$VM"; then "$TART" stop --timeout 60 "$VM" || true; fi
        "$TART" delete "$VM"
    fi
    if ! vm_exists "$VM"; then
        say "the golden VM $VM, from $IMAGE (about 27 GB to download, unless Tart has it)"
        mkdir -p "$STATE"
        rm -f "$STATE/known_hosts"
        # the image is the script's to delete (--remove) only if it pulls it now
        pulled=
        if list=$("$TART" list --source oci --format json 2>/dev/null) &&
            [ "$(printf '%s' "$list" | jq -r --arg i "$IMAGE" 'any(.[]; .Name == $i)')" = false ]; then
            pulled=yes
        fi
        # set, even empty, it keeps tart from pruning other images from its cache for room
        TART_NO_AUTO_PRUNE='' "$TART" clone "$IMAGE" "$VM" ||
            die "tart clone failed (above): the image comes from ghcr.io"
        echo "$VM" > "$OWNED"
        if [ -n "$pulled" ]; then echo "$IMAGE" > "$STATE/image"; fi
    fi
    echo "$VM" > "$GOLDEN"
    "$TART" set "$VM" --cpu "$CPUS" --memory "$MEMORY" --display "$DISPLAY_SIZE"
    now_gb=$("$TART" get "$VM" --format json | jq -r '.Disk | tostring | split(".")[0]')
    if [ "$DISK" -gt "$now_gb" ]; then "$TART" set "$VM" --disk-size "$DISK"; fi
}

# The golden VM running while this sets it up, and shut down on every way out (step 6)
GOLDEN_PID=
golden_up() {
    tart_run "$VM" >> "$STATE/vm.log" 2>&1 &
    GOLDEN_PID=$!
    trap golden_down EXIT
    trap 'exit 130' INT TERM HUP
    IP=$(ip_wait "$VM" 300 "$GOLDEN_PID") || die "the golden VM has no IP after 5 minutes ($STATE/vm.log)"
}
# shut down from inside, so what it wrote is on its disk (tart's SIGINT is a hard stop); fails when
# it had to be stopped from outside
golden_down() {
    [ -n "$GOLDEN_PID" ] || return 0
    rc=0
    if kill -0 "$GOLDEN_PID" 2>/dev/null && [ -n "${IP:-}" ]; then
        vm_ssh 'sudo shutdown -h now' < /dev/null >/dev/null 2>&1 || true
    fi
    deadline=$(($(now) + 120))
    while kill -0 "$GOLDEN_PID" 2>/dev/null; do
        if [ "$(now)" -ge "$deadline" ]; then
            say "the golden VM didn't shut down within 2 minutes: stopped"
            "$TART" stop --timeout 30 "$VM" || true
            rc=1
            break
        fi
        sleep 3
    done
    GOLDEN_PID=
    return "$rc"
}

setup() {
    on_this_mac
    install_tart
    install_softnet
    claim # before the jobs are held: a VM not this script's leaves them as they are
    hold
    loop_off
    old_runner_off
    golden_make
    rm -f "$READY"
    golden_up
    say "the golden VM is at $IP"
    vm_reach
    provision
    golden_down || die "the golden VM didn't shut down by itself, so what was written in it may not be on its disk: again"
    echo "$VM" > "$READY"
    say "the golden VM is ready, and shut down"
    rm -f "$HEALTHY"
    loop_on
    say "the loop clones it for a job: waiting for that clone's runner to come online"
    deadline=$(($(now) + 900))
    until loop_running && fresh "$HEALTHY" 600; do
        [ "$(now)" -lt "$deadline" ] ||
            die "the loop's runner isn't online after 15 minutes ($STATE/loop.log; the switch stays off)"
        sleep 20
    done
    switch_on
    watchdog_on
    say "a clone's runner is online, and $SWITCH is self-hosted: $REPO's Apple silicon Mac jobs run here, each in its own clone"
    say "the watchdog turns $SWITCH off whenever the loop isn't healthy, and on again ($STATE/watchdog.log)"
}

status() {
    if ! vm_exists "$VM"; then
        echo "no golden VM $VM"
    elif ! ours; then
        echo "VM $VM: not this script's, which leaves it alone"
    else
        if golden_ok; then g=ready; elif golden_made; then g="not set up (mac-runner.sh)"; else g="from before per-job clones (setup makes it again)"; fi
        echo "golden VM $VM: $g, $(vm_running "$VM" && echo running || echo "shut down")"
    fi
    if softnet_ok; then echo "Softnet $SOFTNET_VERSION: $SOFTNET"; else echo "Softnet: not at $SOFTNET as setup installs it"; fi
    if loop_running; then echo "the loop, $AGENT: running"; elif loop_loaded; then echo "the loop, $AGENT: loaded, not running"; else echo "the loop, $AGENT: not loaded"; fi
    if [ -f "$PHASE" ]; then echo "  last: $(cat "$PHASE")"; fi
    if [ -f "$CLONE" ]; then
        c=$(cat "$CLONE")
        if vm_running "$c"; then echo "clone $c: running at $("$TART" ip "$c" 2>/dev/null || echo "no IP yet")"; else echo "clone $c: not running"; fi
    else
        echo "no clone"
    fi
    ids=$(cat "$RUNNERS" 2>/dev/null || true)
    for id in $ids; do
        echo "runner $id on GitHub: $(runner_state "$id" 2>/dev/null || echo "GitHub didn't answer")"
    done
    if [ -f "$HEALTHY" ]; then echo "a clone's runner last online: $(stat -f '%Sm' -t '%F %T' "$HEALTHY")"; fi
    if watchdog_loaded; then echo "LaunchAgent $WATCHDOG: loaded"; else echo "LaunchAgent $WATCHDOG: not loaded"; fi
    v=$(switch)
    echo "$SWITCH: ${v:-not set} ($([ "$v" = self-hosted ] && echo "the clones" || echo "GitHub's macos-26"))"
}

stop() {
    same_vm
    hold
    loop_off
    say "the loop is stopped and its clone deleted; mac-runner.sh starts it again"
}

remove() {
    same_vm
    hold
    if gh api "repos/$REPO/actions/variables/$TRUSTED_VAR" >/dev/null 2>&1; then
        gh api -X DELETE "repos/$REPO/actions/variables/$TRUSTED_VAR"
    fi
    loop_off
    old_runner_off
    rm -f "$AGENT_PLIST" "$WATCHDOG_PLIST"
    if vm_exists "$VM" && ours; then
        "$TART" delete "$VM"
        say "the golden VM $VM is deleted"
    elif vm_exists "$VM"; then
        say "the VM $VM isn't this script's: left as it is"
    fi
    # the image in Tart's cache, if this script pulled it
    if [ -x "$TART" ] && [ "$(cat "$STATE/image" 2>/dev/null)" = "$IMAGE" ]; then
        "$TART" delete "$IMAGE" 2>/dev/null || true
        say "the image $IMAGE is deleted from Tart's cache"
    fi
    # Softnet, if this script installed it
    if [ "$(cat "$STATE/softnet" 2>/dev/null)" = "$SOFTNET_DIR" ] && [ -d "$SOFTNET_DIR" ]; then
        say "Softnet, from $SOFTNET_DIR: sudo asks for your password"
        sudo rm -rf "$SOFTNET_DIR"
    fi
    rm -rf "$STATE"
    say "removed; a Tart of your own, if any, stays"
}

case $ACTION in
    setup) setup ;;
    status) status ;;
    stop) stop ;;
    remove) remove ;;
    loop) loop ;;
    watchdog) watchdog ;;
esac
