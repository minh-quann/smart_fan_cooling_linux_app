#!/usr/bin/env bash
set -euo pipefail

APP_ID="io.github.minh_quann.SmartFanCooling"
BIN_NAME="smart-fan-cooling"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/512x512/apps"

BIN_DEST="$BIN_DIR/$BIN_NAME"
DESKTOP_DEST="$APP_DIR/$APP_ID.desktop"
ICON_DEST="$ICON_DIR/$APP_ID.png"

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
}

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$BIN_DEST" "$DESKTOP_DEST" "$ICON_DEST" "$HOME/.config/autostart/$BIN_NAME.desktop"
    refresh_caches
    echo "Uninstalled $BIN_NAME from $HOME/.local"
    exit 0
fi

cd "$SCRIPT_DIR"
echo "Building release binary..."
cargo build --release

echo "Installing binary, icon, and desktop entry..."
install -Dm755 "target/release/$BIN_NAME" "$BIN_DEST.tmp"
mv -f "$BIN_DEST.tmp" "$BIN_DEST"
install -Dm644 "assets/icons/app_icon.png" "$ICON_DEST"

mkdir -p "$APP_DIR"
sed "s|^Exec=.*|Exec=$BIN_DEST|" "data/$APP_ID.desktop" > "$DESKTOP_DEST"
chmod 644 "$DESKTOP_DEST"

refresh_caches

echo "Installed successfully:"
echo "  Binary:  $BIN_DEST"
echo "  Icon:    $ICON_DEST"
echo "  Desktop: $DESKTOP_DEST"
