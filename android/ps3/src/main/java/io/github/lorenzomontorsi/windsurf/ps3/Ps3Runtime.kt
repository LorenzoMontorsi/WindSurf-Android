package io.github.lorenzomontorsi.windsurf.ps3

import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.util.Log
import com.armsx3.core.ARMSX3
import com.armsx3.core.FirmwareRepository
import com.armsx3.core.ProgressRepository
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

data class Ps3GameEntry(
    val title: String,
    val path: String,
    val source: String, // "installed" or "external"
)

/**
 * Manages the ARMSX3 (RPCS3 ARM64) native core lifecycle, firmware/PKG installation,
 * and game discovery inside WindSurf's isolated :ps3 process.
 */
object Ps3Runtime {
    private const val TAG = "WindSurf-PS3"
    private const val PREFS_NAME = "windsurf_ps3"
    private const val KEY_EXTERNAL_GAMES = "external_games"

    @Volatile
    private var pumpsStarted = false

    @Volatile
    private var cachedVersion: String? = null

    fun rootDir(context: Context): File {
        val base = context.getExternalFilesDir(null) ?: context.filesDir
        return File(base, "ps3").apply { mkdirs() }
    }

    fun rootPathWithSlash(context: Context): String {
        val path = rootDir(context).absolutePath
        return if (path.endsWith("/")) path else "$path/"
    }

    fun vshFile(context: Context): File =
        File(rootDir(context), "config/dev_flash/vsh/module/vsh.self")

    fun isFirmwareInstalled(context: Context): Boolean = vshFile(context).isFile

    @Synchronized
    fun ensureInitialized(context: Context): Result<String> {
        if (ARMSX3.initialized) {
            return Result.success(cachedVersion ?: runCatching { ARMSX3.instance.getVersion() }.getOrDefault("ARMSX3"))
        }
        return runCatching {
            val appCtx = context.applicationContext
            val coreLib = File(appCtx.applicationInfo.nativeLibraryDir, "libarmsx3-core.so")
            check(coreLib.isFile) { "Missing native PS3 core: ${coreLib.absolutePath}" }

            val armsx3 = ARMSX3.instance
            check(armsx3.openLibrary(coreLib.absolutePath)) {
                "Failed to dlopen ${coreLib.absolutePath} (requires ARM64 ARMv8.1+ CPU)"
            }

            val root = rootPathWithSlash(appCtx)
            ARMSX3.rootDirectory = root

            val cacheDir = File(appCtx.cacheDir, "ps3").apply { mkdirs() }
            runCatching { armsx3.setPrivateCacheDir(cacheDir.absolutePath) }

            val socInfo = if (Build.VERSION.SDK_INT >= 31) {
                Build.SOC_MODEL.takeIf { it.isNotBlank() && it != Build.UNKNOWN } ?: Build.HARDWARE
            } else {
                Build.HARDWARE
            }

            check(armsx3.initialize(root, "00000001", socInfo)) {
                "ARMSX3 core initialize() failed for root=$root"
            }
            ARMSX3.initialized = true
            FirmwareRepository.load()

            if (!pumpsStarted) {
                pumpsStarted = true
                Thread({
                    runCatching { armsx3.startMainThreadProcessor() }
                        .onFailure { Log.e(TAG, "Main thread processor exited", it) }
                }, "armsx3-main-processor").apply { isDaemon = true }.start()

                Thread({
                    runCatching { armsx3.processCompilationQueue() }
                        .onFailure { Log.e(TAG, "Compilation queue exited", it) }
                }, "armsx3-compile-queue").apply { isDaemon = true }.start()
            }

            val ver = runCatching { armsx3.getVersion() }.getOrNull()?.takeIf { it.isNotBlank() } ?: "ARMSX3 1.10.5"
            cachedVersion = ver
            Log.i(TAG, "Initialized PS3 core: $ver at $root")
            ver
        }
    }

