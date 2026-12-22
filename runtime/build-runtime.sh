#!/usr/bin/env bash
# Builds the WindSurf Android runtime: windsurf-runtime-arm64-<gpu>.tar.zst
#
#   Wine (wineandroid.drv, ARM64 host, ARM64EC + i386 PE) with runtime/patches
#   FEX (libarm64ecfex.dll for x86-64, libwow64fex.dll for 32-bit x86)
#   DXVK, FreeType
#   windsurf-launch.exe (ARM64) and the XInput DLLs (x86-64, x86) from native/
#
# Runs on Linux x86-64 (Ubuntu 24.04+ or WSL). Needs: build-essential libfreetype-dev clang lld
# llvm flex bison cmake ninja-build zstd unzip xz-utils python3 git curl rustup.
#
#   runtime/build-runtime.sh            # everything, for Adreno (Qualcomm) GPUs
#   GPU=mali runtime/build-runtime.sh   # for Mali GPUs (MediaTek, Exynos, Tensor...)
#   JOBS=8 WORK=/tmp/wsb runtime/build-runtime.sh
#
# Both variants share runtime/patches; the Mali one also gets runtime/patches-mali and
# another DXVK. Each variant has its own Wine source and build tree under WORK.
#
# Output: dist/windsurf-runtime-arm64-<gpu>.tar.zst and dist/runtime-version-<gpu>.txt

set -eEuo pipefail
trap 'echo "build-runtime.sh: FAILED at line $LINENO" >&2; exit 1' ERR

WINE_TAG=wine-11.23
NDK_VERSION=r28c
NDK_API=28
LLVM_MINGW=20261202
FEX_TAG=FEX-2612.1
GPU="${GPU:-adreno}"
case "$GPU" in
adreno)
    # DXVK 3.x requires VK_KHR_load_store_op_none and 2.7 VK_KHR_maintenance5, which
    # Adreno drivers (e.g. 0.762 on the Snapdragon 8s Gen 3) lack: no adapter is found.
    DXVK_VERSION=2.6.2
    VARIANT="" ;;
mali)
    # DXVK 2.x requires VK_EXT_robustness2, which Mali drivers (r44 on the Dimensity
    # 8300) lack. 1.10.3 is the last release without it (Direct3D 9-11, no 8).
    DXVK_VERSION=1.10.3
    VARIANT="-mali" ;;
*)  echo "GPU must be adreno or mali" >&2; exit 1 ;;
esac
FREETYPE_VERSION=2.13.3

REPO="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${WORK:-$HOME/windsurf-build}"
JOBS="${JOBS:-$(nproc)}"
DIST="$REPO/dist"
STAGE="$WORK/stage$VARIANT"
SRC="wine$VARIANT"          # Wine sources with the variant's patches
BUILD="wine-android$VARIANT"

log() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
fetch() { # url dest
    [ -f "$2" ] || { curl -fL --retry 3 -o "$2.part" "$1" && mv "$2.part" "$2"; }
}

mkdir -p "$WORK/dl" "$DIST"
cd "$WORK"

# ---------------------------------------------------------------- toolchains
log "Toolchains"
fetch "https://dl.google.com/android/repository/android-ndk-$NDK_VERSION-linux.zip" dl/ndk.zip
[ -d "android-ndk-$NDK_VERSION" ] || unzip -q dl/ndk.zip
NDK="$WORK/android-ndk-$NDK_VERSION"
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot"

LM_NAME="llvm-mingw-$LLVM_MINGW-ucrt-ubuntu-22.04-x86_64"
fetch "https://github.com/mstorsjo/llvm-mingw/releases/download/$LLVM_MINGW/$LM_NAME.tar.xz" dl/llvm-mingw.tar.xz
[ -d "$LM_NAME" ] || tar xf dl/llvm-mingw.tar.xz
LLVM_MINGW_BIN="$WORK/$LM_NAME/bin"

# ---------------------------------------------------------------- sources
log "Wine $WINE_TAG + patches"
if [ ! -d wine/.git ]; then
    git clone -q --depth 1 --branch "$WINE_TAG" https://github.com/wine-mirror/wine.git wine
