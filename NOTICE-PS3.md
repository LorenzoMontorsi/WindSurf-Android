# PS3 Emulator Core Attribution & License Notice

WindSurf-Android integrates a native ARM64 PlayStation 3 emulator backend powered by **ARMSX3**, an Android port of upstream **RPCS3**.

## Upstream Core

- **Project:** [ARMSX2/ARMSX3](https://github.com/ARMSX2/ARMSX3)
- **Based on:** [RPCS3](https://github.com/RPCS3/rpcs3)
- **Version / Commit:** `v1.10.5` (commit `7861e39beaa1784fd5ada219586e2f345b127a34`, released 2026-12-31)
- **License:** GNU General Public License v2.0 (`GPL-2.0-only`)
- **Prebuilt release artifact used by default during Gradle build:**
  - URL: `https://github.com/ARMSX2/ARMSX3/releases/download/1.10.5/ARMSX3-1.10.5-a11-armv8.2-sdk29.apk`
  - APK SHA-256: `c77ffc5602ab0a76e0b923a4caed3188bb6dae879d77841b06d258449c26badf`
  - `libarmsx3-core.so` SHA-256: `440d0a565ae8569d17b4d889511e48ccca6e1c232be97760feb64260fb5894c3`
  - `libarmsx3-jni.so` SHA-256: `1d32a78a7c20b31f1db236fc3141c3955f8071ca13dcb721398837086713e50b`

## Combined Work License

WindSurf-Android's original code is licensed under LGPL-2.1, which permits upgrading the combined distribution to **GPL-2.0** (LGPL-2.1 §3). Because the combined APK packages and links the GPL-2.0 ARMSX3 / RPCS3 core, the combined work is distributed under the **GNU General Public License v2.0** (see `LICENSE`).

## Building the PS3 Core From Source

By default, Gradle's `:ps3:fetchPs3Core` task fetches and SHA-256-verifies the stripped `arm64-v8a` libraries from the official GPL-2.0 ARMSX3 v1.10.5 release. To build the core from source instead:

1. Clone `https://github.com/ARMSX2/ARMSX3.git` at tag `1.10.5` (with `--recursive`), plus its two non-submodule checkouts documented in ARMSX3's README (`librashader` and `libadrenotools`).
2. Build `armsx3-core` and `armsx3-jni` for `arm64-v8a` using Android NDK r27+ and CMake 3.30+, then strip `libarmsx3-core.so`.
3. Place `libarmsx3-core.so` and `libarmsx3-jni.so` in a directory and export `PS3_CORE_DIR=/path/to/libs` before running `./gradlew assembleAdrenoDebug`.

## Legal / No Sony Software Included

This repository and its built APKs contain **no Sony firmware, BIOS, cryptographic keys, or games**. You must supply your own official `PS3UPDAT.PUP` firmware and legally owned PS3 games. PlayStation and PS3 are trademarks of Sony Interactive Entertainment Inc.; WindSurf-Android and ARMSX3 are not affiliated with or endorsed by Sony Interactive Entertainment.
