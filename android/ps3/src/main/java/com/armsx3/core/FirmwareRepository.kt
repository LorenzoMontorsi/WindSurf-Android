package com.armsx3.core

import androidx.annotation.Keep
import java.io.File

/**
 * JNI callback receiver for libarmsx3-core.so firmware install / compile completion.
 */
@Keep
object FirmwareRepository {
    @Volatile
    var installedVersion: String? = null
        private set

    @Volatile
    var compiled: Boolean = false
        private set

    @Volatile
    var listener: ((version: String, compiled: Boolean) -> Unit)? = null

    private fun statusFile(): File? {
        val root = ARMSX3.rootDirectory
        if (root.isEmpty()) return null
        return File(root, "fw_status.txt")
    }

    fun load() {
        val f = statusFile() ?: return
        if (!f.isFile) return
        runCatching {
            val parts = f.readText().trim().split("|")
            installedVersion = parts.getOrNull(0)?.takeIf { it.isNotEmpty() }
            compiled = parts.getOrNull(1) == "compiled"
        }
    }

    private fun save(version: String, isCompiled: Boolean) {
        val f = statusFile() ?: return
        runCatching {
            f.parentFile?.mkdirs()
            f.writeText("$version|" + if (isCompiled) "compiled" else "installed")
        }
    }

    @Keep
    @JvmStatic
    fun onFirmwareInstalled(version: String) {
        installedVersion = version
        compiled = false
        save(version, false)
        listener?.invoke(version, false)
    }

    @Keep
    @JvmStatic
    fun onFirmwareCompiled(version: String) {
        installedVersion = version
        compiled = true
        save(version, true)
        listener?.invoke(version, true)
    }
}
