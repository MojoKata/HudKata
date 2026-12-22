# HudKata's Linux test machine (A4.1, #54): Ubuntu 22.04 with KDE Plasma 5.24's window manager, KWin,
# on X11, on a virtual display (Xvfb), with KWrite as the test app and Rust to build HudKata. CI's
# Ubuntu 22.04 runner installs the same packages (scripts/linux-session.sh says which) and runs the
# same tests; scripts/linux.sh builds this image and runs them in it, on any machine with Docker.
FROM ubuntu:22.04@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f
ENV DEBIAN_FRONTEND=noninteractive
COPY scripts/linux-packages.txt /tmp/linux-packages.txt
RUN apt-get update \
 && xargs -a /tmp/linux-packages.txt apt-get install -y --no-install-recommends \
 && rm -rf /var/lib/apt/lists/*
RUN useradd -m -s /bin/bash tester
USER tester
ENV PATH=/home/tester/.cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none \
 && mkdir -p /home/tester/.cargo/registry
WORKDIR /work
