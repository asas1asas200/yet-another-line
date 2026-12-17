# Headers the overlay's build needs

`linux/ntsync.h` is the Linux kernel's user-space header for NT synchronization (Linux 6.14 and
later), copied unchanged from the kernel's UAPI headers (as packaged for Linux 7.3). The pinned
Runtime's `ntdll.so` is built with it, so the overlay's is too, although the build container's
kernel headers are older. Its licence is in its first line: GPL-2.0 WITH Linux-syscall-note, which
lets programs use it.
