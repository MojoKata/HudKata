#!/bin/sh
# mac-runner.sh [--status | --stop | --remove [--force]]: CI's Apple silicon Mac jobs (`unit` and
# `macos` on macos-26) on a Mac of your own, in a macOS 26 virtual machine, when GitHub's own Apple
# silicon runners are short (DEVELOP.md, "A Mac of your own as CI's Mac runner"). Run it in Terminal
# on an Apple silicon Mac on macOS 26, logged in (Tart needs the login session and its keychain),
# with gh logged in as an admin of the repository. It needs nothing else: macOS's own curl, shasum,
# ssh and jq, and your password for sudo once (step 2).
#
#     mac-runner.sh            set it up, or start it again: each step below checks what's there first
#     mac-runner.sh --status   the VM, its runner as GitHub sees it, and the switch
#     mac-runner.sh --stop     the switch off (the jobs back on GitHub's Macs), then the VM stopped
#     mac-runner.sh --remove   the same, then the runner deregistered, and the VM and the image (if
#                              the script made the one and pulled the other), Softnet, its key and
#                              the script's Tart deleted
#     mac-runner.sh --watchdog the watchdog's check, once (step 8: its LaunchAgent runs it)
#
# Setting it up, --stop and --remove each turn the switch (step 7) off first, so no job lands while
# they work, then refuse while the runner is running a job, unless --force, leaving it as it was.
#
# Setting it up:
#   1. Tart (Cirrus Labs, now OpenAI; Apple's Virtualization framework), the version below: the one
#      on PATH if it is that version, else its release, checked by its SHA-256, in ~/.hudkata-mac-runner.
#   2. Softnet (github.com/openai/softnet), Tart's network isolation (the network, below), the version
#      below, its release checked by its SHA-256, into /usr/local/libexec/hudkata-softnet-<version>:
#      root's and set-user-ID root, as Tart itself sets it, since it makes the VM's network as root
#      before it drops to you. sudo asks for your password for that, once.
#   3. The VM, $HUDKATA_VM, cloned from Cirrus Labs' macOS 26 (Tahoe) base image, pinned by its digest
#      (about 27 GB to download, once): auto-login as admin, passwordless sudo, Homebrew and its tools,
#      and SIP off, as their image templates make it (github.com/cirruslabs/macos-image-templates).
#      While it's stopped, its size is set from the variables below; its disk only ever grows. The
#      script records the VM it clones (~/.hudkata-mac-runner/vm) and configures, resizes, stops
#      or deletes no other: a VM of that name it didn't make stops it. --remove deletes the image
#      from Tart's cache only if the clone pulled it.
#   4. A LaunchAgent of yours, com.mojokata.hudkata.mac-runner, runs it headless (`tart run
#      --no-graphics`), on Softnet (the network, below), from now on, at your login and again whenever it stops, with the Mac kept
#      from sleeping while it runs (caffeinate -i; HUDKATA_VM_AWAKE=0 not; a closed laptop lid
#      still sleeps it); its log is ~/.hudkata-mac-runner/vm.log.
#   5. Its IP (`tart ip`), then SSH as the image's documented user, admin (password admin): once with
#      the password, to put a key of the script's own in, then with that key; step 6 then turns off
#      the VM's password and keyboard-interactive SSH login, so the key alone gets in.
#   6. In the VM: the disk grown to the VM's size; rustup, its release checked by its SHA-256 (a job
#      installs the toolchain rust-toolchain.toml names); GitHub's runner (actions/runner), its
#      release checked by its SHA-256, registered for $REPO (with a token from gh, minted only when
#      it isn't registered yet), labelled hudkata-mac, started by a LaunchAgent in admin's GUI
#      session at login; a job-started hook
#      (the guard, below); and the grants the end-to-end tests need, written to the system's and
#      admin's TCC databases as Cirrus Labs' and GitHub's images write theirs (SIP being off):
#      Accessibility, Screen Recording and posting events for /bin/bash, the runner's own programs and
#      osascript, and Apple Events from them to System Events, Finder and TextEdit.
#   7. The VM restarted, so admin logs in and the runner starts in that session, when something that
#      session reads as it starts changed in step 6 or the runner isn't online (a rerun that changes
#      nothing leaves it running); once GitHub shows it online, the repository's variable
#      HUDKATA_MAC_RUNNER set to `self-hosted`, which sends the Apple silicon Mac jobs to it
#      (.github/workflows/ci.yml).
#   8. The watchdog, a LaunchAgent of yours, com.mojokata.hudkata.mac-runner.watchdog: every minute
#      (and on waking), a copy of this script in ~/.hudkata-mac-runner deletes HUDKATA_MAC_RUNNER
#      while the VM isn't running or GitHub doesn't show the runner online, so the jobs go to
#      GitHub's Macs rather than wait a day for it, and sets it again once both are; its log is
#      ~/.hudkata-mac-runner/watchdog.log. --stop and --remove stop it first; it can't run while the
#      Mac sleeps, so a job started then waits for the Mac to wake.
#
# The guard: the runner runs a job only from ci.yml's `unit` and `macos` jobs of $REPO, on a push to
# master, a run by hand by one of the trusted logins below, or a pull request by the repository's
# owner (author association OWNER) or by a trusted login from a trusted login's repository (the
# owner's pull requests come from the fork donclaudio777/HudKata, his agent's); any other fails at
# its start. It lives in the VM, so a pull request can't change it. The same list goes to the
# repository's variable HUDKATA_MAC_TRUSTED, by which ci.yml chooses the runner.
#
# The network: the VM runs on Softnet, a packet filter between the VM and the Mac's network that, by
# default, lets the VM send only to globally routable IPv4 addresses and to the Mac's side of the VM
# network (Tart's `tart run --help`, Softnet's README). Softnet filters by address, not by host name,
# so the policy can't be cut down to the hosts the jobs use (GitHub, its actions, artifact and cache
# storage, crates.io, static.rust-lang.org, PyPI), which are served from CDNs' and clouds' shared
# ranges. It keeps the VM off what isn't the internet instead: on top of that default, the VM may
# open no connection to the Mac but for DNS, which the Mac answers for it, nor to 10/8, 172.16/12,
# 192.168/16, 169.254/16, 100.64/10 (carrier-grade NAT, and Tailscale's addresses), multicast
# (224/4) or any of the Mac's own addresses (as they are when the script writes the LaunchAgent);
# the Mac's SSH into it stays open. Softnet passes no IPv6 at all.
#
# PENDING, the owner's choice, not built: a fresh VM for each job, an ephemeral runner in a VM
# cloned for the job and deleted after it, so nothing a job leaves in the VM reaches the next. Until
# then the one VM runs every job in turn. DEVELOP.md's "Pending" says the same.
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
# 1 (the default): keep the Mac from sleeping when idle while the VM runs (caffeinate -i), as a
# sleeping Mac takes no job; its display still sleeps, and a closed laptop lid still sleeps the Mac.
# 0: let it sleep
AWAKE=${HUDKATA_VM_AWAKE:-1}
VM=${HUDKATA_VM:-hudkata-mac}
# The logins trusted with the runner (the guard, above): the owner and his agent's account, which
# owns the fork his pull requests come from. The one list, for the VM's guard and for ci.yml (the
# repository's variable of the same name)
TRUSTED=$(printf '%s' "${HUDKATA_MAC_TRUSTED:-dongryphon donclaudio777}" | tr '[:upper:]' '[:lower:]')
TRUSTED_VAR=HUDKATA_MAC_TRUSTED
RUNNER_NAME=hudkata-mac
LABEL=hudkata-mac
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

