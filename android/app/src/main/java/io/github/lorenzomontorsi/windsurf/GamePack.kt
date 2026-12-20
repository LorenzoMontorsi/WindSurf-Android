package io.github.lorenzomontorsi.windsurf

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.os.Environment
import android.os.ParcelFileDescriptor
import org.json.JSONObject
import java.io.File
import java.io.IOException

/**
 * A game packed into the APK by windsurf-pack (tools/windsurf-pack).
 *
 * The APK then carries, next to the runtime:
 *   assets/game/game.json      what to run and the settings to start with
 *   assets/game/game.tar.zst   the game folder (stored uncompressed in the APK)
 *   assets/game/registry.reg   optional: the game's registry keys from the PC, imported
 *                              with regedit before the first start
 *
 * A game too big for an APK (4 GiB at most) has its archive in a separate file instead,
 * named in game.json ("data_file", "data_size"), that the user copies to the phone's
 * Download folder or to Android/obb/<package>/.
 *
 * The game is unpacked once into files/games/<id> and started straight away.
 * Files the game writes there (saves, settings) survive updates of the APK:
 * a newer pack is unpacked over them.
 */
class GamePack(private val context: Context) {
    class Info(
        val id: String,
        val title: String,
        /** Path of the program inside the game folder, with '/' separators. */
        val exe: String,
        val args: String,
        /** Changes whenever the packed files change. */
        val version: String,
        val settings: JSONObject?,
        /** Set when the pack carries registry settings: changes with them. */
        val registry: String,
        /** The game's archive when it is a separate file, not in the APK. */
        val dataFile: String?,
        val dataSize: Long,
    )

    val info: Info? by lazy {
        try {
            val json = context.assets.open("$ASSET_DIR/game.json").bufferedReader().use { JSONObject(it.readText()) }
            Info(
                id = json.getString("id").replace(Regex("[^A-Za-z0-9._-]"), "_"),
                title = json.optString("title", ""),
                exe = json.getString("exe").replace('\\', '/').trimStart('/'),
                args = json.optString("args", ""),
                version = json.optString("version", ""),
                settings = json.optJSONObject("settings"),
                registry = json.optString("registry", ""),
                dataFile = json.optString("data_file", "").substringAfterLast('/').ifEmpty { null },
                dataSize = json.optLong("data_size", -1),
            )
        } catch (_: IOException) {
            null
        } catch (_: org.json.JSONException) {
            null
        }
    }

    val isPresent get() = info != null

    private val dir get() = File(context.filesDir, "games/${info!!.id}")
    private val marker get() = File(dir, ".windsurf-pack")
    private val regMarker get() = File(dir, ".windsurf-registry")

    val gameDir get() = dir

    val exeFile get() = File(dir, info!!.exe)

    val isUnpacked get() = info?.let { marker.isFile && marker.readText() == it.version && exeFile.isFile } ?: false

    val needsDataFile get() = info?.dataFile != null

    /** A data file copied by the user to Download or elsewhere, that may be deleted now. */
    var leftoverData: File? = null
        private set

    fun forgetLeftover() {
        leftoverData = null
    }

    /** The separate data file, wherever the user put it; null when it is not there (yet). */
    fun findData(): File? {
        val info = info ?: return null
        val name = info.dataFile ?: return null
        val storage = Environment.getExternalStorageDirectory()
        val dirs = context.obbDirs.filterNotNull() +
            listOf(File(storage, Environment.DIRECTORY_DOWNLOADS), storage)
        for (d in dirs) {
            val f = File(d, name)
            if (f.isFile && f.length() == info.dataSize) return f
        }
        // renamed on the way (a browser adds " (1)"): any .obb of the right size
        for (d in dirs) {
            d.listFiles { f -> f.isFile && f.name.endsWith(".obb", true) && f.length() == info.dataSize }
                ?.firstOrNull()?.let { return it }
        }
        return null
    }

    /** Unpacks the game. Returns null or an error message. */
    fun unpack(progress: RuntimeManager.Progress): String? {
        val info = info ?: return null
        val fd: Int
        val offset: Long
        val total: Long
        var data: File? = null
        if (info.dataFile != null) {
            data = findData() ?: return context.getString(R.string.err_game_data, info.dataFile)
            try {
                fd = ParcelFileDescriptor.open(data, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
            } catch (e: IOException) {
                return e.toString()
            }
            offset = 0
            total = data.length()
        } else {
            val afd = try {
                context.assets.openFd("$ASSET_DIR/$ARCHIVE")
            } catch (e: IOException) {
                return e.toString()
            }
            total = afd.length
            fd = afd.parcelFileDescriptor.dup().detachFd()
            offset = afd.startOffset
            afd.close()
        }
        dir.mkdirs()
        val err = NativeBridge.extractRuntime(fd, offset, total, dir.path) { done ->
            progress.update(R.string.stage_game, if (total > 0) (done.toFloat() / total).coerceAtMost(1f) else -1f)
        }
        if (err == null) {
            marker.writeText(info.version)
            leftoverData = data
        }
        return err
    }

    /**
     * The registry settings to import before the game starts, as a .reg file, or null when
     * the pack has none or they were already imported. [winGameDir] is the game folder as
     * Wine sees it: it replaces the PC's folder in the keys.
     */
    fun pendingRegistry(winGameDir: String): File? {
        val info = info ?: return null
        if (info.registry.isEmpty() || (regMarker.isFile && regMarker.readText() == info.registry)) return null
        return try {
            val bytes = context.assets.open("$ASSET_DIR/$REGISTRY").use { it.readBytes() }
            var text = if (bytes.size >= 2 && bytes[0] == 0xff.toByte() && bytes[1] == 0xfe.toByte())
                String(bytes, 2, bytes.size - 2, Charsets.UTF_16LE) else String(bytes, Charsets.UTF_8)
            text = text.replace(GAME_DIR, winGameDir.trimEnd('\\').replace("\\", "\\\\"))
            val out = File(context.filesDir, "pack-registry.reg")
            out.writeBytes(byteArrayOf(0xff.toByte(), 0xfe.toByte()) + text.toByteArray(Charsets.UTF_16LE))
            out
        } catch (_: IOException) {
            null
        }
    }

    fun registryImported() {
        info?.let { regMarker.writeText(it.registry) }
    }

    /**
     * First start of this pack: take over the settings chosen when it was made, and stop
     * offering "Open with" for other programs (the APK is this game, not WindSurf).
     */
    fun applyOnce(prefs: Prefs) {
        val info = info ?: return
        if (prefs.sp.getString(KEY_APPLIED, null) == info.version) return
        val edit = prefs.sp.edit()
        info.settings?.let { s ->
            for (key in s.keys()) {
                when (val v = s.get(key)) {
                    is Boolean -> edit.putBoolean(key, v)
                    is Int -> edit.putInt(key, v)
                    is String -> edit.putString(key, v)
                }
            }
        }
        edit.putString(KEY_APPLIED, info.version).apply()
        context.packageManager.setComponentEnabledSetting(
            ComponentName(context, "io.github.lorenzomontorsi.windsurf.OpenWith"),
            PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
            PackageManager.DONT_KILL_APP,
        )
    }

    companion object {
        const val ASSET_DIR = "game"
        const val ARCHIVE = "game.tar.zst"
        const val REGISTRY = "registry.reg"
        /** Stands for the game folder in registry.reg (tools/windsurf-pack/src/registry.rs). */
        const val GAME_DIR = "@@WINDSURF_GAME_DIR@@"
        private const val KEY_APPLIED = "pack_applied"
    }
}
