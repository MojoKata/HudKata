#!/bin/sh
# linux.sh [COMMAND...]: HudKata's Linux tests, on any machine with Docker, as CI's linux job runs
# them (A4.1, #54). It builds tests/linux/Dockerfile's image (Ubuntu 22.04, KWin on X11, KWrite,
# Rust), tagged by what it's made from so a change rebuilds it, and runs in it, with this checkout at
# /work, in an X11 session (scripts/linux-session.sh):
#
#     the workspace's unit tests, then the X11 calls (crates/linux/tests/x11_calls.rs) and HudKata's
#     HUDs end to end (crates/app/tests/linux_huds.rs), their results in linux-results/
#
# or COMMAND, if given (`scripts/linux.sh bash` for a shell in the session). The build goes to
# target/ubuntu-22.04, apart from the host's; the crates and the toolchain are kept between runs in
# the Docker volumes hudkata-linux-cargo and hudkata-linux-rustup (`docker volume rm` them to start
# afresh).
set -eu
cd "$(dirname "$0")/.."
TAG=hudkata-linux:$(cat tests/linux/Dockerfile scripts/linux-packages.txt | sha256sum | cut -c1-12)
if ! docker image inspect "$TAG" >/dev/null 2>&1; then
    echo "linux.sh: building $TAG" >&2
    docker build -q -t "$TAG" -f tests/linux/Dockerfile . >/dev/null
fi
if [ $# -eq 0 ]; then
    set -- sh -c 'cargo test --workspace --quiet &&
        cargo test --package hudkata-linux --test x11_calls -- /work/linux-results &&
        cargo test --package hudkata-app --test linux_huds -- /work/linux-results'
fi
tty=""
[ -t 0 ] && tty="-it"
exec docker run --rm $tty --init \
    -v "$PWD:/work" \
    -v hudkata-linux-cargo:/home/tester/.cargo/registry \
    -v hudkata-linux-rustup:/home/tester/.rustup \
    -e CARGO_TARGET_DIR=/work/target/ubuntu-22.04 \
    -e HUDKATA_LINUX_LOGS=/work/linux-results/logs \
    "$TAG" scripts/linux-session.sh "$@"
