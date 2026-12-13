#!/usr/bin/env bash
# Builds the Linux packages (.deb, .rpm, .AppImage) in an Ubuntu 22.04 Docker container,
# so they can be made on Windows (Docker Desktop), macOS or any machine with Docker.
# Official release packages are built by GitHub Actions; this is for local testing.
#
#   bash scripts/build-linux-docker.sh [git-ref]     default ref: HEAD
#
# The container builds a clean copy of the committed source at <git-ref> (uncommitted
# changes are NOT included), so the local node_modules and target folders are untouched.
# Output: target/release/bundle/linux/
# The first run builds the "servicetools-linux-builder" image (a few minutes); downloaded
# crates and build output are kept in the "servicetools-cargo" and "servicetools-target"
# volumes, so later runs are incremental.

set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"

REF="${1:-HEAD}"
IMAGE="servicetools-linux-builder"

command -v docker >/dev/null || die "docker not found (is Docker Desktop installed?)"
docker info >/dev/null 2>&1 || die "Docker is not running; start Docker Desktop"
git -C "$ROOT" rev-parse -q --verify "$REF^{commit}" >/dev/null || die "git ref not found: $REF"

VERSION="$(git -C "$ROOT" show "$REF:src-tauri/tauri.conf.json" | grep -m1 '"version"' | sed -E 's/.*"([^"]+)",?$/\1/')"
OUT="$ROOT/target/release/bundle/linux"
WORK="$ROOT/target/linux-docker"

step "Docker image ($IMAGE)"
# Cached layers make this quick after the first time.
docker build -q -t "$IMAGE" \
  --build-arg "RUST_TOOLCHAIN=$(rust_toolchain)" \
  --build-arg "NODE_MAJOR=$(node_major)" \
  -f "$ROOT/scripts/docker/linux-builder.Dockerfile" "$ROOT/scripts/docker" >/dev/null
info "Ready."

step "Source: $REF (ServiceTools $VERSION)"
rm -rf "$WORK"
mkdir -p "$WORK" "$OUT"
git -C "$ROOT" archive --format=tar -o "$WORK/src.tar" "$REF"

step "Linux build (in the container)"
# Docker on Windows wants a Windows path for the bind mount; keep Git Bash from rewriting /work.
mount_src="$WORK"
[ "$(host_os)" = windows ] && mount_src="$(cygpath -w "$WORK")"
MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$mount_src:/work" \
  -v servicetools-cargo:/home/builder/.cargo/registry \
  -v servicetools-target:/home/builder/src/target \
  "$IMAGE" bash -euc '
    mkdir -p ~/src && tar -xf /work/src.tar -C ~/src && cd ~/src
    bash scripts/build-linux.sh --skip-tests
    mkdir -p /work/out
    find target/release/bundle -maxdepth 2 -type f \( -name "*.deb" -o -name "*.rpm" -o -name "*.AppImage" \) -exec cp {} /work/out/ \;
  '

step "Linux packages"
found=0
for f in "$WORK"/out/*; do
  [ -f "$f" ] || continue
  case "$f" in *"$VERSION"*) ;; *) continue ;; esac
  cp -f "$f" "$OUT/"
  dest="$OUT/$(basename "$f")"
  printf '%6s  %s\n' "$(du -h "$dest" | cut -f1)" "$([ "$(host_os)" = windows ] && cygpath -w "$dest" || echo "$dest")"
  found=1
done
rm -rf "$WORK"
[ "$found" -eq 1 ] || die "the container produced no packages"
