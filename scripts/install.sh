#!/usr/bin/env bash
# Eigenform one-command installer (build from source).
#
#   curl -fsSL https://raw.githubusercontent.com/AminMemariani/eigenform/main/scripts/install.sh | bash
#   # or, inside a clone:
#   ./scripts/install.sh [--prefix DIR] [--no-app] [--cli-only] [--yes]
#
# What it does:
#   1. checks for Rust (rustup) and Node.js ≥ 20, and Linux WebKitGTK packages;
#      it never installs them silently — it prints the exact command and asks first
#   2. clones the repository if not already inside it
#   3. installs JS dependencies and builds the desktop app in release mode
#   4. macOS: copies Eigenform.app to ~/Applications (or --prefix)
#      Linux: installs the .deb with apt (asks for sudo) or copies the AppImage to ~/.local/bin
#   5. installs the headless `eigenform` CLI into ~/.cargo/bin
set -euo pipefail

REPO_URL="https://github.com/AminMemariani/eigenform.git"
PREFIX=""
BUILD_APP=1
ASSUME_YES=0

while [ $# -gt 0 ]; do
  case "$1" in
    --prefix=*) PREFIX="${1#*=}" ;;
    --prefix) shift; PREFIX="${1:-}" ;;
    --no-app|--cli-only) BUILD_APP=0 ;;
    --yes|-y) ASSUME_YES=1 ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
  shift
done

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
info() { printf '  \033[36m•\033[0m %s\n' "$*"; }
fail() { printf '\033[31merror:\033[0m %s\n' "$*" >&2; exit 1; }
confirm() {
  [ "$ASSUME_YES" = 1 ] && return 0
  [ -t 0 ] || [ -e /dev/tty ] || return 1
  printf '%s [y/N] ' "$1"; read -r reply < /dev/tty || return 1
  [[ "$reply" =~ ^[Yy]$ ]]
}

OS="$(uname -s)"
bold "Eigenform installer ($OS $(uname -m))"

# ---------------------------------------------------------------- prerequisites
if ! command -v cargo >/dev/null 2>&1; then
  [ -x "$HOME/.cargo/bin/cargo" ] && export PATH="$HOME/.cargo/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  info "Rust is not installed. Official installer: https://rustup.rs"
  if confirm "Install Rust now with rustup (no root needed)?"; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    export PATH="$HOME/.cargo/bin:$PATH"
  else
    fail "Rust is required. Install it from https://rustup.rs and re-run."
  fi
fi
info "Rust: $(rustc --version)"

if [ "$BUILD_APP" = 1 ]; then
  command -v node >/dev/null 2>&1 || fail "Node.js ≥ 20 is required for the desktop app (https://nodejs.org, or: brew install node). Use --cli-only to skip the app."
  NODE_MAJOR="$(node -p 'process.versions.node.split(".")[0]')"
  [ "$NODE_MAJOR" -ge 20 ] || fail "Node.js ≥ 20 required, found $(node --version)."
  info "Node: $(node --version)"

  if [ "$OS" = "Linux" ]; then
    if command -v dpkg >/dev/null 2>&1; then
      NEEDED="libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev"
      MISSING=""
      for p in $NEEDED; do dpkg -s "$p" >/dev/null 2>&1 || MISSING="$MISSING $p"; done
      if [ -n "$MISSING" ]; then
        info "Missing system packages:$MISSING"
        if confirm "Run: sudo apt-get install -y$MISSING ?"; then
          sudo apt-get update && sudo apt-get install -y $MISSING
        else
          fail "Install the packages above and re-run (see https://v2.tauri.app/start/prerequisites/)."
        fi
      fi
    else
      info "Non-Debian distribution: make sure WebKitGTK 4.1 and its dev headers are installed (https://v2.tauri.app/start/prerequisites/)."
    fi
  elif [ "$OS" = "Darwin" ]; then
    xcode-select -p >/dev/null 2>&1 || fail "Xcode Command Line Tools are required: run 'xcode-select --install' and re-run."
  fi
fi

# ---------------------------------------------------------------- source
if [ -f Cargo.toml ] && grep -q eigenform-kernel Cargo.toml 2>/dev/null; then
  SRC="$(pwd)"
elif [ -f "$(dirname "$0")/../Cargo.toml" ] && grep -q eigenform-kernel "$(dirname "$0")/../Cargo.toml"; then
  SRC="$(cd "$(dirname "$0")/.." && pwd)"
else
  SRC="${EIGENFORM_SRC:-$HOME/.local/src/eigenform}"
  if [ -d "$SRC/.git" ]; then
    info "Updating $SRC"; git -C "$SRC" pull --ff-only
  else
    info "Cloning into $SRC"; mkdir -p "$(dirname "$SRC")"; git clone --depth 1 "$REPO_URL" "$SRC"
  fi
fi
cd "$SRC"
info "Source: $SRC"

# ---------------------------------------------------------------- CLI
bold "Building the headless CLI"
cargo install --path crates/eigenform-cli --locked --quiet
info "Installed: $(command -v eigenform || echo "$HOME/.cargo/bin/eigenform")"

[ "$BUILD_APP" = 1 ] || { bold "Done (CLI only). Try: eigenform eval '0.1 + 0.2' --mode exact"; exit 0; }

# ---------------------------------------------------------------- desktop app
bold "Building the desktop app (first build takes a few minutes)"
NODE_ENV=development npm ci --include=dev --no-audit --no-fund
case "$OS" in
  Darwin)
    npm run tauri build -- --bundles app
    APP="target/release/bundle/macos/Eigenform.app"
    DEST="${PREFIX:-$HOME/Applications}"
    mkdir -p "$DEST"
    rm -rf "$DEST/Eigenform.app"
    cp -R "$APP" "$DEST/"
    # Locally built apps are not quarantined, but clear the flag in case the tree was downloaded.
    xattr -dr com.apple.quarantine "$DEST/Eigenform.app" 2>/dev/null || true
    bold "Installed $DEST/Eigenform.app"
    info "Open it with: open \"$DEST/Eigenform.app\""
    ;;
  Linux)
    if command -v dpkg >/dev/null 2>&1 && confirm "Install the .deb package system-wide (sudo)?"; then
      npm run tauri build -- --bundles deb
      DEB="$(ls target/release/bundle/deb/*.deb | head -1)"
      sudo apt-get install -y "./$DEB"
      bold "Installed $DEB — launch 'Eigenform' from your applications menu"
    else
      npm run tauri build -- --bundles appimage
      IMG="$(ls target/release/bundle/appimage/*.AppImage | head -1)"
      DEST="${PREFIX:-$HOME/.local/bin}"
      mkdir -p "$DEST"; cp "$IMG" "$DEST/eigenform-app"; chmod +x "$DEST/eigenform-app"
      bold "Installed $DEST/eigenform-app"
    fi
    ;;
  *)
    fail "Unsupported OS for this script: $OS. On Windows, follow the manual steps in the README."
    ;;
esac
bold "Done. Click “Try a quantum example” on the welcome screen to check everything works."
