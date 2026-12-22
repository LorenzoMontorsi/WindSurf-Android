#!/usr/bin/env bash
# Builds the standalone APK: the app with the runtime inside (no download on first start).
#
#   GPU=mali runtime/build-runtime.sh            # once per GPU: makes dist/windsurf-runtime-arm64-<gpu>.tar.zst
#   scripts/build-apk.sh [debug|release] [adreno|mali]
#
# Writes dist/WindSurf-Android-<version>-<gpu>-<type>.apk.
# Needs ANDROID_HOME (or android/local.properties), the NDK 28.2.13676358, JDK 17+,
# and Rust with the aarch64-linux-android target.
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
TYPE="${1:-release}"
GPU="${2:-adreno}"
ASSETS="$REPO/android/app/src/main/assets/runtime"
RUNTIME="$REPO/dist/windsurf-runtime-arm64-$GPU.tar.zst"

[ -f "$RUNTIME" ] || { echo "run GPU=$GPU runtime/build-runtime.sh first" >&2; exit 1; }
mkdir -p "$ASSETS"
cp "$RUNTIME" "$ASSETS/windsurf-runtime-arm64.tar.zst"
cp "$REPO/dist/runtime-version-$GPU.txt" "$ASSETS/version.txt"

cap() { printf '%s%s' "$(tr '[:lower:]' '[:upper:]' <<< "${1:0:1}")" "${1:1}"; }
cd "$REPO/android"
./gradlew --no-daemon "assemble$(cap "$GPU")$(cap "$TYPE")"
APK=$(ls app/build/outputs/apk/"$GPU"/"$TYPE"/*.apk | head -1)
VERSION=$(sed -n 's/.*versionName = appVersion.*//p; s/^val appVersion = "\(.*\)"/\1/p' app/build.gradle.kts | head -1)
cp "$APK" "$REPO/dist/WindSurf-Android-$VERSION-$GPU-$TYPE.apk"
ls -lh "$REPO/dist/WindSurf-Android-$VERSION-$GPU-$TYPE.apk"
