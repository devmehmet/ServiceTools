#!/usr/bin/env bash
# Builds the Linux packages (.deb, .rpm, .AppImage) on Ubuntu 22.04 or newer.
# Official release packages are built by GitHub Actions; this is for local builds.
#
#   bash scripts/build-linux.sh               install what is missing, test, build
#   bash scripts/build-linux.sh --skip-tests  build without running the tests
#
# System packages are installed with apt (asks for the sudo password). Rust
# (rustup, ~/.cargo) and Node.js (.build-tools/ in this folder) are installed
# only when a recent enough version is not found.
# Build on the OLDEST Ubuntu you want to support: the packages do not run on
# systems with an older glibc than the build machine.

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Versions come from rust-toolchain.toml and .nvmrc, like in CI.
MIN_RUST="$(sed -n -E 's/^channel *= *"([^"]+)".*/\1/p' rust-toolchain.toml)"
MIN_NODE="20.0.0"
NODE_LINE="latest-v$(tr -dc '0-9' <.nvmrc).x"

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
die() { printf '\nERROR: %s\n' "$*" >&2; exit 1; }
# at_least <have> <want>
at_least() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

SKIP_TESTS=0
for arg in "$@"; do
  case "$arg" in
    --skip-tests) SKIP_TESTS=1 ;;
    *) die "unknown option: $arg" ;;
  esac
done

[ "$(uname -s)" = "Linux" ] || die "this script must run on Linux"
[ "$(id -u)" -ne 0 ] || die "run as a normal user, not with sudo (sudo is used only for apt)"
command -v apt-get >/dev/null || die "apt-get not found; Ubuntu 22.04+ (or Debian 12+) is required"
case "$(uname -m)" in
  x86_64) NODE_ARCH="x64" ;;
  aarch64) NODE_ARCH="arm64" ;;
  *) die "unsupported CPU: $(uname -m)" ;;
esac

step "System packages"
PACKAGES=(
  build-essential curl ca-certificates file xz-utils pkg-config patchelf xdg-utils
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
  libxdo-dev libssl-dev libdbus-1-dev
)
MISSING=()
for p in "${PACKAGES[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || MISSING+=("$p")
done
if [ "${#MISSING[@]}" -gt 0 ]; then
  echo "Installing: ${MISSING[*]}"
  sudo apt-get update
  sudo apt-get install -y "${MISSING[@]}"
else
  echo "All present."
fi

step "Rust (>= $MIN_RUST)"
export PATH="$HOME/.cargo/bin:$PATH"
rust_version() { rustc --version 2>/dev/null | awk '{print $2}' | cut -d- -f1; }
if ! command -v cargo >/dev/null || ! at_least "$(rust_version)" "$MIN_RUST"; then
  if command -v rustup >/dev/null; then
    rustup toolchain install stable --profile minimal
  else
    INSTALLER="$(mktemp)"
    curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$INSTALLER"
    sh "$INSTALLER" -y --profile minimal --no-modify-path
    rm -f "$INSTALLER"
  fi
  export RUSTUP_TOOLCHAIN=stable
  hash -r
fi
at_least "$(rust_version)" "$MIN_RUST" || die "Rust $MIN_RUST or newer is required (found: $(rust_version))"
rustc --version

step "Node.js (>= $MIN_NODE)"
node_ok() { command -v node >/dev/null && command -v npm >/dev/null && at_least "$(node --version | tr -d v)" "$MIN_NODE"; }
# A previous run may have downloaded it already.
if ! node_ok && [ -x .build-tools/node/bin/node ]; then
  export PATH="$PWD/.build-tools/node/bin:$PATH"
  hash -r
fi
if ! node_ok; then
  URL="https://nodejs.org/dist/$NODE_LINE"
  TMP="$(mktemp -d)"
  curl -fsSL "$URL/SHASUMS256.txt" -o "$TMP/SHASUMS256.txt"
  FILE="$(awk '{print $2}' "$TMP/SHASUMS256.txt" | grep -E "^node-v[0-9.]+-linux-$NODE_ARCH\.tar\.xz$" || true)"
  [ -n "$FILE" ] || die "no Node.js download found at $URL"
  curl -fL "$URL/$FILE" -o "$TMP/$FILE"
  (cd "$TMP" && grep " $FILE\$" SHASUMS256.txt | sha256sum -c -) || die "Node.js checksum mismatch"
  rm -rf .build-tools/node
  mkdir -p .build-tools/node
  tar -xJf "$TMP/$FILE" -C .build-tools/node --strip-components=1
  rm -rf "$TMP"
  export PATH="$PWD/.build-tools/node/bin:$PATH"
  hash -r
fi
node_ok || die "Node.js $MIN_NODE or newer is required"
echo "node $(node --version)"

step "npm dependencies"
# "npm ci" also discards a node_modules folder copied from Windows.
(cd ui && npm ci)
npm ci

VERSION="$(node -p 'require("./src-tauri/tauri.conf.json").version')"

if [ "$SKIP_TESTS" -eq 0 ]; then
  step "Tests"
  # tauri needs ui/dist at compile time.
  (cd ui && npm run build)
  cargo test --workspace --locked
fi

step "Building ServiceTools $VERSION"
# The AppImage tools are AppImages themselves; this avoids needing FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
# linuxdeploy ships an old "strip" that fails on libraries of newer distros.
export NO_STRIP="${NO_STRIP:-true}"
npx tauri build -- --locked

step "Done"
BUNDLE="${CARGO_TARGET_DIR:-target}/release/bundle"
for ext in deb rpm AppImage; do
  found="$(find "$BUNDLE" -maxdepth 2 -type f -name "*$VERSION*.$ext" 2>/dev/null || true)"
  [ -n "$found" ] || die "no .$ext package was produced in $BUNDLE"
  printf '%s\n' "$found" | while IFS= read -r f; do
    printf '%s  %s\n' "$(du -h "$f" | cut -f1)" "$(realpath "$f")"
  done
done