case $TRUSTED in
    *[!a-z0-9\ -]* | '' | ' ') die "HUDKATA_MAC_TRUSTED: GitHub logins, space separated, not '$TRUSTED'" ;;
esac

ACTION=setup FORCE=
for arg in "$@"; do
    case $arg in
        --status) ACTION=status ;;
        --stop) ACTION=stop ;;
        --remove) ACTION=remove ;;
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

vm_exists() { [ -x "$TART" ] && "$TART" get "$VM" >/dev/null 2>&1; }
vm_running() { vm_exists && [ "$("$TART" get "$VM" --format json | jq -r .Running)" = true ]; }

# The VM this script made, recorded in its state folder as it clones it: it configures, resizes,
# stops and deletes no other, as a VM of the same name may be someone else's
OWNED=$STATE/vm
ours() { [ -f "$OWNED" ] && [ "$(cat "$OWNED")" = "$VM" ]; }
same_vm() {
    if [ -f "$OWNED" ] && ! ours; then
        die "this script's VM is $(cat "$OWNED"), not $VM: run it with HUDKATA_VM=$(cat "$OWNED")"
    fi
}
claim() {
    same_vm
    vm_exists && ! ours || return 0
    # made by this script before it kept the record: its LaunchAgent runs it, and its key reached it
    if [ -f "$KEY" ] && [ -f "$STATE/known_hosts" ] && [ -f "$AGENT_PLIST" ] &&
        grep -qF "<string>$VM</string>" "$AGENT_PLIST"; then
        echo "$VM" > "$OWNED"
        return
    fi
    die "a VM $VM is there that this script didn't make, which it won't configure: set HUDKATA_VM to another name"
}
agent_loaded() { launchctl print "gui/$(id -u)/$AGENT" >/dev/null 2>&1; }

