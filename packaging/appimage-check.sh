#!/bin/sh
# appimage-check.sh IMAGE: the AppImage runs, in an X11 session (scripts/linux-session.sh): it says
# whether it starts at login, then starts as the app and puts up its HUD window, and quits on SIGTERM
# as at logout. By default it runs without FUSE (APPIMAGE_EXTRACT_AND_RUN), which a container has
# none of; with HUDKATA_FUSE=1 it runs as a desktop opens it, mounted through FUSE (fusermount3 or
# fusermount), and also says whether the mount was there while the app ran, so an AppImage that
# fell back to unpacking itself doesn't pass. CI's `linux` job runs it both ways on the AppImage it
# built, on the Ubuntu 22.04 runner, and `appimage-mint` both ways on that same AppImage in the
# Linux Mint 27 container (scripts/linux.sh, HUDKATA_DISTRO=mint27, HUDKATA_FUSE=1 giving it FUSE).
set -eu
[ $# = 1 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
IMAGE=$1
FUSE=${HUDKATA_FUSE:-0}
if [ "$FUSE" = 1 ]; then
    unset APPIMAGE_EXTRACT_AND_RUN
    echo "through FUSE: $(command -v fusermount3 || command -v fusermount || echo 'no fusermount')"
else
    export APPIMAGE_EXTRACT_AND_RUN=1
fi
WORK=$(mktemp -d "${TMPDIR:-/tmp}/hudkata-check.XXXXXX")
trap 'rm -rf "$WORK"' EXIT INT TERM
login=$("$IMAGE" --login state)
echo "starts at login: $login"
HUDKATA_REPORT="$WORK/report.json" HUDKATA_STORE="$WORK/huds.json" "$IMAGE" >"$WORK/out" 2>"$WORK/err" &
runtime=$!
shown=""
for _ in $(seq 1 150); do
    shown=$(grep -o '"hudWindow":\[[^]]*\]' "$WORK/report.json" 2>/dev/null || true)
    [ -n "$shown" ] && break
    sleep 0.2
done
echo "its HUD window: ${shown:-none}"
mounted=no
grep -q '/\.mount_' /proc/mounts && mounted=yes
[ "$FUSE" = 1 ] && echo "mounted through FUSE while it ran: $mounted"
pid=$(cat "$WORK/hudkata.pid" 2>/dev/null || true)
[ -n "$pid" ] && kill -TERM "$pid"
ended=no
for _ in $(seq 1 50); do
    kill -0 "$runtime" 2>/dev/null || { ended=yes; break; }
    sleep 0.2
done
echo "quit on SIGTERM: $ended"
cat "$WORK/err" >&2
[ "$login" = off ] && [ -n "$shown" ] && [ "$ended" = yes ] && { [ "$FUSE" != 1 ] || [ "$mounted" = yes ]; }
