#!/usr/bin/env bash
# Builds a release binary and installs it for the current user:
#   ~/.local/bin/pob-redesign
#   ~/.local/share/applications/io.github.PathOfBuildingReDesign.desktop
#   ~/.local/share/icons/hicolor/scalable/apps/io.github.PathOfBuildingReDesign.svg
#
# The binary reads the engine from this checkout (fork/PathOfBuilding-PoE2),
# so keep the repository where it is, or set POB_ENGINE_DIR.
# Run with --uninstall to remove those files again.
set -euo pipefail

APP_ID=io.github.PathOfBuildingReDesign
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
DESKTOP="$DATA_DIR/applications/$APP_ID.desktop"
ICON="$DATA_DIR/icons/hicolor/scalable/apps/$APP_ID.svg"

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -fv "$BIN_DIR/pob-redesign" "$DESKTOP" "$ICON"
    exit 0
fi

if [[ ! -f "$ROOT/fork/PathOfBuilding-PoE2/src/GameVersions.lua" ]]; then
    echo "Fetching the Path of Building engine (git submodule)…"
    git -C "$ROOT" submodule update --init
fi

cargo build --release --manifest-path "$ROOT/app/Cargo.toml"

install -Dm755 "$ROOT/app/target/release/pob-redesign" "$BIN_DIR/pob-redesign"
install -Dm644 "$ROOT/app/data/$APP_ID.desktop" "$DESKTOP"
install -Dm644 "$ROOT/app/data/icons/hicolor/scalable/apps/$APP_ID.svg" "$ICON"

# Point the launcher at the installed binary even if ~/.local/bin isn't on PATH.
sed -i "s|^Exec=.*|Exec=$BIN_DIR/pob-redesign|" "$DESKTOP"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$DATA_DIR/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf "$DATA_DIR/icons/hicolor" || true

echo "Installed. Find \"Path of Building reDESiGN\" in your app launcher."
