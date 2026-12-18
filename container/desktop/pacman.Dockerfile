# A distribution's default desktop installation, for the Fresh-install runs and the AppImage's
# window tests (container/desktop/images, docs/fresh-install.md): its desktop packages, then what a
# Bench runs and what ya-line needs beyond the desktop, which the list names.
# scripts/build-desktop-image passes the arguments.
ARG BASE
FROM ${BASE}

ARG DESKTOP
ARG BENCH
ARG YA_LINE
ENV LANG=C.UTF-8

# Arch gives sway the capability to raise its scheduling priority, which a container does not
# grant, so that it could not start: it is taken away, and sway runs without it.
# The desktop's packages are recorded before anything else comes in, so that a run can tell what
# the desktop has from what a Bench brings (/usr/local/share/ya-line-desktop).
RUN pacman -Syu --noconfirm --needed ${DESKTOP} \
    && mkdir -p /usr/local/share/ya-line-desktop \
    && pacman -Qq | sort -u >/usr/local/share/ya-line-desktop/desktop-packages \
    && printf '%s\n' ${YA_LINE} >/usr/local/share/ya-line-desktop/ya-line-packages \
    && pacman -S --noconfirm --needed ${BENCH} ${YA_LINE} \
    && pacman -Scc --noconfirm \
    && setcap -r /usr/bin/sway

# Programs run as the user YA_LINE_UID and YA_LINE_GID name. The entry point, run as root, gives
# that user an entry in the user database, for programs that look it up, then runs the command as
# that user with no other group: the database stays root's alone to change.
RUN printf '%s\n' '#!/bin/sh' \
        'set -eu' \
        'uid=${YA_LINE_UID:?YA_LINE_UID names the user to run as}' \
        'gid=${YA_LINE_GID:-$uid}' \
        'unset YA_LINE_UID YA_LINE_GID' \
        'if ! getent passwd "$uid" >/dev/null; then' \
        '    echo "user:x:$uid:$gid::/tmp:/bin/sh" >>/etc/passwd' \
        'fi' \
        'export HOME=/tmp' \
        'exec setpriv --reuid="$uid" --regid="$gid" --clear-groups -- "$@"' \
        >/usr/local/bin/as-caller \
    && chmod 755 /usr/local/bin/as-caller
ENTRYPOINT ["/usr/local/bin/as-caller"]