# The runner as GitHub sees it: "ID STATUS BUSY", or nothing
runner() {
    gh api --paginate "repos/$REPO/actions/runners" \
        --jq ".runners[] | select(.name == \"$RUNNER_NAME\") | \"\(.id) \(.status) \(.busy)\""
}

# The switch's value, or nothing
switch() { if v=$(gh api "repos/$REPO/actions/variables/$SWITCH" --jq .value 2>/dev/null); then echo "$v"; fi; }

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

# The jobs held off the runner while this changes it: the watchdog stopped and the switch off first,
# so no job lands between the busy check and what stops the runner. If it's running a job (and no
# --force), it's left as it was (the watchdog, or a switch set by hand) and this stops; a setup that
# fails after it leaves the switch off, the jobs on GitHub's Macs.
hold() {
    if watchdog_loaded; then held=watchdog; else held=$(switch); fi
    watchdog_off
    switch_off
    r=$(runner)
    case $r in
        *" true")
            [ -n "$FORCE" ] && return
            case $held in
                watchdog) launchctl bootstrap "gui/$(id -u)" "$WATCHDOG_PLIST" ;;
                self-hosted) switch_on ;;
            esac
            die "the runner is running a job (its run fails if it stops): again once it's done, or with --force" ;;
    esac
}

agent_idle() { ! launchctl print "gui/$(id -u)/$AGENT" 2>/dev/null | grep -q '^[[:space:]]*pid = '; }

# until the VM, and the agent's shell around it, have stopped
wait_stopped() {
    deadline=$(($(date +%s) + 150))
    while { ours && vm_running; } || ! agent_idle; do
        [ "$(date +%s)" -lt "$deadline" ] || die "the VM hasn't stopped after 150 seconds"
        sleep 3
    done
}

vm_stop() {
    if agent_loaded; then
        # the agent's shell stops tart gracefully when launchd stops it (below)
        launchctl bootout "gui/$(id -u)/$AGENT" || true
    fi
    if ours && vm_running; then "$TART" stop "$VM" || true; fi
    wait_stopped
}

