package com.armsx3.core

import android.view.Surface
import androidx.annotation.Keep

enum class Digital1Flags(val bit: Int) {
    None(0),
    CELL_PAD_CTRL_SELECT(0x00000001),
    CELL_PAD_CTRL_L3(0x00000002),
    CELL_PAD_CTRL_R3(0x00000004),
    CELL_PAD_CTRL_START(0x00000008),
    CELL_PAD_CTRL_UP(0x00000010),
    CELL_PAD_CTRL_RIGHT(0x00000020),
    CELL_PAD_CTRL_DOWN(0x00000040),
    CELL_PAD_CTRL_LEFT(0x00000080),
    CELL_PAD_CTRL_PS(0x00000100),
}

enum class Digital2Flags(val bit: Int) {
    None(0),
    CELL_PAD_CTRL_L2(0x00000001),
    CELL_PAD_CTRL_R2(0x00000002),
    CELL_PAD_CTRL_L1(0x00000004),
    CELL_PAD_CTRL_R1(0x00000008),
    CELL_PAD_CTRL_TRIANGLE(0x00000010),
    CELL_PAD_CTRL_CIRCLE(0x00000020),
    CELL_PAD_CTRL_CROSS(0x00000040),
    CELL_PAD_CTRL_SQUARE(0x00000080),
}

enum class EmulatorState {
    Stopped,
    Loading,
    Stopping,
    Running,
    Paused,
    Frozen,
    Ready,
    Starting;

    companion object {
        fun fromInt(value: Int): EmulatorState = entries.getOrNull(value) ?: Stopped
    }
}

enum class BootResult {
    NoErrors,
    GenericError,
    NothingToBoot,
    WrongDiscLocation,
    InvalidFileOrFolder,
    InvalidBDvdFolder,
    InstallFailed,
    DecryptionError,
    FileCreationError,
    FirmwareMissing,
    FirmwareVersion,
    UnsupportedDiscType,
    SavestateCorrupted,
    SavestateVersionUnsupported,
    StillRunning,
    AlreadyAdded,
    CurrentlyRestricted,
    DatabaseConfigMissing;

    companion object {
        fun fromInt(value: Int): BootResult = entries.getOrNull(value) ?: GenericError
    }
}

/**
 * JNI bridge to libarmsx3-jni.so -> libarmsx3-core.so (ARMSX2/ARMSX3, GPL-2.0).
 * Package and class name must remain com.armsx3.core.ARMSX3 to match JNI exports.
 */
@Keep
class ARMSX3 {
    external fun openLibrary(path: String): Boolean
    external fun getLibraryVersion(path: String): String?
    external fun setPrivateCacheDir(dir: String)
    external fun initialize(rootDir: String, user: String, socInfo: String): Boolean
    external fun installFw(fd: Int, progressId: Long): Boolean
    external fun install(fd: Int, progressId: Long): Boolean
    external fun isInstallableFile(fd: Int): Boolean
    external fun boot(path: String): Int
    external fun surfaceEvent(surface: Surface, event: Int): Boolean
    external fun surfaceSizeChanged(width: Int, height: Int)
    external fun overlayPadData(
        port: Int,
        digital1: Int,
        digital2: Int,
        leftStickX: Int,
        leftStickY: Int,
        rightStickX: Int,
        rightStickY: Int,
    ): Boolean
    external fun getPadRumble(port: Int): Int
    external fun processCompilationQueue(): Boolean
    external fun startMainThreadProcessor(): Boolean
    external fun collectGameInfo(rootDir: String, progressId: Long): Boolean
    external fun systemInfo(): String
    external fun settingsGet(path: String): String
    external fun settingsSet(path: String, value: String): Boolean
    external fun getState(): Int
    external fun kill()
    external fun resume()
    external fun pause()
    external fun setAppBackgrounded(backgrounded: Boolean)
    external fun openHomeMenu()
    external fun getTitleId(): String
    external fun getTitle(): String?
    external fun takeGameError(): String
    external fun getVersion(): String
    external fun setCustomDriver(path: String, libraryName: String, hookDir: String): Boolean

    companion object {
        const val SURFACE_CREATED = 0
        const val SURFACE_CHANGED = 1
        const val SURFACE_DESTROYED = 2

        @Volatile
        var rootDirectory: String = ""

        @Volatile
        var initialized: Boolean = false

        val instance: ARMSX3 by lazy {
            System.loadLibrary("armsx3-jni")
            ARMSX3()
        }
    }
}
