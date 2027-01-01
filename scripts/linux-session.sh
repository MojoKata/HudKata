#!/bin/sh
# linux-session.sh COMMAND...: runs COMMAND in an X11 session like the first Linux target's (A4.1,
# #54): a virtual display (Xvfb, 1920 x 1080, with the Composite extension), a D-Bus session, and KWin
# on X11, compositing, as KDE Plasma 5.24 has it on Ubuntu 22.04. Exits with COMMAND's status.
# HUDKATA_WM names another window manager that follows EWMH (R1.1) to run in KWin's place:
# `muffin` (Cinnamon's, Linux Mint's own desktop), `xfwm4` (Xfce's) or `marco` (MATE's), each
# compositing, or `openbox`, which doesn't. HUDKATA_SCALE (default 1) is the desktop's display scale
# (R6.6): another, 2 say, is set before the window manager starts as KDE, GNOME and Cinnamon set it,
# `Xft.dpi` (96 times it) among the root window's X resources (RESOURCE_MANAGER), and again once
# it's up if it cleared them, as KWin 6.6 does as it starts, and is passed on to
# COMMAND. The window manager's log goes to $HUDKATA_LINUX_LOGS (default: ./linux-logs), for when a
# test fails. HUDKATA_XSERVER=xvnc makes the virtual display TigerVNC's Xvnc in Xvfb's place, 3840 x
# 1080, room for two displays of 1920 x 1080 side by side, one screen until a test lays them out as a
# VNC viewer does (crates/app/tests/linux_huds.rs; #128): each screen an output of RandR's, with a
# CRTC, as a desktop's displays are. Its VNC port, 5900 and the display's number, is on the loopback
# only, with no password. The session's X server is its own: one that can't start (another X server
# holds the display) is an error, never that other server, and it's stopped as the session ends.
#
# The packages it needs are scripts/linux-packages.txt: CI's Ubuntu 22.04 runner installs them, and
# tests/linux/Dockerfile's image has them (scripts/linux.sh runs this in it).
set -eu
[ $# -ge 1 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
LOGS=${HUDKATA_LINUX_LOGS:-linux-logs}
mkdir -p "$LOGS"
DISPLAY_NUMBER=${HUDKATA_DISPLAY:-99}
export DISPLAY=":$DISPLAY_NUMBER"
# It says itself when it takes connections (-displayfd: it writes its display's number to fd 3).
READY="$LOGS/xvfb.ready"
rm -f "$READY"
case ${HUDKATA_XSERVER:-xvfb} in
xvfb)
    Xvfb "$DISPLAY" -displayfd 3 -screen 0 1920x1080x24 +extension Composite +extension RANDR \
        -nolisten tcp 3>"$READY" >"$LOGS/xvfb.log" 2>&1 &
    ;;
xvnc)
    XVNC=$(command -v Xtigervnc || command -v Xvnc) ||
        { echo "linux-session.sh: no Xvnc (tigervnc-standalone-server)" >&2; exit 1; }
    "$XVNC" "$DISPLAY" -displayfd 3 -geometry 3840x1080 -depth 24 -SecurityTypes=None -localhost=1 \
        -rfbport=$((5900 + DISPLAY_NUMBER)) +extension Composite +extension RANDR -nolisten tcp \
        3>"$READY" >"$LOGS/xvfb.log" 2>&1 &
    ;;
*) echo "linux-session.sh: HUDKATA_XSERVER is xvfb or xvnc, not $HUDKATA_XSERVER" >&2; exit 2 ;;
esac
xvfb=$!
# Whether it runs: there, and not ended waiting to be reaped (a zombie still answers kill -0).
running() { [ -r "/proc/$xvfb/stat" ] && ! grep -q '^[0-9]* ([^)]*) [ZX]' "/proc/$xvfb/stat"; }
cleanup() { kill "$xvfb" 2>/dev/null || true; wait "$xvfb" 2>/dev/null || true; }
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# Up when it says so (each wait has a deadline: docs/process/testing.md, "The rules"). Only this
# X server writes that file, so a server left on the display by another session is never taken for it;
# this one then ends as it starts, on the display's lock, and that's the error.
i=0
until [ -s "$READY" ]; do
    running || { echo "linux-session.sh: the X server ended as it started" >&2; cat "$LOGS/xvfb.log" >&2; exit 1; }
    i=$((i + 1)); [ $i -le 100 ] || { echo "linux-session.sh: the X server didn't start" >&2; cat "$LOGS/xvfb.log" >&2; exit 1; }
    sleep 0.1
done
WM=${HUDKATA_WM:-kwin}
case $WM in
kwin | muffin | xfwm4 | marco | openbox) ;;
*) echo "linux-session.sh: HUDKATA_WM is kwin, muffin, xfwm4, marco or openbox, not $WM" >&2; exit 2 ;;
esac
# The desktop's scale, as Xft.dpi: none set at 1, as a desktop at 1 has none either.
SCALE=${HUDKATA_SCALE:-1}
case $SCALE in
'' | *[!0-9.]* | *.*.* | .*) echo "linux-session.sh: HUDKATA_SCALE is a number, 2 say, not $SCALE" >&2; exit 2 ;;
esac
export HUDKATA_SCALE="$SCALE"
if [ "$SCALE" != 1 ]; then
    dpi=$(awk -v s="$SCALE" 'BEGIN { printf "%d", 96 * s + 0.5 }')
    xprop -root -f RESOURCE_MANAGER 8s -set RESOURCE_MANAGER "$(printf 'Xft.dpi:\t%s' "$dpi")"
    echo "linux-session.sh: the desktop's scale is $SCALE (Xft.dpi: $dpi)" >&2
    export HUDKATA_DPI="$dpi"
fi
# The window manager, in a D-Bus session of its own, with the command; up when it names itself the
# window manager (_NET_SUPPORTING_WM_CHECK, which EWMH has every one of them set). Run as a child, not
# exec'd, so the trap stops Xvfb once it ends: exec'd, no trap ran, and on CI's runner, where no
# container ends with the session, every later session ran on the first one's Xvfb.
status=0
dbus-run-session -- sh -c '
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
    # The scale as the window manager left it: one that rewrites the X resources as it starts drops
    # Xft.dpi, which is then set again, so the session is at the scale asked.
    if [ "${HUDKATA_SCALE:-1}" != 1 ]; then
        echo "linux-session.sh: with $WM up, RESOURCE_MANAGER is: $(xprop -root RESOURCE_MANAGER 2>&1)" >&2
        if ! xprop -root RESOURCE_MANAGER 2>/dev/null | grep -q "Xft.dpi"; then
            xprop -root -f RESOURCE_MANAGER 8s -set RESOURCE_MANAGER "$(printf "Xft.dpi:\t%s" "$HUDKATA_DPI")"
            echo "linux-session.sh: set again: $(xprop -root RESOURCE_MANAGER 2>&1)" >&2
        fi
    fi
    "$@"
' linux-session "$LOGS" "$WM" "$@" || status=$?
exit "$status"