# The LaunchAgent that keeps the VM running: tart run, on Softnet (which tart finds on PATH), stopped
# (SIGINT, as `tart stop` does) when launchd stops it (SIGTERM), and started again whenever it exits
# (KeepAlive), as by a shutdown in the VM. tart stays in the agent's process group (no `set -m`), so if launchd kills the
# shell (SIGKILL, past ExitTimeOut) it kills tart and caffeinate with it rather than leave them
# running unseen; tart hears SIGINT though a background command starts with it ignored, as it ignores
# it itself and takes it from a dispatch source (Tart's Root.swift and Run.swift).
write_agent() {
    awake=
    [ "$AWAKE" = 1 ] && awake='caffeinate -i -w $$ &amp; '
    mkdir -p "$STATE" "$(dirname "$AGENT_PLIST")"
    new=$STATE/agent.plist
    cat > "$new" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>$AGENT</string>
    <key>ProgramArguments</key>
    <array>
        <string>/bin/sh</string>
        <string>-c</string>
        <string>${awake}"\$0" run --no-graphics --net-softnet-allow="\$2" --net-softnet-block="\$3" "\$1" &amp; pid=\$!; trap 'kill -INT \$pid; wait \$pid; exit' TERM; wait \$pid</string>
        <string>$TART</string>
        <string>$VM</string>
        <string>$NET_ALLOW</string>
        <string>$(net_block)</string>
    </array>
    <key>EnvironmentVariables</key>
    <dict><key>PATH</key><string>$SOFTNET_DIR:/usr/bin:/bin:/usr/sbin:/sbin</string></dict>
    <key>RunAtLoad</key><true/>
    <key>KeepAlive</key><true/>
    <key>ExitTimeOut</key><integer>90</integer>
    <key>ProcessType</key><string>Interactive</string>
    <key>StandardOutPath</key><string>$STATE/vm.log</string>
    <key>StandardErrorPath</key><string>$STATE/vm.log</string>
</dict>
</plist>
EOF
    if ! cmp -s "$new" "$AGENT_PLIST" 2>/dev/null; then
        if agent_loaded; then launchctl bootout "gui/$(id -u)/$AGENT"; wait_stopped; fi
        mv "$new" "$AGENT_PLIST"
    else
        rm -f "$new"
    fi
}

vm_start() {
    write_agent
    if ! agent_loaded; then
        launchctl bootstrap "gui/$(id -u)" "$AGENT_PLIST"
    elif ! vm_running; then
        launchctl kickstart "gui/$(id -u)/$AGENT"
    fi
    IP=$("$TART" ip "$VM" --wait 300) || die "the VM has no IP after 5 minutes ($STATE/vm.log)"
}

# The watchdog (step 8), its LaunchAgent running a copy of this script, so it doesn't hang on a
# checkout that moves or changes branch; it reads gh's stored login, not a GH_TOKEN of the shell's
watchdog_loaded() { launchctl print "gui/$(id -u)/$WATCHDOG" >/dev/null 2>&1; }
watchdog_off() {
    if watchdog_loaded; then launchctl bootout "gui/$(id -u)/$WATCHDOG" || true; fi
}
xml() { printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'; }
watchdog_on() {
    [ "$(env -i HOME="$HOME" PATH="$PATH" GH_CONFIG_DIR="${GH_CONFIG_DIR:-}" \
        gh api "repos/$REPO" --jq .permissions.admin 2>/dev/null)" = true ] ||
        die "gh works here only by this shell's environment (GH_TOKEN?): the watchdog needs gh's own login (gh auth login)"
    mkdir -p "$STATE" "$(dirname "$WATCHDOG_PLIST")"
    cp "$0" "$STATE/mac-runner.sh.new" && mv "$STATE/mac-runner.sh.new" "$STATE/mac-runner.sh"
    cat > "$WATCHDOG_PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>$WATCHDOG</string>
    <key>ProgramArguments</key>
    <array><string>/bin/sh</string><string>$STATE/mac-runner.sh</string><string>--watchdog</string></array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>PATH</key><string>$(xml "$PATH")</string>
        <key>HUDKATA_VM</key><string>$VM</string>
        <key>HUDKATA_MAC_TRUSTED</key><string>$TRUSTED</string>
        <key>GH_CONFIG_DIR</key><string>$(xml "${GH_CONFIG_DIR:-}")</string>
    </dict>
    <key>RunAtLoad</key><true/>
    <key>StartInterval</key><integer>60</integer>
    <key>ProcessType</key><string>Background</string>
    <key>StandardOutPath</key><string>$STATE/watchdog.log</string>
    <key>StandardErrorPath</key><string>$STATE/watchdog.log</string>
</dict>
</plist>
EOF
    watchdog_off
    launchctl bootstrap "gui/$(id -u)" "$WATCHDOG_PLIST"
}

# The watchdog's check: the switch on while the VM runs and GitHub shows its runner online, else
# off; when GitHub doesn't answer, nothing changes
watchdog() {
    log=$STATE/watchdog.log
    if [ -f "$log" ] && [ "$(wc -c < "$log")" -gt 1000000 ]; then : > "$log"; fi
    r=$(runner) || { say "$(date '+%F %T'): GitHub didn't answer (gh, above)"; return 0; }
    up=no
    if ours && vm_running; then case "$r " in *" online "*) up=yes ;; esac; fi
    v=$(switch)
    if [ "$up" = yes ]; then
        if [ "$v" != self-hosted ]; then
            switch_on
            say "$(date '+%F %T'): the VM runs and the runner is online: $SWITCH is self-hosted"
        fi
    elif [ -n "$v" ]; then
        on=$(printf '%s' "$r" | cut -d' ' -f2)
        say "$(date '+%F %T'): the runner ${on:-unregistered}, the VM $(vm_running && echo running || echo stopped)"
        switch_off
    fi
}

