#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PROFILE="release"
TARGET="all"
DO_BUILD=1
DO_ARCHIVE=0
DO_RUN=0
VERSION=""

usage() {
    echo "Usage: $0 [--debug|--release] [--target all|app|headless] [--version vX.Y.Z] [--no-build] [--archive] [--run]" >&2
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --release) PROFILE="release" ;;
        --debug) PROFILE="debug" ;;
        --target)
            shift
            TARGET="${1:-}"
            ;;
        --target=*) TARGET="${1#*=}" ;;
        --version)
            shift
            VERSION="${1:-}"
            ;;
        --version=*) VERSION="${1#*=}" ;;
        --no-build) DO_BUILD=0 ;;
        --archive) DO_ARCHIVE=1 ;;
        --run) DO_RUN=1 ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            usage
            exit 1
            ;;
    esac
    shift
done

case "$TARGET" in
    all|app|headless) ;;
    *)
        echo "Error: Invalid --target '$TARGET' (expected all, app, or headless)" >&2
        exit 1
        ;;
esac

if [[ -z "$VERSION" ]]; then
    VERSION="v$(grep -m1 '^version = ' "$ROOT_DIR/Cargo.toml" | cut -d'"' -f2)"
fi

ARCH_RAW="$(uname -m)"
case "$ARCH_RAW" in
    x86_64|amd64) ARCH="x64" ;;
    aarch64|arm64) ARCH="arm64" ;;
    *) ARCH="$ARCH_RAW" ;;
esac

BUILD_APP=0
BUILD_HEADLESS=0
[[ "$TARGET" == "all" || "$TARGET" == "app" ]] && BUILD_APP=1
[[ "$TARGET" == "all" || "$TARGET" == "headless" ]] && BUILD_HEADLESS=1

if [[ "$DO_BUILD" -eq 1 ]]; then
    if [[ "$BUILD_APP" -eq 1 ]]; then
        echo "==> Building grimlite-ri ($PROFILE)..."
        CARGO_ARGS=(
            build -p grimlite-ri
            --manifest-path "$ROOT_DIR/Cargo.toml"
            --no-default-features
            --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen
        )
        [[ "$PROFILE" == "release" ]] && CARGO_ARGS+=(--release)
        cargo "${CARGO_ARGS[@]}"
    fi

    if [[ "$BUILD_HEADLESS" -eq 1 ]]; then
        echo "==> Building grimlite-headless ($PROFILE)..."
        CARGO_ARGS=(
            build -p grimlite-headless
            --manifest-path "$ROOT_DIR/Cargo.toml"
        )
        [[ "$PROFILE" == "release" ]] && CARGO_ARGS+=(--release)
        cargo "${CARGO_ARGS[@]}"
    fi
fi

TARGET_OUT_DIR="$ROOT_DIR/target/$PROFILE"
DIST_DIR="$ROOT_DIR/dist"
APP_STAGE_DIR="$DIST_DIR/linux-$ARCH/$PROFILE/grimlite-ri"
HEADLESS_STAGE_DIR="$DIST_DIR/linux-$ARCH/$PROFILE/grimlite-headless"
LINUX_PKG_DIR="$ROOT_DIR/app/packages/linux"

stage_desktop_assets() {
    local dst="$1"
    local desktop_file="$2"
    cp "$LINUX_PKG_DIR/$desktop_file" "$dst/"
    cp "$LINUX_PKG_DIR/install-desktop.sh" "$dst/"
    chmod +x "$dst/install-desktop.sh"
    cp "$ROOT_DIR/app/assets/grimlite-icon-256.png" "$dst/"
    cp "$ROOT_DIR/app/assets/grimlite-icon-512.png" "$dst/"
    cp "$ROOT_DIR/LICENSE" "$dst/LICENSE"
    cp "$ROOT_DIR/THIRD-PARTY-NOTICES.md" "$dst/THIRD-PARTY-NOTICES.md"
    mkdir -p "$dst/licenses"
    if [[ -f "$ROOT_DIR/ruffle/LICENSE.md" ]]; then
        cp "$ROOT_DIR/ruffle/LICENSE.md" "$dst/licenses/RUFFLE-LICENSE.md"
    fi
    if [[ "$desktop_file" == "grimlite-ri.desktop" && -f "$ROOT_DIR/app/assets/OpenH264-license.txt" ]]; then
        cp "$ROOT_DIR/app/assets/OpenH264-license.txt" "$dst/licenses/OpenH264-license.txt"
    fi
}

if [[ "$BUILD_APP" -eq 1 ]]; then
    APP_BIN="$TARGET_OUT_DIR/grimlite-ri"
    if [[ ! -f "$APP_BIN" ]]; then
        echo "Error: Binary not found at $APP_BIN" >&2
        exit 1
    fi
    rm -rf "$APP_STAGE_DIR"
    mkdir -p "$APP_STAGE_DIR"
    cp "$APP_BIN" "$APP_STAGE_DIR/grimlite-ri"
    chmod +x "$APP_STAGE_DIR/grimlite-ri"
    stage_desktop_assets "$APP_STAGE_DIR" "grimlite-ri.desktop"

    if [[ -d "$ROOT_DIR/bots" ]]; then
        cp -R "$ROOT_DIR/bots" "$APP_STAGE_DIR/bots"
        find "$APP_STAGE_DIR/bots" -name '.DS_Store' -delete
    fi
    echo "==> Staged desktop app: $APP_STAGE_DIR"
fi

if [[ "$BUILD_HEADLESS" -eq 1 ]]; then
    HEADLESS_BIN="$TARGET_OUT_DIR/grimlite-headless"
    if [[ ! -f "$HEADLESS_BIN" ]]; then
        echo "Error: Binary not found at $HEADLESS_BIN" >&2
        exit 1
    fi
    rm -rf "$HEADLESS_STAGE_DIR"
    mkdir -p "$HEADLESS_STAGE_DIR"
    cp "$HEADLESS_BIN" "$HEADLESS_STAGE_DIR/grimlite-headless"
    chmod +x "$HEADLESS_STAGE_DIR/grimlite-headless"
    stage_desktop_assets "$HEADLESS_STAGE_DIR" "grimlite-headless.desktop"
    echo "==> Staged headless app: $HEADLESS_STAGE_DIR"
fi

if [[ "$DO_ARCHIVE" -eq 1 ]]; then
    mkdir -p "$DIST_DIR"
    if [[ "$BUILD_APP" -eq 1 ]]; then
        APP_ARCHIVE="$DIST_DIR/grimlite-ri-${VERSION}-linux-${ARCH}.tar.gz"
        tar -czf "$APP_ARCHIVE" -C "$APP_STAGE_DIR" .
        echo "==> Created archive: $APP_ARCHIVE"
    fi
    if [[ "$BUILD_HEADLESS" -eq 1 ]]; then
        HEADLESS_ARCHIVE="$DIST_DIR/grimlite-headless-${VERSION}-linux-${ARCH}.tar.gz"
        tar -czf "$HEADLESS_ARCHIVE" -C "$HEADLESS_STAGE_DIR" .
        echo "==> Created archive: $HEADLESS_ARCHIVE"
    fi
fi

if [[ "$DO_RUN" -eq 1 ]]; then
    if [[ "$TARGET" == "headless" ]]; then
        echo "==> Launching $HEADLESS_STAGE_DIR/grimlite-headless..."
        (cd "$HEADLESS_STAGE_DIR" && exec ./grimlite-headless)
    else
        echo "==> Launching $APP_STAGE_DIR/grimlite-ri..."
        (cd "$APP_STAGE_DIR" && exec ./grimlite-ri)
    fi
fi