fi
PATCHES=("$REPO"/runtime/patches/*.patch)
[ "$GPU" = mali ] && PATCHES+=("$REPO"/runtime/patches-mali/*.patch)
if [ -n "$VARIANT" ] && [ ! -d "$SRC/.git" ]; then
    # start from copies of the Adreno trees (same timestamps), so that make only
    # rebuilds what the variant's patches change
    cp -a wine "$SRC"
    if [ -f wine-android/Makefile ] && [ ! -d "$BUILD" ]; then
        cp -a wine-android "$BUILD"
        sed -i -e "s#\.\./wine/#../$SRC/#g" -e "s#\.\./wine\$#../$SRC#" \
            -e "s#=$WORK/stage\$#=$STAGE#" -e "s#= $WORK/stage\$#= $STAGE#" -e "s#=$WORK/stage\([ ']\)#=$STAGE\1#g" \
            "$BUILD/Makefile" "$BUILD/config.status"
    fi
fi
# re-apply only when the patches change, so that make does not rebuild everything
PATCH_SUM=$(cat "${PATCHES[@]}" | sha256sum | cut -d' ' -f1)
if [ "$(cat "$SRC/.windsurf-patches" 2>/dev/null)" != "$PATCH_SUM" ]; then
    (
        cd "$SRC"
        git reset -q --hard && git clean -qfdx
        for p in "${PATCHES[@]}"; do
            echo "applying $(basename "$p")"
            git apply "$p"
        done
    ) || exit 1
    echo "$PATCH_SUM" > "$SRC/.windsurf-patches"
fi

# ---------------------------------------------------------------- wine tools
log "Wine build tools (host)"
mkdir -p wine-tools
(
    cd wine-tools
    [ -f Makefile ] || ../wine/configure -q --enable-win64 --without-x --without-mingw \
        --disable-tests --without-gstreamer --without-pulse --without-alsa --without-dbus --without-cups >/dev/null
    make -s -j"$JOBS" __tooldeps__ nls/locale.nls
    make -s -j"$JOBS" tools/sfnt2fon/sfnt2fon
) || exit 1

# ---------------------------------------------------------------- freetype
log "FreeType $FREETYPE_VERSION (Android)"
fetch "https://download.savannah.gnu.org/releases/freetype/freetype-$FREETYPE_VERSION.tar.xz" dl/freetype.tar.xz
DEPS="$WORK/deps"
if [ ! -f "$DEPS/lib/libfreetype.so" ]; then
    rm -rf "freetype-$FREETYPE_VERSION" ft-build
    tar xf dl/freetype.tar.xz
    cmake -S "freetype-$FREETYPE_VERSION" -B ft-build -G Ninja \
        -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
        -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM="android-$NDK_API" \
        -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DCMAKE_INSTALL_PREFIX="$DEPS" \
        -DFT_DISABLE_ZLIB=ON -DFT_DISABLE_BZIP2=ON -DFT_DISABLE_PNG=ON \
        -DFT_DISABLE_HARFBUZZ=ON -DFT_DISABLE_BROTLI=ON >/dev/null
    cmake --build ft-build -j"$JOBS" >/dev/null
    cmake --install ft-build >/dev/null
fi

# ---------------------------------------------------------------- wine (android)
log "Wine for Android (aarch64 + arm64ec + i386 PE)"
# configure insists on gradle for wine-debug.apk; we build our own APK.
mkdir -p fakebin
cat > fakebin/gradle <<'EOF'
#!/bin/sh
mkdir -p build/outputs/apk/debug && : > build/outputs/apk/debug/wine-debug.apk
EOF
chmod +x fakebin/gradle

rm -rf "$STAGE"
mkdir -p "$BUILD"
(
    cd "$BUILD"
    export PATH="$WORK/fakebin:$LLVM_MINGW_BIN:$NDK_BIN:$PATH"
    if [ ! -f Makefile ]; then
        "../$SRC/configure" -q \
            --host=aarch64-linux-android \
            --with-wine-tools=../wine-tools \
            --enable-archs=arm64ec,aarch64,i386 \
            --prefix="$STAGE" \
            --disable-tests \
            --without-x --without-wayland --without-gstreamer --without-pulse --without-alsa \
            --without-oss --without-dbus --without-cups --without-sane --without-krb5 \
            --without-gssapi --without-netapi --without-pcap --without-v4l2 --without-udev \
            --without-usb --without-sdl --without-gnutls --without-fontconfig --without-capi \
            --without-opencl --without-inotify \
            CC="aarch64-linux-android$NDK_API-clang" \
            CXX="aarch64-linux-android$NDK_API-clang++" \
            FREETYPE_CFLAGS="-I$DEPS/include/freetype2" \
            FREETYPE_LIBS="-L$DEPS/lib -lfreetype" \
            GRADLE="$WORK/fakebin/gradle"
    fi
    make -s -j"$JOBS"
    make -s install
) || exit 1
[ -x "$STAGE/arm64-v8a/bin/wineserver" ] || { echo "Wine was not installed" >&2; exit 1; }

# ---------------------------------------------------------------- FEX
log "FEX $FEX_TAG (ARM64EC and WOW64 DLLs)"
if [ ! -d fex/.git ]; then
    git clone -q --depth 1 --branch "$FEX_TAG" --recurse-submodules --shallow-submodules https://github.com/FEX-Emu/FEX.git fex
fi
for triple in arm64ec aarch64; do
    target=$([ "$triple" = arm64ec ] && echo arm64ecfex || echo wow64fex)
    [ -f "fex-$triple/Bin/lib$target.dll" ] || [ -f "fex-$triple/lib$target.dll" ] || (
        export PATH="$LLVM_MINGW_BIN:$PATH"
        cmake -S fex -B "fex-$triple" -G Ninja \
            -DCMAKE_TOOLCHAIN_FILE="$WORK/fex/Data/CMake/toolchain_mingw.cmake" \
            -DMINGW_TRIPLE="$triple-w64-mingw32" \
            -DCMAKE_BUILD_TYPE=Release -DENABLE_LTO=False -DBUILD_TESTING=False \
            -DENABLE_JEMALLOC=False -DENABLE_JEMALLOC_GLIBC_ALLOC=False -DENABLE_ASSERTIONS=False >/dev/null
        cmake --build "fex-$triple" --target "$target" -j"$JOBS"
    )
done

# ---------------------------------------------------------------- DXVK
log "DXVK $DXVK_VERSION"
fetch "https://github.com/doitsujin/dxvk/releases/download/v$DXVK_VERSION/dxvk-$DXVK_VERSION.tar.gz" "dl/dxvk-$DXVK_VERSION.tar.gz"
rm -rf "dxvk-$DXVK_VERSION" && tar xf "dl/dxvk-$DXVK_VERSION.tar.gz"

# ---------------------------------------------------------------- Rust (Windows side)
log "windsurf-launch.exe and XInput DLLs"
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add aarch64-pc-windows-gnullvm x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm >/dev/null
RUST_OUT="$WORK/rust-target"
(
    cd "$REPO/native"
    export CARGO_TARGET_DIR="$RUST_OUT"
    export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER="$LLVM_MINGW_BIN/aarch64-w64-mingw32-clang"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$LLVM_MINGW_BIN/x86_64-w64-mingw32-clang"
    export CARGO_TARGET_I686_PC_WINDOWS_GNULLVM_LINKER="$LLVM_MINGW_BIN/i686-w64-mingw32-clang"
    # link libunwind statically: a prefix has no libunwind.dll, and without it
    # neither the launcher nor the XInput DLLs load at all
    export RUSTFLAGS="-C target-feature=+crt-static"
    cargo build --release -p windsurf-launch --target aarch64-pc-windows-gnullvm
    cargo build --release -p windsurf-xinput --target x86_64-pc-windows-gnullvm
    cargo build --release -p windsurf-xinput --target i686-pc-windows-gnullvm
)
for pe in "$RUST_OUT"/aarch64-pc-windows-gnullvm/release/windsurf-launch.exe \
          "$RUST_OUT"/{x86_64,i686}-pc-windows-gnullvm/release/xinput1_4.dll; do
    if "$LLVM_MINGW_BIN/llvm-objdump" -p "$pe" | grep -qi "DLL Name: lib"; then
        echo "$pe imports a mingw runtime DLL" >&2; exit 1
    fi
done

# ---------------------------------------------------------------- stage
log "Staging"
ABI_DIR="$STAGE/arm64-v8a"
PE64="$ABI_DIR/lib/wine/aarch64-windows"
find_one() { find "$1" -name "$2" -print -quit; }
cp "$(find_one "$WORK/fex-arm64ec" libarm64ecfex.dll)" "$PE64/"
cp "$(find_one "$WORK/fex-aarch64" libwow64fex.dll)" "$PE64/"
# Wine falls back to xtajit.dll (i386) and xtajit64.dll (x86-64) when the Wow64
# registry keys are missing, which is the case while wineboot creates a new
# prefix: without these names the 32-bit half of the prefix (syswow64) is never
# installed. Wine's own xtajit64.dll is a stub that cannot run x86-64 code.
cp "$PE64/libwow64fex.dll" "$PE64/xtajit.dll"
cp "$PE64/libarm64ecfex.dll" "$PE64/xtajit64.dll"
# The preloader aborts when it cannot reserve its fixed ranges (binary
# translators, some kernels); ntdll reserves the low 4 GiB itself without it.
rm -f "$ABI_DIR/lib/wine/aarch64-unix/wine-preloader"
cp -L "$DEPS/lib/libfreetype.so" "$ABI_DIR/lib/"

EXTRA="$STAGE/windsurf-runtime"
mkdir -p "$EXTRA/bin" "$EXTRA/xinput/x64" "$EXTRA/xinput/x86" "$EXTRA/dxvk"
cp "$RUST_OUT/aarch64-pc-windows-gnullvm/release/windsurf-launch.exe" "$EXTRA/bin/"
cp "$RUST_OUT/x86_64-pc-windows-gnullvm/release/xinput1_4.dll" "$EXTRA/xinput/x64/"
cp "$RUST_OUT/i686-pc-windows-gnullvm/release/xinput1_4.dll" "$EXTRA/xinput/x86/"
cp -r "dxvk-$DXVK_VERSION/x64" "dxvk-$DXVK_VERSION/x32" "$EXTRA/dxvk/"

# smaller unix side; PE files are left alone
find "$ABI_DIR" -name '*.so' -exec "$NDK_BIN/llvm-strip" --strip-unneeded {} + 2>/dev/null || true
"$NDK_BIN/llvm-strip" --strip-unneeded "$ABI_DIR/bin/wineserver" "$ABI_DIR/lib/wine/aarch64-unix/wine" 2>/dev/null || true
rm -rf "$STAGE/share/man" "$STAGE/share/applications" "$STAGE/include"
# PE side: drop debug info (keeps the "Wine builtin DLL" DOS stub)
find "$ABI_DIR/lib/wine" \( -path '*-windows/*.dll' -o -path '*-windows/*.exe' -o -path '*-windows/*.sys' -o -path '*-windows/*.drv' \) \
    -exec "$LLVM_MINGW_BIN/llvm-strip" --strip-debug {} + 2>/dev/null || true
# import libraries are only needed to build Windows programs
find "$STAGE" -name '*.a' -delete

VERSION="${WINE_TAG#wine-}-$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo local)-$(date -u +%Y%m%d%H%M)-$GPU"
cat > "$EXTRA/version.txt" <<EOF
$VERSION
EOF
cat > "$EXTRA/components.txt" <<EOF
wine $WINE_TAG (+ ${#PATCHES[@]} WindSurf patches, $GPU)
fex $FEX_TAG
dxvk $DXVK_VERSION
freetype $FREETYPE_VERSION
llvm-mingw $LLVM_MINGW
ndk $NDK_VERSION (API $NDK_API)
EOF

# ---------------------------------------------------------------- pack
log "Packing"
tar --owner=0 --group=0 --numeric-owner -C "$STAGE" -cf - . | zstd -q -19 -T0 -f -o "$DIST/windsurf-runtime-arm64-$GPU.tar.zst"
echo "$VERSION" > "$DIST/runtime-version-$GPU.txt"
ls -lh "$DIST/windsurf-runtime-arm64-$GPU.tar.zst"
log "Done: runtime $VERSION"
