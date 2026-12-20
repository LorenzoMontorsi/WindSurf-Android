package io.github.lorenzomontorsi.windsurf

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.system.Os
import org.winehq.wine.WineActivity
import java.io.File

/**
 * Turns "the user opened this file" into a WineActivity launch.
 *
 * The program runs through windsurf-launch.exe (native ARM64, no console), which first applies
 * the settings to the prefix (registry, XInput and DXVK DLLs) and then starts the program.
 */
class Launcher(private val context: Context) {
    private val rt = RuntimeManager(context)
    private val prefs = Prefs(context)
    private val stateDir = File(context.filesDir, "windsurf").apply { mkdirs() }
    val padFile = File(stateDir, "pad.shm")

    data class Target(val unixPath: String, val kind: NativeBridge.FileKind, val copied: Boolean)

    class LaunchException(message: String) : Exception(message)

    // ------------------------------------------------------------ resolving

    /** Finds a real path for [uri], or copies the file into the app if there is none. */
    fun resolve(uri: Uri): Target {
        val kind = probe(uri)
        realPath(uri)?.let { return Target(it, kind, false) }
        return Target(copyIn(uri).path, kind, true)
    }

    private fun probe(uri: Uri): NativeBridge.FileKind = try {
        context.contentResolver.openFileDescriptor(uri, "r")?.let { NativeBridge.FileKind.of(NativeBridge.probeFile(it.detachFd())) }
            ?: NativeBridge.FileKind.UNKNOWN
    } catch (e: Exception) {
        NativeBridge.FileKind.UNKNOWN
    }

    /**
     * A file opened from a file manager usually lives in shared storage. Using it in place
     * (instead of a copy) lets the program find the files next to it, which games need.
     */
    private fun realPath(uri: Uri): String? {
        if (uri.scheme == "file") return uri.path?.takeIf { File(it).canRead() }

        // 1. ask the kernel which file the descriptor points to
        try {
            context.contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                val link = Os.readlink("/proc/self/fd/${pfd.fd}")
                normalize(link)?.let { return it }
            }
        } catch (_: Exception) {
        }

        // 2. external storage documents: "primary:Download/game.exe"
        if (uri.authority == "com.android.externalstorage.documents") {
            try {
                val id = DocumentsContract.getDocumentId(uri)
                val (vol, rel) = id.split(':', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
                val base = if (vol == "primary") Environment.getExternalStorageDirectory().path else "/storage/$vol"
                File(base, rel).takeIf { it.canRead() }?.let { return it.path }
            } catch (_: Exception) {
            }
        }

        // 3. many file managers put the path in the URI itself
        val p = uri.path ?: return null
        for (marker in listOf("/storage/", "/sdcard/")) {
            val i = p.indexOf(marker)
            if (i >= 0) normalize(p.substring(i))?.let { return it }
        }
        return null
    }

    private fun normalize(path: String): String? {
        val p = path
            .replace(Regex("^/mnt/user/\\d+/emulated/"), "/storage/emulated/")
            .replace(Regex("^/mnt/runtime/\\w+/emulated/"), "/storage/emulated/")
            .replace(Regex("^/sdcard/"), "/storage/emulated/0/")
        return p.takeIf { it.startsWith("/") && File(it).canRead() }
    }

    private fun copyIn(uri: Uri): File {
        val name = displayName(uri)?.replace(Regex("[\\\\/:*?\"<>|]"), "_") ?: "program.exe"
        val dir = File(context.filesDir, "imported").apply { mkdirs() }
        val dest = File(dir, name)
        context.contentResolver.openInputStream(uri)?.use { input ->
            dest.outputStream().use { input.copyTo(it, 1 shl 16) }
        } ?: throw LaunchException(context.getString(R.string.err_cannot_read))
        return dest
    }

    fun displayName(uri: Uri): String? = try {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: uri.lastPathSegment?.substringAfterLast('/')
    } catch (_: Exception) {
        uri.lastPathSegment?.substringAfterLast('/')
    }

    // ------------------------------------------------------------ paths

    private val storageRoot: String = Environment.getExternalStorageDirectory().path

    /** D: is shared storage once the prefix exists; everything is also reachable through Z: = /. */
    private fun ensureDriveD(): Boolean {
        if (!prefs.mapStorageToD) return false
        val dos = File(rt.prefix, "dosdevices")
        if (!dos.isDirectory) return false // never create it ourselves: Wine sets up a missing prefix
        val d = File(dos, "d:")
        return try {
            if (!d.exists()) Os.symlink(storageRoot, d.path)
            true
        } catch (_: Exception) {
            false
        }
    }

    fun toWindowsPath(unix: String): String {
        if (ensureDriveD() && (unix == storageRoot || unix.startsWith("$storageRoot/"))) {
            return "D:" + unix.removePrefix(storageRoot).ifEmpty { "/" }.replace('/', '\\')
        }
        return "Z:" + unix.replace('/', '\\')
    }

    // ------------------------------------------------------------ launching

