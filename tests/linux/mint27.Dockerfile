# HudKata's second Linux test machine (A4.1, #59): Linux Mint 27 "Adrien" (Ubuntu 26.04.1 LTS) with
# KDE Plasma 6.6's window manager, KWin, on X11 (kwin-x11, installed on top: Mint has no KDE edition),
# with Breeze's window decoration (kwin-style-breeze), so KWin draws title bars as on a KDE desktop,
# on a virtual display (Xvfb), with KWrite as the test app and Rust to build HudKata. The packages are
# scripts/linux-packages-mint27.txt. scripts/linux.sh builds this image (HUDKATA_DISTRO=mint27) and
# runs the tests in it, here and in CI's linux-mint job.
FROM linuxmintd/mint27-amd64@sha256:20fd3ab57a141f5cbc435086d975ab96f5a89d95a3e0fe0bf3145f520251e791
ENV DEBIAN_FRONTEND=noninteractive
COPY scripts/linux-packages-mint27.txt /tmp/linux-packages.txt
RUN apt-get update \
 && xargs -a /tmp/linux-packages.txt apt-get install -y --no-install-recommends \
 && rm -rf /var/lib/apt/lists/*
# The tester owns the files it writes to the checkout mounted at /work, so it takes the uid of whoever
# runs scripts/linux.sh (1001 on CI's runner); the image's own user, ubuntu, has 1000.
ARG UID=1000
RUN userdel -r ubuntu 2>/dev/null; useradd -m -u "$UID" -s /bin/bash tester
USER tester
ENV PATH=/home/tester/.cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none \
 && mkdir -p /home/tester/.cargo/registry
WORKDIR /work