KEY=$STATE/id_ed25519
vm_ssh() {
    ssh -F /dev/null -i "$KEY" -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=10 \
        -o ServerAliveInterval=30 -o UserKnownHostsFile="$STATE/known_hosts" \
        -o StrictHostKeyChecking=accept-new "admin@$IP" "$@"
}

# SSH as admin: the script's own key, put in once with the image's password, which the VM's sshd
# then refuses (the provisioning, below)
vm_reach() {
    [ -f "$KEY" ] || ssh-keygen -q -t ed25519 -N '' -C "mac-runner.sh" -f "$KEY"
    deadline=$(($(date +%s) + 300))
    until nc -z -G 5 "$IP" 22 2>/dev/null; do
        [ "$(date +%s)" -lt "$deadline" ] || die "no SSH at admin@$IP after 5 minutes"
        sleep 5
    done
    vm_ssh true 2>/dev/null && return
    askpass=$STATE/askpass
    printf '#!/bin/sh\necho admin\n' > "$askpass"
    chmod 700 "$askpass"
    SSH_ASKPASS=$askpass SSH_ASKPASS_REQUIRE=force DISPLAY=none \
        ssh -F /dev/null -o PubkeyAuthentication=no -o PreferredAuthentications=keyboard-interactive,password \
        -o NumberOfPasswordPrompts=1 -o ConnectTimeout=10 \
        -o UserKnownHostsFile="$STATE/known_hosts" -o StrictHostKeyChecking=accept-new "admin@$IP" \
        'mkdir -p ~/.ssh && chmod 700 ~/.ssh && cat >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys' \
        < "$KEY.pub"
    rm -f "$askpass"
    vm_ssh true || die "admin@$IP doesn't take the script's key, $KEY (and, once set up, no password)"
}

