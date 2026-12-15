# Arch Linux, a current rolling distribution, with what the AppImage's Launcher window takes from
# the Host (the list its build writes, *.host-libraries.txt), as a desktop installation has it,
# and what a Bench runs. The tests of a built AppImage open the window in it
# (scripts/check-appimage); nothing of the window itself is installed.
FROM archlinux:latest

ENV LANG=C.UTF-8

# In order: the libraries the AppImage takes from the Host, with Mesa's drivers behind libglvnd;
# the fonts a desktop has; FUSE, which mounts the AppImage; and the Benches. Arch gives sway the
# capability to raise its scheduling priority, which a container does not grant, so that it could
# not start: it is taken away, and sway runs without it.
RUN pacman -Syu --noconfirm --needed \
        mesa libglvnd libdrm \
        libx11 libxext libxfixes libxcb \
        wayland \
        fontconfig freetype2 fribidi harfbuzz expat libelf libffi \
        gmp libgpg-error e2fsprogs gcc-libs zlib zstd \
        ttf-dejavu \
        fuse3 \
        xorg-server-xvfb i3-wm sway xorg-xwayland dbus \
    && pacman -Scc --noconfirm \
    && setcap -r /usr/bin/sway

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
