#!/usr/bin/env bash
# Builds the standalone APK: the app with the runtime inside (no download on first start).
#
#   runtime/build-runtime.sh      # once: makes dist/windsurf-runtime-arm64.tar.zst
#   scripts/build-apk.sh [debug|release]
#
# Needs ANDROID_HOME (or android/local.properties), the NDK 28.2.13676358, JDK 17+,
# and Rust with the aarch64-linux-android target.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
TYPE="${1:-release}"
ASSETS="$REPO/android/app/src/main/assets/runtime"

[ -f "$REPO/dist/windsurf-runtime-arm64.tar.zst" ] || { echo "run runtime/build-runtime.sh first" >&2; exit 1; }
mkdir -p "$ASSETS"
cp "$REPO/dist/windsurf-runtime-arm64.tar.zst" "$ASSETS/"
cp "$REPO/dist/runtime-version.txt" "$ASSETS/version.txt"

cd "$REPO/android"
TASK="assemble$(tr '[:lower:]' '[:upper:]' <<< "${TYPE:0:1}")${TYPE:1}"
./gradlew --no-daemon "$TASK"
APK=$(ls app/build/outputs/apk/"$TYPE"/*.apk | head -1)
VERSION=$(cat "$REPO/dist/runtime-version.txt")
cp "$APK" "$REPO/dist/WindSurf-Android-$VERSION-$TYPE.apk"
ls -lh "$REPO/dist/"*.apk