    /** Intent that runs the opened file: a program, or an installer package. */
    fun intentFor(target: Target, args: String = "", before: List<String> = emptyList()): Intent {
        val win = toWindowsPath(target.unixPath)
        val step = when (target.kind) {
            NativeBridge.FileKind.MSI -> "msi\t$win"
            NativeBridge.FileKind.UNKNOWN -> {
                if (target.unixPath.endsWith(".msi", true)) "msi\t$win"
                else throw LaunchException(context.getString(R.string.err_not_windows_program))
            }
            else -> "run\t$win\t$args\t${win.substringBeforeLast('\\')}"
        }
        return intentWithPlan((before + step).joinToString("\n"))
    }

    /** Intent that runs a program of the prefix, such as winecfg. */
    fun intentForCommand(program: String, args: String = ""): Intent =
        intentWithPlan("run\t$program\t$args\tC:\\windows")

    private fun intentWithPlan(lastStep: String): Intent {
        if (!rt.isInstalled) throw LaunchException(context.getString(R.string.err_runtime_missing))
        val plan = buildString {
            appendLine("# written by the WindSurf app")
            val renderer = when (prefs.renderer) {
                Prefs.Renderer.OPENGL -> "gl"
                Prefs.Renderer.VULKAN -> "vulkan"
                Prefs.Renderer.GDI -> "no3d"
            }
            appendLine("reg\tHKCU\tSoftware\\Wine\\Direct3D\trenderer\tsz\t$renderer")
            // x86 emulation: FEX for 64-bit (ARM64EC) and 32-bit (WOW64) programs
            appendLine("reg\tHKLM\tSoftware\\Microsoft\\Wow64\\amd64\t\tsz\tlibarm64ecfex.dll")
            appendLine("reg\tHKLM\tSoftware\\Microsoft\\Wow64\\x86\t\tsz\tlibwow64fex.dll")
            for (name in XINPUT_NAMES) {
                appendLine("copy\t${extra("xinput\\x64\\xinput1_4.dll")}\tC:\\windows\\system32\\$name.dll")
                appendLine("copy\t${extra("xinput\\x86\\xinput1_4.dll")}\tC:\\windows\\syswow64\\$name.dll")
            }
            if (prefs.dxvk) {
                for ((src, dst) in listOf("x64" to "system32", "x32" to "syswow64")) {
                    File(rt.runtimeExtras, "dxvk/$src").listFiles { f -> f.name.endsWith(".dll") }?.forEach { f ->
                        appendLine("copy\t${extra("dxvk\\$src\\${f.name}")}\tC:\\windows\\$dst\\${f.name}")
                    }
                }
            }
            appendLine(lastStep)
        }
        val planFile = File(stateDir, "launch.plan")
        planFile.writeText(plan)

        // WineActivity turns this file into WINEDEBUG + WINEDEBUGLOG (files/log)
        val debugFile = File(context.filesDir, "winedebug")
        prefs.wineDebug?.let { debugFile.writeText(it) } ?: debugFile.delete()

        val d3d = if (prefs.dxvk) "n,b" else "b"
        val env = arrayOf(
            "WINEDLLOVERRIDES=${XINPUT_NAMES.joinToString(",")}=n,b;d3d8,d3d9,d3d10core,d3d11,dxgi=$d3d",
            "HODLL=libwow64fex.dll",
            "WINDSURF_PAD=" + toZ(padFile.path),
            "DXVK_LOG_LEVEL=none",
            "WINEFSYNC=0",
            // FEX: 80-bit x87 and ordered vector/memcpy accesses cost a lot on ARM
            // (Mafia: 7 -> 13 fps on a Snapdragon 8s Gen 3). Scalar TSO stays on: the
            // lock-free wined3d command queue depends on it (without it Mafia's command
            // stream got corrupted). Release stores also order earlier vector stores.
            "FEX_TSOENABLED=1",
            "FEX_VECTORTSOENABLED=" + (if (prefs.accurateX86) "1" else "0"),
            "FEX_MEMCPYSETTSOENABLED=" + (if (prefs.accurateX86) "1" else "0"),
            "FEX_X87REDUCEDPRECISION=" + (if (prefs.accurateX86) "0" else "1"),
        )
        // WineActivity splits this on spaces outside quotes
        val cmdline = "\"" + toZ(File(rt.runtimeExtras, "bin/windsurf-launch.exe").path) + "\" \"" +
            toZ(planFile.path) + "\""
        return Intent(context, WineActivity::class.java)
            .putExtra(WineActivity.EXTRA_CMDLINE, cmdline)
            .putExtra(WineActivity.EXTRA_ENV, env)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    }

    private fun toZ(unix: String) = "Z:" + unix.replace('/', '\\')
    private fun extra(rel: String) = toZ(rt.runtimeExtras.path) + "\\" + rel

    companion object {
        val XINPUT_NAMES = listOf("xinput1_1", "xinput1_2", "xinput1_3", "xinput1_4", "xinput9_1_0")

        /** Quotes a path for a command line when it has spaces. */
        fun quoteArg(s: String) = if (s.contains(' ') || s.contains('\t')) "\"$s\"" else s

        fun isWindowsFileName(name: String?) =
            name != null && (name.endsWith(".exe", true) || name.endsWith(".msi", true))
    }
}