    fun installFirmware(
        context: Context,
        pupUri: Uri,
        onProgress: (value: Long, max: Long, message: String?) -> Unit,
    ): Result<Boolean> = runCatching {
        ensureInitialized(context).getOrThrow()
        val pfd = context.contentResolver.openFileDescriptor(pupUri, "r")
            ?: error("Could not open selected PS3UPDAT.PUP file")
        val progressId = ProgressRepository.create { v, m, msg -> onProgress(v, m, msg) }
        try {
            // _armsx3_installFw wraps the fd in fs::file::from_native_handle without releasing it,
            // so detachFd() transfers ownership cleanly to native code.
            ARMSX3.instance.installFw(pfd.detachFd(), progressId)
        } finally {
            ProgressRepository.remove(progressId)
        }
    }

    fun installPackage(
        context: Context,
        pkgUri: Uri,
        onProgress: (value: Long, max: Long, message: String?) -> Unit,
    ): Result<Boolean> = runCatching {
        ensureInitialized(context).getOrThrow()
        val pfd = context.contentResolver.openFileDescriptor(pkgUri, "r")
            ?: error("Could not open selected file")
        val installable = ARMSX3.instance.isInstallableFile(pfd.fd)
        if (!installable) {
            pfd.close()
            return@runCatching false
        }
        val progressId = ProgressRepository.create { v, m, msg -> onProgress(v, m, msg) }
        try {
            ARMSX3.instance.install(pfd.detachFd(), progressId)
        } finally {
            ProgressRepository.remove(progressId)
        }
    }

    fun listGames(context: Context): List<Ps3GameEntry> {
        val seen = LinkedHashSet<String>()
        val out = mutableListOf<Ps3GameEntry>()

        // 1. Installed games in dev_hdd0/game/
        val root = rootDir(context)
        val gameDirs = listOf(
            File(root, "config/dev_hdd0/game"),
            File(root, "dev_hdd0/game"),
        )
        for (dir in gameDirs) {
            val children = dir.listFiles() ?: continue
            for (child in children) {
                if (!child.isDirectory) continue
                val eboot = File(child, "USRDIR/EBOOT.BIN")
                if (!eboot.isFile) continue
                val canonical = runCatching { eboot.canonicalPath }.getOrDefault(eboot.absolutePath)
                if (!seen.add(canonical)) continue
                val sfoTitle = parseSfoTitle(File(child, "PARAM.SFO"))
                val title = sfoTitle ?: child.name
                out += Ps3GameEntry(title = title, path = eboot.absolutePath, source = "installed")
            }
        }

        // 2. User-added external games (ISO, EBOOT.BIN, or JB folders)
        for (entry in loadExternalGames(context)) {
            if (!File(entry.path).exists()) continue
            val canonical = runCatching { File(entry.path).canonicalPath }.getOrDefault(entry.path)
            if (seen.add(canonical)) {
                out += entry
            }
        }

        return out.sortedBy { it.title.lowercase() }
    }

    fun addExternalGame(context: Context, path: String, suggestedTitle: String? = null): Ps3GameEntry {
        val file = File(path)
        val resolved = resolveBootableTarget(file)
        val title = suggestedTitle?.takeIf { it.isNotBlank() }
            ?: findSfoTitleNear(resolved)
            ?: file.nameWithoutExtension.ifBlank { file.name }
        val entry = Ps3GameEntry(title = title, path = resolved.absolutePath, source = "external")

        val list = loadExternalGames(context).filterNot { it.path == entry.path }.toMutableList()
        list.add(0, entry)
        saveExternalGames(context, list)
        return entry
    }

    fun removeExternalGame(context: Context, path: String) {
        val list = loadExternalGames(context).filterNot { it.path == path }
        saveExternalGames(context, list)
    }

    private fun resolveBootableTarget(file: File): File {
        if (file.isFile) return file
        val candidates = listOf(
            File(file, "PS3_GAME/USRDIR/EBOOT.BIN"),
            File(file, "USRDIR/EBOOT.BIN"),
            File(file, "EBOOT.BIN"),
        )
        return candidates.firstOrNull { it.isFile } ?: file
    }