# What runs in the VM, as admin, after the values the host gives it (a function, not a $(...):
# macOS's /bin/sh, bash 3.2, misreads quotes in a here-document inside one)
guest_script() {
    cat <<'GUEST_EOF'
set -eu
rm -f "$0" # it may hold the registration token; sh has it open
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
# What changed that the runner's session reads as it starts (exit 4: the host restarts the VM)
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

# GitHub's runner, registered for the repository
ROOT=$HOME/hudkata-runner
if [ ! -x "$ROOT/config.sh" ]; then
    fetch "https://github.com/actions/runner/releases/download/v$RUNNER_VERSION/actions-runner-osx-arm64-$RUNNER_VERSION.tar.gz" \
        "$TMP/runner.tar.gz" "$RUNNER_SHA256"
    mkdir -p "$ROOT"
    tar -xzf "$TMP/runner.tar.gz" -C "$ROOT"
    changed runner
fi
cd "$ROOT"
if [ -f .runner ] && [ "$REGISTERED" != yes ]; then
    rm -f .runner .credentials .credentials_rsaparams
fi
if [ ! -f .runner ]; then
    ./config.sh --unattended --url "https://github.com/$REPO" --token "$TOKEN" --name "$RUNNER_NAME" \
        --labels "$LABEL" --work _work --replace >/dev/null
    changed registration
    say "the runner $RUNNER_NAME is registered for $REPO"
fi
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

# Started in admin's GUI session at login: a LaunchAgent (the runner's own svc.sh writes one too, but
# with a new security session; this one stays in the login's)
put runsvc.sh bin/runsvc.sh
chmod u+x runsvc.sh
mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs/hudkata-runner"
cat > "$TMP/runner.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>com.mojokata.hudkata.runner</string>
    <key>ProgramArguments</key><array><string>$ROOT/runsvc.sh</string></array>
    <key>WorkingDirectory</key><string>$ROOT</string>
    <key>EnvironmentVariables</key><dict><key>ACTIONS_RUNNER_SVC</key><string>1</string></dict>
    <key>RunAtLoad</key><true/>
    <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
    <key>LimitLoadToSessionType</key><string>Aqua</string>
    <key>ProcessType</key><string>Interactive</string>
    <key>StandardOutPath</key><string>$HOME/Library/Logs/hudkata-runner/stdout.log</string>
    <key>StandardErrorPath</key><string>$HOME/Library/Logs/hudkata-runner/stderr.log</string>
</dict>
</plist>
EOF
put "$HOME/Library/LaunchAgents/com.mojokata.hudkata.runner.plist" "$TMP/runner.plist"

# The grants, as Cirrus Labs' update-tcc-database.sh and GitHub's configure-tccdb-macos.sh write
# theirs: to the shell the jobs run, the runner's programs and osascript, by path
node=$ROOT/externals/$(sed -n 's/^nodever="\(.*\)"/\1/p' bin/runsvc.sh)/bin/node
clients="/bin/bash $ROOT/runsvc.sh $node $ROOT/bin/Runner.Listener $ROOT/bin/Runner.Worker /usr/bin/osascript"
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
if [ -n "$CHANGED" ]; then say "changed:$CHANGED"; exit 4; fi
GUEST_EOF
}

provision() {
    # registered: GitHub has the runner, and the VM's is that one (its .runner's agentId); a
    # registration token (an hour's, from gh) only when it isn't
    reg=no token=
    r=$(runner)
    if [ -n "$r" ]; then
        # shellcheck disable=SC2016 # expanded in the VM
        id=$(vm_ssh 'cat "$HOME/hudkata-runner/.runner" 2>/dev/null || true' < /dev/null |
            sed -n 's/.*"agentId": *\([0-9][0-9]*\).*/\1/p')
        [ "$id" = "${r%% *}" ] && reg=yes
    fi
    if [ "$reg" = no ]; then
        token=$(gh api -X POST "repos/$REPO/actions/runners/registration-token" --jq .token)
    fi
    rc=0 RESTART=
    # Run from a file, not from its stdin, which a command in it could read; whole (its last line
    # there), else not at all. The file can hold the registration token (an hour's): the script
    # deletes it as it starts, and the shell around it on every way out, a signal or a dropped
    # connection's SIGHUP included.
    # shellcheck disable=SC2016 # expanded in the VM
    {
        printf "REPO='%s' RUNNER_NAME='%s' LABEL='%s' TRUSTED='%s' REGISTERED='%s' TOKEN='%s'\n" \
            "$REPO" "$RUNNER_NAME" "$LABEL" "$TRUSTED" "$reg" "$token"
        printf "RUNNER_VERSION='%s' RUNNER_SHA256='%s' RUSTUP_VERSION='%s' RUSTUP_SHA256='%s'\n" \
            "$RUNNER_VERSION" "$RUNNER_SHA256" "$RUSTUP_VERSION" "$RUSTUP_SHA256"
        guest_script
        echo '# hudkata-provision: the end'
    } | vm_ssh 'umask 077; f=$HOME/.hudkata-provision.sh; trap "rm -f $f" EXIT; trap "rm -f $f; exit 129" HUP INT TERM PIPE
            cat > "$f" && tail -n 1 "$f" | grep -qx "# hudkata-provision: the end" && sh "$f" < /dev/null; rc=$?
            rm -f "$f"; exit $rc' || rc=$?
    case $rc in
        0) ;;
        4) RESTART=1 ;;
        3) cat >&2 <<EOF
