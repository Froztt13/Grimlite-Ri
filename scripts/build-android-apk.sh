#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"
PROFILE="release"
ABI="arm64-v8a"
SO_ONLY=0
RUN=0

for arg in "$@"; do
    case "$arg" in
        --release) PROFILE="release" ;;
        --debug) PROFILE="debug" ;;
        --so-only) SO_ONLY=1 ;;
        --run) RUN=1 ;;
        --abi=*) ABI="${arg#*=}" ;;
        *)
            echo "Usage: $0 [--debug|--release] [--abi=arm64-v8a] [--so-only] [--run]" >&2
            exit 1
            ;;
    esac
done

if [[ "$RUN" -eq 1 && "$SO_ONLY" -eq 1 ]]; then
    echo "Error: --run cannot be combined with --so-only." >&2
    exit 1
fi

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
if [[ -z "${ANDROID_NDK_HOME:-}" && -d "$ANDROID_HOME/ndk" ]]; then
    LATEST_NDK="$(ls -1 "$ANDROID_HOME/ndk" | sort -V | tail -n 1)"
    export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$LATEST_NDK"
fi

echo "==> Building libgrimlite_android.so ($ABI, $PROFILE)..."
echo "    ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-<unset>}"

NDK_ARGS=(
    ndk
    --platform 26
    -t "$ABI"
    -o "$ROOT_DIR/android/app/src/main/jniLibs"
    build -p grimlite_android
    --manifest-path "$ROOT_DIR/Cargo.toml"
)
if [[ "$PROFILE" == "release" ]]; then
    NDK_ARGS+=(--release)
fi

cargo "${NDK_ARGS[@]}"

echo "==> Built: $ROOT_DIR/android/app/src/main/jniLibs/$ABI/libgrimlite_android.so"

if [[ "$SO_ONLY" -eq 0 ]]; then
    if [[ -x "$ROOT_DIR/android/gradlew" ]]; then
        TASK="assembleDebug"
        [[ "$PROFILE" == "release" ]] && TASK="assembleRelease"
        echo "==> Packaging Android APK ($TASK)..."
        (cd "$ROOT_DIR/android" && ./gradlew "$TASK")

        APK_PATH="$ROOT_DIR/android/app/build/outputs/apk/$PROFILE/app-$PROFILE.apk"
        echo "==> Built: $APK_PATH"

        if [[ "$RUN" -eq 1 ]]; then
            ADB_BIN="$(command -v adb || true)"
            if [[ -z "$ADB_BIN" && -x "$ANDROID_HOME/platform-tools/adb" ]]; then
                ADB_BIN="$ANDROID_HOME/platform-tools/adb"
            fi
            if [[ -z "$ADB_BIN" ]]; then
                echo "Error: adb not found in PATH or \$ANDROID_HOME/platform-tools/adb." >&2
                exit 1
            fi
            if [[ ! -f "$APK_PATH" ]]; then
                echo "Error: Built APK not found at $APK_PATH." >&2
                exit 1
            fi
            if ! "$ADB_BIN" devices | awk 'NR>1 && $2 == "device" { found=1 } END { exit !found }'; then
                echo "Error: No authorized ADB device connected." >&2
                exit 1
            fi
            echo "==> Installing APK to connected ADB device..."
            "$ADB_BIN" install -r "$APK_PATH"
            echo "==> Launching Grimlite Ri..."
            "$ADB_BIN" shell am start -n com.grimlite.ri/.MainActivity
        fi
    else
        echo "==> Note: Open $ROOT_DIR/android in Android Studio (or add Gradle wrapper) to package the APK."
        if [[ "$RUN" -eq 1 ]]; then
            echo "Error: Cannot install APK because $ROOT_DIR/android/gradlew is missing." >&2
            exit 1
        fi
    fi
fi
