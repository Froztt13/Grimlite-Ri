#!/usr/bin/env bash
# Installs Grimlite Ri (and/or Grimlite Ri Headless) desktop launcher entries and icons
# for the current user (no root required). Run from the extracted release folder.
# Use `--uninstall` to remove the installed launcher entries and icons.
set -Eeuo pipefail

HERE="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS_DIR="$DATA_DIR/applications"
ICONS_DIR="$DATA_DIR/icons/hicolor"

refresh_caches() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS_DIR" || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$ICONS_DIR" || true
}

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f \
        "$APPS_DIR/grimlite-ri.desktop" \
        "$APPS_DIR/grimlite-headless.desktop" \
        "$ICONS_DIR/256x256/apps/grimlite-ri.png" \
        "$ICONS_DIR/512x512/apps/grimlite-ri.png"
    refresh_caches
    echo "Removed Grimlite Ri desktop entries and icons."
    exit 0
fi

INSTALLED_ANY=0
mkdir -p "$APPS_DIR" "$ICONS_DIR/256x256/apps" "$ICONS_DIR/512x512/apps"

if [[ -f "$HERE/grimlite-icon-256.png" ]]; then
    install -m 644 "$HERE/grimlite-icon-256.png" "$ICONS_DIR/256x256/apps/grimlite-ri.png"
fi
if [[ -f "$HERE/grimlite-icon-512.png" ]]; then
    install -m 644 "$HERE/grimlite-icon-512.png" "$ICONS_DIR/512x512/apps/grimlite-ri.png"
fi

install_entry() {
    local bin_name="$1"
    local desktop_file="$2"
    local exec_args="$3"

    if [[ -x "$HERE/$bin_name" && -f "$HERE/$desktop_file" ]]; then
        sed \
            -e "s|^Exec=.*|Exec=\"$HERE/$bin_name\"${exec_args}|" \
            -e "/^Path=/d" \
            "$HERE/$desktop_file" > "$APPS_DIR/$desktop_file"
        printf 'Path=%s\n' "$HERE" >> "$APPS_DIR/$desktop_file"
        chmod 644 "$APPS_DIR/$desktop_file"
        echo "Installed $APPS_DIR/$desktop_file"
        INSTALLED_ANY=1
    fi
}

install_entry "grimlite-ri" "grimlite-ri.desktop" " %u"
install_entry "grimlite-headless" "grimlite-headless.desktop" ""

if [[ "$INSTALLED_ANY" -eq 0 ]]; then
    echo "Error: Neither grimlite-ri nor grimlite-headless executable was found next to this script." >&2
    exit 1
fi

refresh_caches
echo "Grimlite Ri added to your application menu. If you move this folder, re-run ./install-desktop.sh."