mac-runner.sh: SIP is on in the VM, so the grants can't be written. Turn it off once, by hand:
    launchctl bootout gui/$(id -u)/$AGENT; $TART stop $VM
    $TART run --recovery $VM
  In its window: Options, Continue; Utilities > Terminal; type   csrutil disable   then y, and the
  password admin; then   halt. Then run mac-runner.sh again.
EOF
            exit 1 ;;
        *) die "the VM's provisioning failed (above)" ;;
    esac
}

setup() {
    on_this_mac
    install_tart
    install_softnet
    claim # before the jobs are held: a VM not this script's leaves them as they are
    hold # the VM may restart below
    if ! vm_exists; then
        say "the VM $VM, from $IMAGE (about 27 GB to download, once)"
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
    if ! vm_running; then
        if agent_loaded; then launchctl bootout "gui/$(id -u)/$AGENT"; wait_stopped; fi
        "$TART" set "$VM" --cpu "$CPUS" --memory "$MEMORY" --display "$DISPLAY_SIZE"
        now=$("$TART" get "$VM" --format json | jq -r '.Disk | tostring | split(".")[0]')
        if [ "$DISK" -gt "$now" ]; then "$TART" set "$VM" --disk-size "$DISK"; fi
    fi
    vm_start
    say "the VM is at $IP"
    vm_reach
    provision
    # restarted only when what the runner's session reads changed, or the runner isn't online
    if [ -n "$RESTART" ] || ! runner | grep -q ' online '; then
        say "restarting the VM, so admin logs in and the runner starts in that session"
        vm_stop
        vm_start
    else
        say "nothing in the VM changed and the runner is online: no restart"
    fi
    deadline=$(($(date +%s) + 600))
    until runner | grep -q ' online '; do
        [ "$(date +%s)" -lt "$deadline" ] ||
            die "the runner isn't online after 10 minutes (in the VM: ~/Library/Logs/hudkata-runner)"
        sleep 20
    done
    switch_on
    watchdog_on
    say "the runner $RUNNER_NAME is online, and $SWITCH is self-hosted: $REPO's Apple silicon Mac jobs run here"
    say "the watchdog turns $SWITCH off whenever the runner is offline, and on again ($STATE/watchdog.log)"
}

status() {
    if vm_exists; then
        echo "VM $VM: $(ours && echo "this script's" || echo "not this script's: it leaves it alone")"
        "$TART" get "$VM"
        if vm_running; then echo "IP: $("$TART" ip "$VM" 2>/dev/null || echo none yet)"; fi
    else
        echo "no VM $VM"
    fi
    if agent_loaded; then echo "LaunchAgent $AGENT: loaded"; else echo "LaunchAgent $AGENT: not loaded"; fi
    if watchdog_loaded; then echo "LaunchAgent $WATCHDOG: loaded"; else echo "LaunchAgent $WATCHDOG: not loaded"; fi
    r=$(runner)
    if [ -n "$r" ]; then
        # shellcheck disable=SC2086 # its three words
        set -- $r
        echo "runner $RUNNER_NAME on GitHub: $2, $([ "$3" = true ] && echo running a job || echo idle)"
    else
        echo "runner $RUNNER_NAME: not registered for $REPO"
    fi
    v=$(switch)
    echo "$SWITCH: ${v:-not set} ($([ "$v" = self-hosted ] && echo "this runner" || echo "GitHub's macos-26"))"
}

stop() {
    same_vm
    hold
    vm_stop
    say "the VM is stopped; mac-runner.sh starts it again"
}

remove() {
    same_vm
    hold
    if gh api "repos/$REPO/actions/variables/$TRUSTED_VAR" >/dev/null 2>&1; then
        gh api -X DELETE "repos/$REPO/actions/variables/$TRUSTED_VAR"
    fi
    r=$(runner)
    if [ -n "$r" ]; then
        gh api -X DELETE "repos/$REPO/actions/runners/${r%% *}"
        say "the runner $RUNNER_NAME is deregistered"
    fi
    vm_stop
    rm -f "$AGENT_PLIST" "$WATCHDOG_PLIST"
    if vm_exists && ours; then
        "$TART" delete "$VM"
        say "the VM $VM is deleted"
    elif vm_exists; then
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
    watchdog) watchdog ;;
esac
