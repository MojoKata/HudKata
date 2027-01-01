#!/bin/sh
# linux.sh [COMMAND...]: HudKata's Linux tests, on any machine with Docker, as CI's linux,
# linux-mint and appimage-mint jobs run them (A4.1, #54, #59). It builds the test machine's image,
# tagged by what it's made from so a change rebuilds it, and runs in it, with this checkout at
# /work, in an X11 session (scripts/linux-session.sh):
#
#     the workspace's unit tests, then the X11 calls (crates/linux/tests/x11_calls.rs) and HudKata's
#     HUDs end to end (crates/app/tests/linux_huds.rs), their results in linux-results/
#
# or COMMAND, if given (`scripts/linux.sh bash` for a shell in the session). The machine is
# HUDKATA_DISTRO's:
#
#     ubuntu22.04 (the default): tests/linux/Dockerfile, Ubuntu 22.04 with KDE Plasma 5.24's KWin
#     mint27: tests/linux/mint27.Dockerfile, Linux Mint 27 with KDE Plasma 6.6's KWin
#
# The build goes to target/ubuntu-22.04 or target/mint27, apart from the host's; the crates and the
# toolchain are kept between runs in the Docker volumes hudkata-linux-cargo and hudkata-linux-rustup
# (Mint's: hudkata-mint27-cargo and hudkata-mint27-rustup; `docker volume rm` them to start afresh).
# HUDKATA_WM, passed on, names the window manager to run in KWin's place (scripts/linux-session.sh;
# Mint's image has each of them), and HUDKATA_SCALE, passed on too, the desktop's display scale, 1 by
# default (R6.6: at another, 2 say, linux_huds checks HudKata's own windows at it, and only those).
# HUDKATA_XSERVER, passed on, is the X server, `xvfb` by default or `xvnc` (R6.1, R6.2, R6.5: there
# linux_huds lays out two displays and checks HudKata on them, and only that); an Xvnc session's
# logs go to linux-results/two-displays/logs, apart from the others'. With HUDKATA_FUSE=1 the container is given FUSE (the host's /dev/fuse, and the mount it needs), and
# HUDKATA_FUSE=1 is passed on, so packaging/appimage-check.sh opens the AppImage as a desktop does.
set -eu
cd "$(dirname "$0")/.."
case ${HUDKATA_DISTRO:-ubuntu22.04} in
ubuntu22.04)
    DOCKERFILE=tests/linux/Dockerfile PACKAGES=scripts/linux-packages.txt
    TAG=hudkata-linux:$(cat "$DOCKERFILE" "$PACKAGES" | sha256sum | cut -c1-12)
    BUILD_ARGS="" VOLUMES=hudkata-linux TARGET=ubuntu-22.04
    ;;
mint27)
    # Its tester takes this user's uid, so the build's files in the checkout are this user's
    DOCKERFILE=tests/linux/mint27.Dockerfile PACKAGES=scripts/linux-packages-mint27.txt
    TAG=hudkata-linux-mint27:$( (cat "$DOCKERFILE" "$PACKAGES"; id -u) | sha256sum | cut -c1-12)
    BUILD_ARGS="--build-arg UID=$(id -u)" VOLUMES=hudkata-mint27 TARGET=mint27
    ;;
*)
    echo "linux.sh: HUDKATA_DISTRO is ubuntu22.04 or mint27, not $HUDKATA_DISTRO" >&2
    exit 2
    ;;
esac
if ! docker image inspect "$TAG" >/dev/null 2>&1; then
    echo "linux.sh: building $TAG" >&2
    docker build -q $BUILD_ARGS -t "$TAG" -f "$DOCKERFILE" . >/dev/null
fi
if [ $# -eq 0 ]; then
    set -- sh -c 'cargo test --workspace --quiet &&
        cargo test --package hudkata-linux --test x11_calls -- /work/linux-results &&
        cargo test --package hudkata-app --test linux_huds -- /work/linux-results'
fi
LOGS=/work/linux-results/logs
[ "${HUDKATA_XSERVER:-xvfb}" = xvnc ] && LOGS=/work/linux-results/two-displays/logs
tty=""
[ -t 0 ] && tty="-it"
fuse=""
[ "${HUDKATA_FUSE:-0}" = 1 ] &&
    fuse="--device /dev/fuse --cap-add SYS_ADMIN --security-opt apparmor=unconfined -e HUDKATA_FUSE=1"
exec docker run --rm $tty $fuse --init \
    -v "$PWD:/work" \
    -v $VOLUMES-cargo:/home/tester/.cargo/registry \
    -v $VOLUMES-rustup:/home/tester/.rustup \
    -e CARGO_TARGET_DIR=/work/target/$TARGET \
    -e HUDKATA_LINUX_LOGS="$LOGS" \
    -e HUDKATA_XSERVER="${HUDKATA_XSERVER:-xvfb}" \
    -e HUDKATA_WM="${HUDKATA_WM:-kwin}" \
    -e HUDKATA_SCALE="${HUDKATA_SCALE:-1}" \
    "$TAG" scripts/linux-session.sh "$@"
