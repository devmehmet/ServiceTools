# Build environment for the Linux packages, used by scripts/build-linux-docker.sh.
# Ubuntu 22.04 on purpose: packages built here run on 22.04 and newer (glibc).
FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive
# Same list as scripts/build-linux.sh, plus sudo (that script checks packages with dpkg).
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential curl ca-certificates file xz-utils pkg-config patchelf xdg-utils \
      libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
      libxdo-dev libssl-dev libdbus-1-dev sudo \
 && rm -rf /var/lib/apt/lists/*

# Node.js major version from .nvmrc (passed in by build-linux-docker.sh).
ARG NODE_MAJOR=26
RUN set -eu; cd /tmp; \
    url="https://nodejs.org/dist/latest-v${NODE_MAJOR}.x"; \
    curl -fsSL "$url/SHASUMS256.txt" -o SHASUMS256.txt; \
    file="$(awk '{print $2}' SHASUMS256.txt | grep -E '^node-v[0-9.]+-linux-x64\.tar\.xz$')"; \
    curl -fsSLO "$url/$file"; \
    grep " $file\$" SHASUMS256.txt | sha256sum -c -; \
    mkdir -p /opt/node; tar -xJf "$file" -C /opt/node --strip-components=1; \
    rm -f "$file" SHASUMS256.txt
ENV PATH=/opt/node/bin:$PATH

# build-linux.sh refuses to run as root.
RUN useradd -m builder && echo 'builder ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/builder
USER builder

# Rust toolchain from rust-toolchain.toml (passed in by build-linux-docker.sh).
ARG RUST_TOOLCHAIN=stable
RUN curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain "$RUST_TOOLCHAIN" --no-modify-path \
 && mkdir -p /home/builder/.cargo/registry /home/builder/.cargo/git /home/builder/src/target
ENV PATH=/home/builder/.cargo/bin:$PATH
WORKDIR /home/builder
