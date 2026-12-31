#!/bin/sh
# linux-session.sh COMMAND...: runs COMMAND in an X11 session like the first Linux target's (A4.1,
# #54): a virtual display (Xvfb, 1920 x 1080, with the Composite extension), a D-Bus session, and KWin
# on X11, compositing, as KDE Plasma 5.24 has it on Ubuntu 22.04. Exits with COMMAND's status.
# HUDKATA_WM names another window manager that follows EWMH (R1.1) to run in KWin's place:
# `muffin` (Cinnamon's, Linux Mint's own desktop), `xfwm4` (Xfce's) or `marco` (MATE's), each
# compositing, or `openbox`, which doesn't. The window manager's log goes to $HUDKATA_LINUX_LOGS
# (default: ./linux-logs), for when a test fails.
#
# The packages it needs are scripts/linux-packages.txt: CI's Ubuntu 22.04 runner installs them, and
# tests/linux/Dockerfile's image has them (scripts/linux.sh runs this in it).
set -eu
[ $# -ge 1 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
LOGS=${HUDKATA_LINUX_LOGS:-linux-logs}
mkdir -p "$LOGS"
DISPLAY_NUMBER=${HUDKATA_DISPLAY:-99}
export DISPLAY=":$DISPLAY_NUMBER"
Xvfb "$DISPLAY" -screen 0 1920x1080x24 +extension Composite +extension RANDR -nolisten tcp \
    >"$LOGS/xvfb.log" 2>&1 &
xvfb=$!
cleanup() { kill "$xvfb" 2>/dev/null || true; }
trap cleanup EXIT INT TERM
# Up when it answers (each wait has a deadline: docs/process/testing.md, "The rules").
i=0
until xdpyinfo >/dev/null 2>&1; do
    i=$((i + 1)); [ $i -le 100 ] || { echo "linux-session.sh: Xvfb didn't start" >&2; cat "$LOGS/xvfb.log" >&2; exit 1; }
    sleep 0.1
done
WM=${HUDKATA_WM:-kwin}
case $WM in
kwin | muffin | xfwm4 | marco | openbox) ;;
*) echo "linux-session.sh: HUDKATA_WM is kwin, muffin, xfwm4, marco or openbox, not $WM" >&2; exit 2 ;;
esac
# The window manager, in a D-Bus session of its own, with the command; up when it names itself the
# window manager (_NET_SUPPORTING_WM_CHECK, which EWMH has every one of them set).
exec dbus-run-session -- sh -c '
    LOGS=$1 WM=$2; shift 2
    case $WM in
    kwin) KWIN_COMPOSE=O2 kwin_x11 --replace >"$LOGS/kwin.log" 2>&1 & ;;
    # Muffin asks the session its type, which no login manager set here
    muffin) XDG_SESSION_TYPE=x11 muffin --replace >"$LOGS/muffin.log" 2>&1 & ;;
    xfwm4) xfwm4 --replace --compositor=on >"$LOGS/xfwm4.log" 2>&1 & ;;
    marco) marco --replace --composite >"$LOGS/marco.log" 2>&1 & ;;
    openbox) openbox --replace >"$LOGS/openbox.log" 2>&1 & ;;
    esac
    i=0
    until xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q "window id"; do
        i=$((i + 1)); [ $i -le 150 ] || { echo "linux-session.sh: $WM didn'"'"'t start" >&2; cat "$LOGS/$WM.log" >&2; exit 1; }
        sleep 0.1
    done
    echo "linux-session.sh: $WM is the window manager" >&2
    "$@"
' linux-session "$LOGS" "$WM" "$@"
