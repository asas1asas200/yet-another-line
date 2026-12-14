# yal's build container: Ubuntu 22.04 (glibc 2.35, the oldest C library yal supports) with Rust,
# the musl and Windows targets, and MinGW for the Windows-side programs. scripts/build-container
# makes the base image and builds this one.
FROM yal-base:22.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# A certificate authority to trust as well, for networks with an intercepting proxy; empty
# otherwise.
COPY extra-ca.crt /usr/local/share/ca-certificates/extra-ca.crt
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates curl file g++-mingw-w64-x86-64 gcc-mingw-w64-x86-64 \
        git musl-tools pkg-config xz-utils \
    && if [ ! -s /usr/local/share/ca-certificates/extra-ca.crt ]; then \
        rm /usr/local/share/ca-certificates/extra-ca.crt; fi \
    && update-ca-certificates \
    && rm -rf /var/lib/apt/lists/*

ARG RUST_VERSION=1.97.0
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl --proto '=https' -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain "$RUST_VERSION" \
            --target x86_64-pc-windows-gnu --target x86_64-unknown-linux-musl \
    && chmod -R a+rwX /opt/cargo /opt/rustup
