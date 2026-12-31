#!/bin/sh
# appimage-check.sh IMAGE: the AppImage runs, in an X11 session (scripts/linux-session.sh): it says
# whether it starts at login, then starts as the app and puts up its HUD window, and quits on SIGTERM
# as at logout. Run without FUSE (APPIMAGE_EXTRACT_AND_RUN), as CI's runner and the container have
# none. CI's `linux` job runs it on the AppImage it built, and `appimage-mint` runs it on that same
# AppImage in the Linux Mint 27 container (scripts/linux.sh, HUDKATA_DISTRO=mint27).
set -eu
[ $# = 1 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
IMAGE=$1
export APPIMAGE_EXTRACT_AND_RUN=1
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
pid=$(cat "$WORK/hudkata.pid" 2>/dev/null || true)
[ -n "$pid" ] && kill -TERM "$pid"
ended=no
for _ in $(seq 1 50); do
    kill -0 "$runtime" 2>/dev/null || { ended=yes; break; }
    sleep 0.2
done
echo "quit on SIGTERM: $ended"
cat "$WORK/err" >&2
[ "$login" = off ] && [ -n "$shown" ] && [ "$ended" = yes ]
