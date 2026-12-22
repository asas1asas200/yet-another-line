# ya-line's check container: Ubuntu 24.04 with every tool scripts/check uses, for a Host that lacks
# some of them (a distribution without sway, WebKitWebDriver, MinGW or Rust's musl target).
# scripts/check-in-container builds it and runs the check, or any command, in it.
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# In order: building (Rust's C toolchain, musl for the static ya-line, MinGW for Windows programs);
# the Launcher window and the WebDriver that drives it; Benches, with a Wayland terminal, a
# virtual keyboard and a screenshot tool for the tests that type into a native Wayland window or
# look at what sway shows; osslsigncode and openssl, which check the LINE step's certificate and
# signatures as an implementation apart from ya-line's; the distribution's Wine,
# which one Provisioning test runs as a System runtime; the libraries Playwright's Chromium needs;
# fonts for the Launcher's three languages; the Docker client, for the tests that start
# containers through the Host's Docker.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates curl file git musl-tools pkg-config xz-utils \
        gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 gcc-mingw-w64-i686 \
        libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev webkit2gtk-driver \
        xvfb tigervnc-standalone-server i3-wm sway xwayland wayvnc dbus dbus-x11 systemd \
        x11-utils xdotool locales foot wtype grim osslsigncode openssl \
        wine64 \
        libnss3 libatk1.0-0t64 libatk-bridge2.0-0t64 libcups2t64 libxkbcommon0 libxcomposite1 \
        libxdamage1 libxrandr2 libgbm1 libasound2t64 libxshmfence1 \
        fonts-noto-cjk fonts-dejavu-core \
        docker.io \
    && rm -rf /var/lib/apt/lists/*

# The `wine` command, by which ya-line finds a System runtime; the `wine64` package alone has none.
RUN apt-get update \
    && apt-get install -y --no-install-recommends wine \
    && rm -rf /var/lib/apt/lists/*

ARG NODE_VERSION=22.24.0
ARG NODE_SHA256=d97f6cf3dcda8aac8401ffc168b0e6b6debb387a10816752e40e4bc88de33fa2
RUN curl -fsSL -o /tmp/node.tar.xz \
        "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-linux-x64.tar.xz" \
    && echo "$NODE_SHA256  /tmp/node.tar.xz" | sha256sum -c - \
    && tar -C /usr/local --strip-components=1 -xJf /tmp/node.tar.xz \
    && rm /tmp/node.tar.xz

ARG RUST_VERSION=1.100.1
ARG TAURI_DRIVER_VERSION=2.2.0
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl --proto '=https' -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain "$RUST_VERSION" \
            --component clippy --component rustfmt \
            --target x86_64-pc-windows-gnu --target x86_64-unknown-linux-musl \
    && cargo install tauri-driver --version "$TAURI_DRIVER_VERSION" --locked \
    && rm -rf /opt/cargo/registry \
    && mkdir /opt/cargo/registry \
    && chmod -R a+rwX /opt/cargo /opt/rustup

# For watching the Benches of a run from outside the container (scripts/check-in-container):
# socat, a relay that joins a viewer to the VNC server of the newest Bench that has one, and
# noVNC with websockify for a viewer in a web browser.
RUN apt-get update \
    && apt-get install -y --no-install-recommends socat novnc websockify \
    && rm -rf /var/lib/apt/lists/* \
    && printf '%s\n' '#!/bin/sh' \
        'file=$(ls -t "${TMPDIR:-/tmp}"/yb-*/vnc-port 2>/dev/null | head -n 1)' \
        '[ -n "$file" ] || exit 1' \
        'exec socat STDIO "TCP:127.0.0.1:$(cat "$file")"' >/usr/local/bin/bench-vnc-relay \
    && chmod 755 /usr/local/bin/bench-vnc-relay

# FUSE, which mounts an AppImage in the tests of a built one (scripts/check-appimage).
RUN apt-get update \
    && apt-get install -y --no-install-recommends fuse3 \
    && rm -rf /var/lib/apt/lists/*

# Input methods, for the tests that type through them (crates/ya-line/tests/input.rs): fcitx5 and
# ibus, each with its pinyin engine.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        fcitx5 fcitx5-chinese-addons ibus ibus-libpinyin \
    && rm -rf /var/lib/apt/lists/*

# Fonts for the tests of what Wine's processes see (crates/ya-line/tests/fonts.rs): a colour emoji
# font, which they must not see, and a monochrome one, which stands in for Windows' emoji fonts.
RUN apt-get update \
    && apt-get install -y --no-install-recommends fonts-noto-color-emoji fonts-symbola \
    && rm -rf /var/lib/apt/lists/*

# xrdb, for the tests that declare a DPI in the X display's resources
# (crates/ya-line/tests/scale.rs).
RUN apt-get update \
    && apt-get install -y --no-install-recommends x11-xserver-utils \
    && rm -rf /var/lib/apt/lists/*

# For the tests of the Runtime's video-message classes (crates/ya-line/tests/runtime_pinned.rs,
# video_classes.rs): GStreamer's libav plugin, through which Wine decodes H.264 video and AAC sound;
# its ugly plugins' x264enc and its bad plugins' h264parse, with which Wine encodes H.264 video and
# writes it into MP4; and ffmpeg, which makes the small H.264 video the tests read.
RUN apt-get update \
    && apt-get install -y --no-install-recommends gstreamer1.0-libav gstreamer1.0-plugins-ugly \
        gstreamer1.0-plugins-bad ffmpeg \
    && rm -rf /var/lib/apt/lists/*

# sway's own desktop portal, for the test of the capture through it
# (crates/ya-line/tests/screen_capture.rs, `bench::Options::desktop_portal`): the portal's front
# end, xdg-desktop-portal-wlr, which takes pictures with grim, GTK's portal, which sway's
# configuration of the portal gives the rest, and PipeWire, without which wlr's ends as it starts.
RUN apt-get update \
    && apt-get install -y --no-install-recommends xdg-desktop-portal xdg-desktop-portal-wlr \
        xdg-desktop-portal-gtk pipewire \
    && rm -rf /var/lib/apt/lists/*

# The check runs as the caller's user ID, whatever it is, with a home of its own; the user
# database gets an entry for that ID as the container starts, for programs that look it up. This
# stands after every package: one that adds a user takes away again that anyone may write there.
RUN chmod a+w /etc/passwd \
    && install -d -m 1777 /home/check \
    && printf '%s\n' '#!/bin/sh' \
        'if ! getent passwd "$(id -u)" >/dev/null; then' \
        '    echo "check:x:$(id -u):$(id -g)::/home/check:/bin/bash" >>/etc/passwd' \
        'fi' \
        'exec "$@"' >/usr/local/bin/as-caller \
    && chmod 755 /usr/local/bin/as-caller

ENV HOME=/home/check PLAYWRIGHT_BROWSERS_PATH=/home/check/playwright

ENTRYPOINT ["/usr/local/bin/as-caller"]
