<p align="center"><img src="android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png" width="120" alt="WindSurf Android"></p>

# WindSurf Android

WindSurf Android runs Windows programs and games (`.exe`, `.msi`) on ARM64 Android phones and tablets. It is the Android sibling of [WindSurf](https://github.com/LorenzoMontorsi/WindSurf), the Wine build for Intel Macs, and it works the same way: one self-contained app, no Linux distribution, no X server, no root.

Tap an `.exe` or `.msi` in any file manager, choose **WindSurf**, and the program starts. Games get an on-screen controller laid out like the PCSX2 / AetherSX2 touch pad, which the game sees as an Xbox controller.

> **Status: experimental.** The app, the controller and the native parts build and pass their tests. The Wine runtime builds from `runtime/build-runtime.sh`. It has not yet been tested on enough devices to promise that a given game runs. See [Status](#status).

## ⚠️ Legal notice: use only software you legally own

**You MUST legally own every program and game you run with WindSurf Android.** WindSurf Android is only a compatibility layer: it contains no games, no commercial software and no copy-protection bypass. It does not help anyone obtain software. Any program you run with it must be a copy you have bought or otherwise obtained legally (for example from the original disc, GOG, Steam or the publisher), and you must use it under the terms of its licence.

**The owner of this project repudiates illegality, pirated copies and anything connected with them:** cracks, warez, unauthorized downloads, key generators and the distribution of copyrighted software. Do not use this project for any of them, and do not ask for help with them in issues or discussions.

**The owner of this project is NOT responsible for any misuse of this software.** You alone are responsible for what you run with it and for complying with the copyright and licence terms of that software and with the laws of your country. The games named in this README (such as *No One Lives Forever* and *Mafia*) were tested with legally owned copies; they belong to their respective rights holders, who have no connection with this project.

> **🇮🇹 Avviso legale.** L'utilizzatore **DEVE possedere LEGALMENTE** il software che vuole utilizzare con WindSurf Android. Il Proprietario di questo progetto **ripudia l'illegalità, le copie pirata e qualsiasi cosa legata ad esse** (crack, warez, download non autorizzati, generatori di chiavi, distribuzione di software protetto da diritto d'autore) e pertanto **NON è responsabile di un cattivo utilizzo di questo software**. Ogni responsabilità sull'uso e sul rispetto delle licenze e delle leggi vigenti ricade esclusivamente sull'utilizzatore.

## How it works

| Part | What it does | Code |
|---|---|---|
| **Wine 11.23** with its own Android driver (`wineandroid.drv`) | Windows API; each Windows window is an Android view, so no X server is needed | `runtime/` |
| **Vulkan for `wineandroid.drv`** | WindSurf patch: creates Vulkan surfaces on Android windows, for WineD3D's Vulkan renderer and DXVK | `runtime/patches/0001-…` |
| **FEX** (`libarm64ecfex.dll`, `libwow64fex.dll`) | Runs x86-64 programs (ARM64EC) and 32-bit x86 programs (WOW64) on the ARM CPU | built by `runtime/build-runtime.sh` |
| **DXVK** | Direct3D 8–11 over Vulkan (optional, in Settings) | |
| **App** (Kotlin) | "Open with", runtime install, settings, controller overlay | `android/` |
| **`windsurf-core`** (Rust, JNI) | Unpacks the runtime (`.tar.zst`), tells `.exe` from `.msi`, writes the virtual gamepad to shared memory | `native/crates/windsurf-core` |
| **`windsurf-xinput`** (Rust, Windows DLL) | Replaces `xinput1_1…1_4` and `xinput9_1_0` inside Wine and reads the gamepad from that shared memory; rumble goes back to the phone's vibration motor | `native/crates/windsurf-xinput` |
| **`windsurf-launch.exe`** (Rust, ARM64 Windows) | First program run inside Wine: applies the settings (registry, DLLs) and starts the program, natively and without a console window | `native/crates/windsurf-launch` |

### The controller

- Layout modelled on PCSX2's: L1/L2 and R1/R2 at the top corners, D-pad and left stick on the left, △ ○ ✕ □ and right stick on the right, Select/Start at the top, L3/R3 near the sticks.
- Multi-touch, with sliding from one face button to the next and 8-way D-pad.
- **XInput mode**: the game sees an Xbox 360 controller. △○✕□ map to Y/B/A/X, L2/R2 to the analog triggers.
- **Keyboard mode** (default, since most older games have no controller support): D-pad → arrow keys, left stick → WASD, right stick → mouse movement, R2 → left click, L2 → right click, ✕ → Enter, ○ → Esc, □ → Space, △ → E, L1 → Q, R1 → R, L3 → Shift, R3 → Ctrl, Select → Tab, Start → Enter.
- Bluetooth/USB gamepads work too and are merged with the touch controls.
- In-game menu (≡ button at the top, or Back): hide the controller, edit the layout (drag, resize), soft keyboard, switch mode, quit.
- With the controller shown, touches outside the controls are ignored: the mouse is the right stick, and a stray touch would jump the cursor or turn the camera. Hide the controller (≡) to use touches as mouse clicks, e.g. for installers.

### The launch, step by step

1. Android hands the file to `MainActivity`. WindSurf finds its real path (so the game finds the files next to it); if there is none, it copies the file into the app.
2. `windsurf-core` reads the header: PE i386 / x86-64 / ARM64, or MSI.
3. The app writes a short launch plan and starts Wine's activity (in its own process) with `windsurf-launch.exe <plan>`.
4. Inside Wine, `windsurf-launch.exe` sets the Direct3D renderer and the FEX emulator DLLs in the registry, copies the XInput (and, if enabled, DXVK) DLLs into `system32`/`syswow64`, then runs the program, or `msiexec /i` for a package.
5. When the Wine session ends, the activity closes.

Phone storage is drive **D:** (after the first start; before that, everything is reachable through **Z:**). The Windows drive **C:** lives inside the app and can be reset from the home screen.

## Installation

WindSurf comes in two builds, one per GPU family, published as separate releases:

| Build | GPU | Phones | Release tag |
|---|---|---|---|
| `adreno` | Qualcomm Adreno | Snapdragon | `vX.Y.Z-adreno` |
| `mali` | Arm Mali / Immortalis | MediaTek Dimensity and Helio, Samsung Exynos (up to the 2100), Google Tensor | `vX.Y.Z-mali` |

The easiest way is **WindSurf Installer** (`WindSurf-Installer.apk`, attached to every release): it shows which GPU
the phone has and, with one tap, downloads and installs the matching build from the latest release. Otherwise
download `WindSurf-Android-<version>-<gpu>-release.apk` from the
[releases](https://github.com/LorenzoMontorsi/WindSurf-Android/releases) yourself and install it (allow installs from
your browser or file manager). The release APK contains the runtime; the first start unpacks it (about a minute).
Both builds have the same package name: installing one replaces the other.

Requirements: Android 9 or later, ARM64 (`arm64-v8a`). For Vulkan and DXVK, a GPU with a working Vulkan 1.1+ driver.
Other GPUs (Samsung Xclipse, PowerVR) are untested.

On Android 11 and later, allow **All files access** when asked: games read the files next to their `.exe`.

### One APK per game: `windsurf-pack`

`windsurf-pack.exe` (Windows) turns a game folder into its own APK. Install it on the phone, tap its icon, and the
game starts: the first start unpacks it into the app (a few minutes for a large game), later starts go straight in.

1. Drop the game folder (or its `.exe`) on the window, or on `windsurf-pack.exe` itself, or click to choose it. The
   tool suggests the program to run (you can change it), the name and the icon (click it to pick another).
2. Choose the renderer, the controller and the phone's GPU (Adreno or Mali); package name, arguments and the base
   APK are under **Advanced**.
3. **Create APK** downloads WindSurf's latest release for that GPU once, packs the game and signs the APK, showing
   each step.

Each game gets its own package (`windsurf.game.<name>`), so several games and WindSurf itself can be installed side
by side. The APKs are signed with a key made on first use and kept in `%APPDATA%\WindSurf`: an APK made later for the
same game installs as an update and keeps the saves. The phone needs room for the APK and for the unpacked game.

Android cannot install APKs over 4 GiB. When the compressed game does not fit, `windsurf-pack` writes it to a separate
`<name>.obb` file next to the APK: copy both to the phone's Download folder (or the `.obb` to
`Android/obb/<package>/`). On its first start the app unpacks the game from the `.obb` and then offers to delete it.
`--separate-data` does this for smaller games too.

The same works from the command line:

```
windsurf-pack --folder "D:\Games\Mafia" --exe Game.exe --title Mafia --gpu mali --out Mafia.apk
```

Pack only games you legally own, for your own devices. Do not share the APKs: they contain the game.

### Why `targetSdkVersion` 28

Wine runs its loader and `wineserver` as programs from the app's private directory. Android forbids that for apps that target API 29 or later. WindSurf targets API 28, like Termux and Winlator. Because of this it cannot be published on Google Play, and Android may show a warning when you install it.

## Building

### Runtime (Linux or WSL, a few hours the first time)

```
sudo apt install build-essential libfreetype-dev flex bison cmake ninja-build zstd clang lld llvm unzip xz-utils python3 git curl
# plus rustup: https://rustup.rs
runtime/build-runtime.sh            # Adreno build
GPU=mali runtime/build-runtime.sh   # Mali build
```

The script downloads the Android NDK, llvm-mingw, Wine 11.23, FEX, DXVK and FreeType at pinned versions, applies
`runtime/patches` (and for Mali also `runtime/patches-mali`), builds everything and writes
`dist/windsurf-runtime-arm64-<gpu>.tar.zst`. The Mali build keeps its own Wine tree next to the Adreno one and
starts from a copy of it, so only what its patches change is compiled again.

### App

```
cd android
./gradlew assembleAdrenoDebug                # app only: downloads the runtime on first start
../scripts/build-apk.sh release mali         # standalone APK with the runtime inside
./gradlew :installer:assembleRelease         # WindSurf Installer
```

Needs the Android SDK with NDK `28.2.13676358`, JDK 17 or later, and Rust with the `aarch64-linux-android` target. Gradle builds `libwindsurf_core.so` with cargo.

### Rust parts alone

```
cd native
cargo test --workspace
cargo build --release -p windsurf-xinput --target x86_64-pc-windows-msvc   # or *-gnullvm with llvm-mingw
cargo build --release -p windsurf-launch --target aarch64-pc-windows-msvc
```

### windsurf-pack (Windows)

```
cd tools/windsurf-pack
cargo build --release
```

### CI

- `.github/workflows/app.yml`: Rust tests and clippy, debug APK, on every push.
- `.github/workflows/runtime.yml`: runtime and standalone APK, started by hand; with a tag it publishes a release.

## Status

What is done and checked:

- The Wine patch applies to Wine 11.23 and regenerates the Vulkan headers with `VK_KHR_android_surface`.
- The Rust crates pass their tests; the XInput DLL exports the documented names and ordinals (100–103, 108) for x86 and x86-64; the JNI library exports its entry points.
- The APK builds, installs, unpacks its runtime and upgrades it when a newer one is bundled (tested on the Android 14 emulator).
- The runtime itself was run on ARM64 under `qemu-aarch64` with the bionic and system libraries of the official Android 14 ARM64 image:
  `wineboot` creates a complete prefix (`system32` and `syswow64`), `cmd.exe` runs, and test programs built for **x86-64 (FEX ARM64EC)** and **32-bit x86 (FEX WOW64)** run and return the right results.
- FEX is installed under its own names and under the names Wine loads by default (`xtajit64.dll`, `xtajit.dll`), so the 32-bit half of a new prefix is installed even before any registry key exists.

On a real phone (OnePlus Nord 5, Snapdragon 8s Gen 3 / Adreno, Android 16):
**No One Lives Forever** (2000, 32-bit x86, Direct3D 7) installs its prefix, opens its launcher, renders its menus and
loads a level through WineD3D's Vulkan renderer, and is played with the on-screen pad in keyboard mode. This needed:

- `wineandroid.drv`: the window operations the Android Vulkan swapchain uses (`0003`), and waiting for the window's
  Android surface (`0004`). OnePlus/ColorOS builds of `libvulkan` also read vendor fields past the end of the
  `ANativeWindow`; the proxy window leaves room for them.
- WineD3D: RGBA swapchain formats and the `INHERIT` composite alpha mode, the only ones Android offers (`0005`).
- `win32u`: Adreno has neither `VK_EXT_map_memory_placed` nor `VK_EXT_external_memory_host`, so 32-bit programs
  could not map GPU memory. During WOW64 allocations and maps, the driver's own `mmap` is redirected below 4 GB (`0006`).

**Mafia: The City of Lost Heaven** (2002, GOG, 32-bit x86, Direct3D 8) starts with sound, plays its intro videos and
renders its 3D menu with textures. This needed:

- `wineaaudio.drv`: a new audio driver on top of the NDK's AAudio (`0008`). It plays only (no recording) and fills
  the stream with silence before starting it, because AudioFlinger starts a track only once its buffer is full.
  Without an audio device, Mafia stops with "Init error #8815".
- WineD3D: Direct3D 8 vertex declarations bind their elements to the old fixed function registers (colour in v5,
  texture coordinates from v7), while the HLSL fixed function shader numbers its inputs in order. Elements are now
  matched by semantic, or colours and texture coordinates read as zero and every surface shows a single colour (`0009`).
- explorer: `explorer /desktop=shell` runs the programs on its new desktop, but "Default" stayed the input desktop, which
  is where the server sends input that comes without a window. DirectInput (raw input and low level hooks) never saw a
  key or a mouse move. The new desktop is now also the input desktop (`0010`), and the pad's relative mouse moves are
  sent without a window, like a real mouse's (`0007`).
- wineandroid.drv: win32u keeps mouse motion until the driver flushes it, as winex11 and winewayland do after their
  events. wineandroid didn't, so the right stick's moves only reached the game with the next click: the camera didn't
  turn and the menu cursor didn't move. The driver now sends them right away (`0011`).
- FEX: by default WindSurf uses 64-bit maths for x87 and doesn't keep x86 memory ordering for vector and
  memcpy/memset accesses (`FEX_X87REDUCEDPRECISION=1`, `FEX_VECTORTSOENABLED=0`, `FEX_MEMCPYSETTSOENABLED=0`). That
  takes the menu from about 7 to 13 fps. The ordering of plain loads and stores (`FEX_TSOENABLED`) always stays on:
  0.3.0 turned it off too, and the lock-free wined3d command queue got corrupted (Mafia hung on the profile screen).
  If a program crashes or computes wrong values, Settings → "Accurate x86 emulation" turns everything back on.
- WineD3D on Qualcomm: the Adreno driver loses depth writes along triangle edges when the depth state is set with
  `VK_EXT_extended_dynamic_state`, so walls drawn later showed through objects as thin black lines. WineD3D now uses
  static depth/stencil pipeline state on Qualcomm GPUs (`0012`).
- WineD3D: static vertex buffers the game writes to keep their system memory copy (`0013`). Before, every lock after
  an upload allocated it and downloaded the buffer again: Mafia's menu goes from 13 to 23 fps, the tutorial runs at
  about 60.
- WineD3D: a swapchain whose window cannot get a Vulkan surface no longer fails (`0014`). On Android DXGI's hidden
  device window has no surface of its own, so every Direct3D 10/11 device failed with E_OUTOFMEMORY (Factorio).
- WineD3D: the command stream queue is read with acquire semantics (`0015`). A plain volatile read orders nothing on
  ARM64, where 64-bit games run WineD3D natively: the render thread could read a half-written command and stop
  drawing (Factorio froze after a few seconds).

On a Mali phone (Poco X6 Pro, Dimensity 8300 / Mali-G615 MC6, driver r44, HyperOS / Android 15), No One Lives
Forever and Mafia reach their 3D menus. The Mali build differs from the Adreno one in:

- `wineandroid.drv`: window surfaces use RGBA buffers (`0101`). MediaTek's gralloc showed BGRA buffers as black, so
  every GDI window (launchers, setup dialogs, the taskbar) was black.
- `win32u`: Mali's kernel driver refuses to move its mappings (`MAP_FIXED` and `mremap` fail), so `0006` cannot put
  32-bit programs' GPU memory below 4 GB. WOW64 host-visible memory is instead an `AHardwareBuffer` whose dma-buf is
  mapped below 4 GB and imported into Vulkan (`0102`).
- The app gives a game window its Android surface before the window is shown: Mafia creates its Direct3D device
  while its window is still hidden, and Mali's Vulkan driver refused the surface (`VK_ERROR_NATIVE_WINDOW_IN_USE_KHR`).
- DXVK 1.10.3 instead of 2.6.2: DXVK 2.x needs `VK_EXT_robustness2`, which Mali drivers lack. It has no Direct3D 8;
  WineD3D (the default) covers Direct3D 1–11 on both builds.

Known issues: old games run at their own resolution (640×480) in the middle of the screen. Heavy 3D games can be slow:
the x86 code runs through FEX. In Mafia, now and then a stretched triangle may cross the screen (being investigated). On Mali, after No One Lives
Forever changes the display mode the desktop around the game turns green. Games that keep their settings in the
registry and cannot save them under Wine (Mafia's setup) need the key imported: `windsurf-pack` does it.

x86/x86-64 Android emulators (Android Studio's, LDPlayer, BlueStacks…) cannot run WindSurf: they run ARM code through a translator (`libndk_translation`, `libhoudini`) that does not deliver the signals Wine's exception handling needs, and `wineboot` stops with `c0000026`. Use a real ARM64 device.

What still needs real devices:

- **Vulkan presentation** goes through Wine's ANativeWindow proxy; the Android Vulkan loader may need more of that proxy than EGL does.
- **Desktop OpenGL**: Android's EGL only offers OpenGL ES, and WineD3D wants desktop OpenGL. Until a desktop-GL driver (Mesa Zink) is bundled, use the Vulkan renderer or DXVK for 3D games, and "None (2D/GDI)" for 2D games.
- **Audio recording**: the AAudio driver only plays; programs see no microphone.

## Repository layout

| Path | Contents |
|---|---|
| `android/` | Android app (Kotlin, plus Wine's `WineActivity.java`, adapted) and `installer/`, WindSurf Installer |
| `native/` | Rust workspace: `pad-proto`, `windsurf-core`, `windsurf-xinput`, `windsurf-launch` |
| `runtime/` | `build-runtime.sh`, the Wine patches and the Mali-only ones (`patches-mali/`) |
| `scripts/build-apk.sh` | Standalone APK |
| `tools/windsurf-pack/` | Windows tool that packs a game folder into its own APK |

## License

GNU LGPL 2.1 or later, like Wine (see `LICENSE`). `WineActivity.java` comes from Wine (LGPL 2.1+) and is marked as modified. Bundled components keep their licenses: FEX (MIT), DXVK (zlib), FreeType (FTL/GPLv2).

The licence covers WindSurf Android's own code only and grants no rights to the programs you run with it. See the legal notice at the top of this README.


## PS3 Emulation (ARMSX3 / RPCS3 ARM64)

WindSurf includes a separate native ARM64 PS3 emulator backend (module `:ps3`, running in an isolated `:ps3` process) powered by [ARMSX2/ARMSX3](https://github.com/ARMSX2/ARMSX3) `v1.10.5` (upstream RPCS3 for Android, GPL-2.0).

- Open **PS3 Emulator (ARMSX3)…** from WindSurf's home screen.
- Install official PS3 firmware (`PS3UPDAT.PUP`) via the file picker (no Sony firmware, keys, or games are bundled).
- Install `.pkg` files into `dev_hdd0`, open `.iso` / `EBOOT.BIN` files, add JB game folders, or boot the PS3 XMB.
- Reuses WindSurf's PCSX2-style on-screen controller overlay, layout editor, physical gamepad support, and rumble.
- Requires an ARM64 (ARMv8.1+ / ARMv8.2+) device with Vulkan support (Snapdragon 8 Gen 2 / 8s Gen 3 or better and 12+ GB RAM recommended).

By default, `:ps3:fetchPs3Core` downloads and SHA-256-verifies `libarmsx3-core.so` and `libarmsx3-jni.so` from the official GPL-2.0 ARMSX3 v1.10.5 release. Set `PS3_CORE_DIR` to use source-built libraries instead. See `NOTICE-PS3.md` for full attribution, checksums, and source-build instructions.

### Combined License

Because this branch integrates the GPL-2.0 ARMSX3 / RPCS3 core, the combined work is distributed under **GPL-2.0** (upgraded from LGPL-2.1 per LGPL-2.1 §3; see `LICENSE` and `NOTICE-PS3.md`).
