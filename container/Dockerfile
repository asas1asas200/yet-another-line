# ya-line's build container: Ubuntu 22.04 (glibc 2.35, the oldest C library ya-line supports) with
# Rust, the musl and Windows targets, MinGW for the Windows-side programs, and what the AppImage is
# built with: WebKitGTK, Node.js, and pinned AppImage tools. scripts/build-container makes the base
# image and builds this one.
FROM ya-line-base:22.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# A certificate authority to trust as well, for networks with an intercepting proxy; empty
# otherwise.
COPY extra-ca.crt /usr/local/share/ca-certificates/extra-ca.crt
# In order: building (Rust's C toolchain, musl for the static ya-line, MinGW for Windows programs);
# the Launcher window's libraries, whose copies the AppImage carries; what the GTK plugin of
# linuxdeploy runs and asks pkg-config about. The packages have no fixed versions; the day they were
# taken is written down for the release check, which says it.
RUN apt-get update \
    && apt-get upgrade -y \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates curl file g++-mingw-w64-x86-64 gcc-mingw-w64-x86-64 \
        git musl-tools pkg-config xz-utils \
        libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
        libglib2.0-bin libgirepository1.0-dev desktop-file-utils \
    && if [ ! -s /usr/local/share/ca-certificates/extra-ca.crt ]; then \
        rm /usr/local/share/ca-certificates/extra-ca.crt; fi \
    && update-ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && date -u +%F >/etc/ya-line-packages

ARG NODE_VERSION=22.24.0
ARG NODE_SHA256=d97f6cf3dcda8aac8401ffc168b0e6b6debb387a10816752e40e4bc88de33fa2
RUN curl -fsSL -o /tmp/node.tar.xz \
        "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-linux-x64.tar.xz" \
    && echo "$NODE_SHA256  /tmp/node.tar.xz" | sha256sum -c - \
    && tar -C /usr/local --strip-components=1 -xJf /tmp/node.tar.xz \
    && rm /tmp/node.tar.xz

ARG RUST_VERSION=1.100.1
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl --proto '=https' -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain "$RUST_VERSION" \
            --target x86_64-pc-windows-gnu --target x86_64-unknown-linux-musl \
    && chmod -R a+rwX /opt/cargo /opt/rustup

# The AppImage tools, each a fixed release checked against its checksum, so that a build today
# and one next year use the same ones (docs/appimage.md): linuxdeploy, which gathers the
# libraries; the GTK plugin of Tauri's fork, which adds GTK's modules and makes WebKit find its
# helper programs inside the AppImage; appimagetool, which makes the image; and the AppImage
# runtime it puts in front, given to it so that it downloads nothing. The two tools are AppImages
# themselves, unpacked here so that they run without FUSE.
ARG LINUXDEPLOY_RELEASE=1-alpha-20251107-1
ARG LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
ARG GTK_PLUGIN_COMMIT=dda522bce37387f1b853d9095713bfaa924c8423
ARG GTK_PLUGIN_SHA256=7804c9eef13e59bf2783aad9882ef9db8f3f3f9e8d631874b1d348d550a3693f
ARG APPIMAGETOOL_RELEASE=1.9.1
ARG APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
ARG APPIMAGE_RUNTIME_RELEASE=20251108
ARG APPIMAGE_RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
RUN mkdir -p /opt/appimage && cd /opt/appimage \
    && releases=https://github.com/linuxdeploy/linuxdeploy/releases/download \
    && curl -fsSL -o linuxdeploy.AppImage \
        "$releases/$LINUXDEPLOY_RELEASE/linuxdeploy-x86_64.AppImage" \
    && plugin=https://raw.githubusercontent.com/tauri-apps/linuxdeploy-plugin-gtk \
    && curl -fsSL -o linuxdeploy-plugin-gtk.sh \
        "$plugin/$GTK_PLUGIN_COMMIT/linuxdeploy-plugin-gtk.sh" \
    && releases=https://github.com/AppImage/appimagetool/releases/download \
    && curl -fsSL -o appimagetool.AppImage \
        "$releases/$APPIMAGETOOL_RELEASE/appimagetool-x86_64.AppImage" \
    && releases=https://github.com/AppImage/type2-runtime/releases/download \
    && curl -fsSL -o runtime-x86_64 "$releases/$APPIMAGE_RUNTIME_RELEASE/runtime-x86_64" \
    && printf '%s  %s\n' \
        "$LINUXDEPLOY_SHA256" linuxdeploy.AppImage \
        "$GTK_PLUGIN_SHA256" linuxdeploy-plugin-gtk.sh \
        "$APPIMAGETOOL_SHA256" appimagetool.AppImage \
        "$APPIMAGE_RUNTIME_SHA256" runtime-x86_64 \
        | sha256sum -c - \
    && chmod 755 linuxdeploy.AppImage appimagetool.AppImage linuxdeploy-plugin-gtk.sh \
    && ./linuxdeploy.AppImage --appimage-extract >/dev/null && mv squashfs-root linuxdeploy \
    && ./appimagetool.AppImage --appimage-extract >/dev/null && mv squashfs-root appimagetool \
    && rm linuxdeploy.AppImage appimagetool.AppImage \
    && ln -s /opt/appimage/linuxdeploy/AppRun /usr/local/bin/linuxdeploy \
    && ln -s /opt/appimage/appimagetool/AppRun /usr/local/bin/appimagetool \
    && ln -s /opt/appimage/linuxdeploy-plugin-gtk.sh /usr/local/bin/linuxdeploy-plugin-gtk.sh \
    && chmod -R a+rX /opt/appimage
