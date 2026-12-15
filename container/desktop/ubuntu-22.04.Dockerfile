# Ubuntu 22.04, the oldest distribution yal supports, with what the AppImage's Launcher window
# takes from the Host (the list its build writes, *.host-libraries.txt), as a desktop
# installation has it, and what a Bench runs. The tests of a built AppImage open the window in it
# (scripts/check-appimage); nothing of the window itself is installed.
FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# In order: the libraries the AppImage takes from the Host, with Mesa's drivers behind libglvnd;
# the fonts a desktop has; FUSE, which mounts the AppImage; and the Benches.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        libegl1 libgl1 libgbm1 libdrm2 libegl-mesa0 libglx-mesa0 libgl1-mesa-dri \
        libx11-6 libx11-xcb1 libxext6 libxfixes3 libxcb1 libxcb-render0 libxcb-shm0 \
        libwayland-client0 libwayland-cursor0 libwayland-egl1 libwayland-server0 \
        libfontconfig1 libfreetype6 libfribidi0 libharfbuzz0b libexpat1 libelf1 libffi8 \
        libgmp10 libgpg-error0 libcom-err2 libstdc++6 libgcc-s1 zlib1g libzstd1 \
        fonts-dejavu-core \
        fuse3 \
        xvfb i3-wm sway xwayland dbus \
    && rm -rf /var/lib/apt/lists/*

# The test runs as the caller's user ID; the user database gets an entry for it as the container
# starts, for programs that look it up.
RUN chmod a+w /etc/passwd \
    && printf '%s\n' '#!/bin/sh' \
        'if ! getent passwd "$(id -u)" >/dev/null; then' \
        '    echo "user:x:$(id -u):$(id -g)::/tmp:/bin/sh" >>/etc/passwd' \
        'fi' \
        'exec "$@"' >/usr/local/bin/as-caller \
    && chmod 755 /usr/local/bin/as-caller
ENTRYPOINT ["/usr/local/bin/as-caller"]