    private fun findSfoTitleNear(target: File): String? {
        val dir = if (target.isDirectory) target else target.parentFile ?: return null
        val candidates = listOf(
            File(dir, "PARAM.SFO"),
            File(dir.parentFile ?: dir, "PARAM.SFO"),
            File(dir, "PS3_GAME/PARAM.SFO"),
        )
        for (c in candidates) {
            parseSfoTitle(c)?.let { return it }
        }
        return null
    }

    /**
     * Minimal Sony PSF (PARAM.SFO) parser extracting the UTF-8 "TITLE" value.
     */
    fun parseSfoTitle(sfo: File): String? {
        if (!sfo.isFile || sfo.length() > 1024 * 1024) return null
        return runCatching {
            val bytes = sfo.readBytes()
            if (bytes.size < 20) return null
            val buf = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
            if (buf.getInt(0) != 0x46535000) return null // " PSF"
            val keyTableStart = buf.getInt(8)
            val dataTableStart = buf.getInt(12)
            val entryCount = buf.getInt(16)
            for (i in 0 until entryCount) {
                val base = 20 + i * 16
                if (base + 16 > bytes.size) break
                val keyOffset = buf.getShort(base).toInt() and 0xFFFF
                val dataLen = buf.getInt(base + 4)
                val dataOffset = buf.getInt(base + 12)
                val keyPos = keyTableStart + keyOffset
                if (keyPos < 0 || keyPos >= bytes.size) continue
                var keyEnd = keyPos
                while (keyEnd < bytes.size && bytes[keyEnd] != 0.toByte()) keyEnd++
                val key = String(bytes, keyPos, keyEnd - keyPos, Charsets.UTF_8)
                if (key == "TITLE") {
                    val valPos = dataTableStart + dataOffset
                    if (valPos >= 0 && valPos + dataLen <= bytes.size) {
                        return String(bytes, valPos, dataLen, Charsets.UTF_8)
                            .trimEnd('\u0000')
                            .replace('\n', ' ')
                            .trim()
                            .takeIf { it.isNotEmpty() }
                    }
                }
            }
            null
        }.getOrNull()
    }

    /**
     * Resolves a document or tree URI from Android's storage picker to a real filesystem path.
     * Requires All Files Access (MANAGE_EXTERNAL_STORAGE) for external storage paths.
     */
    fun resolveUriToPath(context: Context, uri: Uri): String? {
        if (uri.scheme == "file") return uri.path
        if (uri.scheme != "content") return null

        if (uri.authority == "com.android.externalstorage.documents") {
            val docId = runCatching {
                if (DocumentsContract.isDocumentUri(context, uri)) {
                    DocumentsContract.getDocumentId(uri)
                } else {
                    DocumentsContract.getTreeDocumentId(uri)
                }
            }.getOrNull() ?: return null

            val split = docId.split(":", limit = 2)
            val vol = split.getOrNull(0) ?: return null
            val rel = split.getOrNull(1).orEmpty()
            return if (vol.equals("primary", ignoreCase = true)) {
                val base = Environment.getExternalStorageDirectory().absolutePath
                if (rel.isEmpty()) base else "$base/$rel"
            } else {
                if (rel.isEmpty()) "/storage/$vol" else "/storage/$vol/$rel"
            }
        }
        return null
    }

    private fun loadExternalGames(context: Context): List<Ps3GameEntry> {
        val raw = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getString(KEY_EXTERNAL_GAMES, null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList(arr.length()) {
                for (i in 0 until arr.length()) {
                    val o = arr.getJSONObject(i)
                    add(
                        Ps3GameEntry(
                            title = o.optString("title", "PS3 Game"),
                            path = o.optString("path", ""),
                            source = "external",
                        )
                    )
                }
            }.filter { it.path.isNotBlank() }
        }.getOrDefault(emptyList())
    }

    private fun saveExternalGames(context: Context, list: List<Ps3GameEntry>) {
        val arr = JSONArray()
        for (e in list) {
            arr.put(JSONObject().put("title", e.title).put("path", e.path))
        }
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_EXTERNAL_GAMES, arr.toString())
            .apply()
    }
}
