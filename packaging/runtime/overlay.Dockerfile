# The container that builds ya-line's overlays of the Runtimes it patches (ADR 0009,
# scripts/build-runtime-overlay): the oldest supported distribution's C library, so that an overlay
# runs wherever ya-line runs, and what Wine's configure and a build of its ntdll, its winegstreamer,
# its X11 driver and its common dialogs need: GStreamer's headers, so that winegstreamer's Unix
# library asks for no GStreamer newer than that distribution's, the headers of X and of each library
# the pinned build's X11 driver loads (its X extensions, OpenGL and EGL, Vulkan, xkbregistry), so
# that the driver built here loads the same ones, and D-Bus's, which the common dialogs' Unix
# library loads at run time to reach the desktop's file chooser. Two builds use one toolchain and give the same files: the
# base is pinned by digest, and the packages come from Ubuntu's archive as it was on one day, from
# Ubuntu's snapshot service.
FROM ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb
ARG SNAPSHOT=20261215T000000Z
# The snapshot service answers over HTTPS, and the image has no certificates to check it with
# before it installs any. apt checks every file against the archive's signed index whatever the
# transport, as it does over plain HTTP, which the image's own sources use.
RUN for suite in jammy jammy-updates jammy-security; do \
        echo "deb https://snapshot.ubuntu.com/ubuntu/$SNAPSHOT $suite main universe"; \
    done >/etc/apt/sources.list \
    && echo 'Acquire::https::snapshot.ubuntu.com::Verify-Peer "false";' \
        >/etc/apt/apt.conf.d/50snapshot \
    && apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        bison flex gcc gcc-mingw-w64-i686 gcc-mingw-w64-x86-64 libc6-dev libdbus-1-dev \
        libegl-dev libgl-dev libgstreamer-plugins-base1.0-dev libgstreamer1.0-dev libvulkan-dev \
        libx11-dev \
        libxcomposite-dev libxcursor-dev libxext-dev libxfixes-dev libxi-dev libxinerama-dev \
        libxkbregistry-dev libxrandr-dev libxrender-dev libxxf86vm-dev make patch pkg-config \
        xz-utils \
    && rm -rf /var/lib/apt/lists/*
