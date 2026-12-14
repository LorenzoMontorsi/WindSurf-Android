package io.github.lorenzomontorsi.windsurf

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Installs the Wine runtime (built by runtime/build-runtime.sh) into the app's files directory.
 *
 * Layout, as WineActivity expects it:
 *   files/arm64-v8a/{bin,lib}      Wine, FEX
 *   files/share/wine               Wine data
 *   files/windsurf-runtime/        XInput DLLs, DXVK, version.txt
 *   files/prefix                   the Windows prefix (created by Wine on first start)
 */
class RuntimeManager(private val context: Context) {
    val filesDir: File = context.filesDir
    val runtimeExtras = File(filesDir, "windsurf-runtime")
    val prefix = File(filesDir, "prefix")

    val installedVersion: String?
        get() = File(runtimeExtras, "version.txt").takeIf { it.isFile }?.readText()?.trim()

    val bundledVersion: String? by lazy {
        try {
            context.assets.open("$ASSET_DIR/version.txt").bufferedReader().use { it.readText().trim() }
        } catch (_: IOException) {
            null
        }
    }

    val isInstalled get() = File(filesDir, "$ABI/bin/wineserver").canExecute() && installedVersion != null

    /** The APK carries a runtime newer than (or different from) the installed one. */
    val bundledUpdateAvailable get() = bundledVersion != null && bundledVersion != installedVersion

    fun interface Progress {
        /** [fraction] in 0..1, or -1 if unknown. */
        fun update(stage: Int, fraction: Float)
    }

    /** Installs the runtime packed in the APK. Returns null or an error message. */
    fun installBundled(progress: Progress): String? {
        val afd = try {
            context.assets.openFd("$ASSET_DIR/$ARCHIVE")
        } catch (e: IOException) {
            return context.getString(R.string.err_no_bundled_runtime)
        }
        val total = afd.length
        val fd = afd.parcelFileDescriptor.dup().detachFd()
        val offset = afd.startOffset
        afd.close()
        return extract(fd, offset, total, progress)
    }

    /** Installs a runtime archive chosen by the user. */
    fun installFrom(uri: Uri, progress: Progress): String? {
        val pfd = context.contentResolver.openFileDescriptor(uri, "r") ?: return "cannot open $uri"
        val total = pfd.statSize
        return extract(pfd.detachFd(), 0, -1, progress, total)
    }

    /** Downloads the runtime from the latest GitHub release, then installs it. */
    fun download(progress: Progress): String? {
        val tmp = File(context.cacheDir, ARCHIVE)
        try {
            var conn = URL(BuildConfig.RUNTIME_URL).openConnection() as HttpURLConnection
            conn.instanceFollowRedirects = true
            conn.connectTimeout = 20_000
            conn.readTimeout = 60_000
            if (conn.responseCode !in 200..299) return "HTTP ${conn.responseCode}"
            val total = conn.contentLengthLong
            conn.inputStream.use { input ->
                tmp.outputStream().use { out ->
                    val buf = ByteArray(1 shl 16)
                    var done = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        done += n
                        progress.update(R.string.stage_downloading, if (total > 0) done.toFloat() / total else -1f)
                    }
                }
            }
            conn.disconnect()
        } catch (e: IOException) {
            tmp.delete()
            return e.toString()
        }
        val pfd = ParcelFileDescriptor.open(tmp, ParcelFileDescriptor.MODE_READ_ONLY)
        val err = extract(pfd.detachFd(), 0, -1, progress, tmp.length())
        tmp.delete()
        return err
    }

    private fun extract(fd: Int, offset: Long, length: Long, progress: Progress, size: Long = length): String? {
        progress.update(R.string.stage_removing, -1f)
        for (name in listOf(ABI, "share", runtimeExtras.name)) File(filesDir, name).deleteRecursively()
        return NativeBridge.extractRuntime(fd, offset, length, filesDir.path) { done ->
            progress.update(R.string.stage_extracting, if (size > 0) (done.toFloat() / size).coerceAtMost(1f) else -1f)
        }
    }

    companion object {
        const val ABI = "arm64-v8a"
        const val ASSET_DIR = "runtime"
        const val ARCHIVE = "windsurf-runtime-arm64.tar.zst"
    }
}
