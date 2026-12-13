# Shared helpers for the build scripts. Source it; do not run it.
# shellcheck shell=bash

# Repository root (this file lives in scripts/lib/).
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
info() { printf '%s\n' "$*"; }
warn() { printf '\033[33m%s\033[0m\n' "$*" >&2; }
die() { printf '\n\033[31mERROR: %s\033[0m\n' "$*" >&2; exit 1; }

# host_os -> windows | linux | macos | unknown
host_os() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) echo windows ;;
    Linux) echo linux ;;
    Darwin) echo macos ;;
    *) echo unknown ;;
  esac
}

# rust_toolchain -> the channel pinned in rust-toolchain.toml.
rust_toolchain() { sed -n -E 's/^channel *= *"([^"]+)".*/\1/p' "$ROOT/rust-toolchain.toml"; }

# node_major -> the Node.js major version in .nvmrc.
node_major() { tr -dc '0-9' <"$ROOT/.nvmrc"; }
