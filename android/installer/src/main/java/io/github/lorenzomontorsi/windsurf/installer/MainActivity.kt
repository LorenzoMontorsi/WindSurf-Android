package io.github.lorenzomontorsi.windsurf.installer

import android.app.Activity
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.PackageInstaller
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.GLES20
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.text.format.Formatter
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * Tells the user which GPU the phone has and installs the WindSurf build for it.
 *
 * WindSurf has one build per GPU family, published as separate GitHub releases tagged
 * vX.Y.Z-adreno and vX.Y.Z-mali. The newest release for the phone's family is downloaded
 * straight into a PackageInstaller session.
 */
class MainActivity : Activity() {

    private data class Release(val tag: String, val version: String, val url: String, val size: Long)

    private lateinit var status: TextView
    private lateinit var progress: ProgressBar
    private lateinit var buttons: LinearLayout
    private var busy = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val gpu = glRenderer()
        val family = family(gpu)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(dp(28), dp(40), dp(28), dp(28))
        }
        root.addView(ImageView(this).apply { setImageResource(R.mipmap.ic_launcher) }, LinearLayout.LayoutParams(dp(88), dp(88)))
        root.addView(text(getString(R.string.your_gpu), 16f, MUTED, top = 20))
        root.addView(text(gpu ?: getString(R.string.unknown_gpu), 30f, Color.WHITE, top = 6, bold = true))
        soc()?.let { root.addView(text(getString(R.string.soc, it), 14f, MUTED, top = 4)) }
        root.addView(
            text(
                if (family != null) getString(R.string.build_for, label(family)) else getString(R.string.unsupported),
                17f, ACCENT, top = 24,
            )
        )
        installedVersion()?.let { root.addView(text(getString(R.string.installed, it), 14f, MUTED, top = 8)) }
        buttons = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        root.addView(buttons, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(20) })
        progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { max = 1000; visibility = View.GONE }
        root.addView(progress, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(10)).apply { topMargin = dp(16) })
        status = text(getString(R.string.checking), 14f, MUTED, top = 12)
        root.addView(status)

        setContentView(ScrollView(this).apply {
            setBackgroundColor(BACKGROUND)
            isFillViewport = true
            addView(root)
        })

        val families = family?.let { listOf(it) } ?: listOf("adreno", "mali")
        thread {
            val found = try {
                families.map { it to latest(it) }
            } catch (e: Exception) {
                runOnUiThread { status.text = getString(R.string.offline, e.message ?: e.javaClass.simpleName) }
                return@thread
            }
            runOnUiThread {
                status.text = ""
                for ((fam, rel) in found) {
                    if (rel == null) {
                        status.text = getString(R.string.no_release, label(fam))
                        continue
                    }
                    val title = if (family != null) {
                        getString(R.string.download, rel.version, Formatter.formatShortFileSize(this, rel.size))
                    } else {
                        getString(R.string.download_for, label(fam))
                    }
                    buttons.addView(button(title) { install(rel) })
                }
            }
        }
    }

    // ------------------------------------------------------------------ detection

    /** GL_RENDERER of a throwaway OpenGL ES context: "Adreno (TM) 735", "Mali-G615 MC6"... */
    private fun glRenderer(): String? = try {
        val dpy = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        val ver = IntArray(2)
        EGL14.eglInitialize(dpy, ver, 0, ver, 1)
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        EGL14.eglChooseConfig(
            dpy, intArrayOf(EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT, EGL14.EGL_NONE), 0,
            configs, 0, 1, count, 0,
        )
        val ctx = EGL14.eglCreateContext(dpy, configs[0], EGL14.EGL_NO_CONTEXT, intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0)
        val surface = EGL14.eglCreatePbufferSurface(dpy, configs[0], intArrayOf(EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE), 0)
        EGL14.eglMakeCurrent(dpy, surface, surface, ctx)
        val renderer = GLES20.glGetString(GLES20.GL_RENDERER)
        EGL14.eglMakeCurrent(dpy, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        EGL14.eglDestroySurface(dpy, surface)
        EGL14.eglDestroyContext(dpy, ctx)
        renderer?.trim()?.takeIf { it.isNotEmpty() }
    } catch (e: Throwable) {
        null
    }

    private fun family(renderer: String?): String? {
        val r = renderer?.lowercase() ?: return null
        return when {
            "adreno" in r -> "adreno"
            "mali" in r || "immortalis" in r -> "mali"
            else -> null
        }
    }

    private fun label(family: String) = if (family == "adreno") "Adreno" else "Mali"

    private fun soc(): String? {
        if (Build.VERSION.SDK_INT >= 31) {
            val model = Build.SOC_MODEL.takeIf { it.isNotBlank() && it != Build.UNKNOWN }
            if (model != null) return listOf(Build.SOC_MANUFACTURER, model).filter { it.isNotBlank() && it != Build.UNKNOWN }.joinToString(" ")
        }
        return Build.HARDWARE.takeIf { it.isNotBlank() }
    }

    private fun installedVersion(): String? = try {
        packageManager.getPackageInfo(WINDSURF, 0).versionName
    } catch (e: Exception) {
        null
    }

    // ------------------------------------------------------------------ GitHub

    /** The newest published release tagged ...-<family> that has an APK. */
    private fun latest(family: String): Release? {
        val conn = URL(RELEASES).openConnection() as HttpURLConnection
        conn.setRequestProperty("Accept", "application/vnd.github+json")
        conn.setRequestProperty("User-Agent", "windsurf-installer")
        conn.connectTimeout = 15000
        conn.readTimeout = 15000
        val releases = conn.inputStream.bufferedReader().use { JSONArray(it.readText()) }
        for (i in 0 until releases.length()) {
            val r = releases.getJSONObject(i)
            val tag = r.optString("tag_name")
            if (r.optBoolean("draft") || r.optBoolean("prerelease") || !tag.endsWith("-$family")) continue
            val assets = r.optJSONArray("assets") ?: continue
            for (j in 0 until assets.length()) {
                val a = assets.getJSONObject(j)
                val name = a.optString("name")
                if (name.startsWith("WindSurf-Android-") && name.endsWith(".apk") && "debug" !in name) {
                    return Release(tag, tag.removePrefix("v"), a.getString("browser_download_url"), a.optLong("size"))
                }
            }
        }
        return null
    }

    // ------------------------------------------------------------------ install

    private fun install(rel: Release) {
        if (busy) return
        if (!packageManager.canRequestPackageInstalls()) {
            status.text = getString(R.string.allow_install)
            startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:$packageName")))
            return
        }
        busy = true
        setButtonsEnabled(false)
        progress.visibility = View.VISIBLE
        progress.progress = 0
        status.text = getString(R.string.downloading, 0)
        thread {
            val installer = packageManager.packageInstaller
            var sessionId = -1
            try {
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                    setAppPackageName(WINDSURF)
                    if (rel.size > 0) setSize(rel.size)
                }
                sessionId = installer.createSession(params)
                installer.openSession(sessionId).use { session ->
                    var conn = URL(rel.url).openConnection() as HttpURLConnection
                    conn.setRequestProperty("User-Agent", "windsurf-installer")
                    conn.connectTimeout = 15000
                    conn.readTimeout = 30000
                    val total = conn.contentLengthLong.takeIf { it > 0 } ?: rel.size
                    conn.inputStream.use { input ->
                        session.openWrite("base.apk", 0, total.takeIf { it > 0 } ?: -1).use { out ->
                            val buf = ByteArray(1 shl 16)
                            var done = 0L
                            var shown = -1
                            while (true) {
                                val n = input.read(buf)
                                if (n < 0) break
                                out.write(buf, 0, n)
                                done += n
                                val pct = if (total > 0) (done * 1000 / total).toInt() else 0
                                if (pct != shown) {
                                    shown = pct
                                    session.setStagingProgress(pct / 1000f)
                                    runOnUiThread {
                                        progress.progress = pct
                                        status.text = getString(R.string.downloading, pct / 10)
                                    }
                                }
                            }
                            session.fsync(out)
                        }
                    }
                    conn.disconnect()
                    runOnUiThread { status.text = getString(R.string.installing) }
                    val callback = Intent(this, MainActivity::class.java).setAction(ACTION_INSTALLED)
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                    session.commit(PendingIntent.getActivity(this, 0, callback, flags).intentSender)
                }
            } catch (e: Exception) {
                if (sessionId >= 0) runCatching { installer.abandonSession(sessionId) }
                runOnUiThread { finishInstall(getString(R.string.failed, e.message ?: e.javaClass.simpleName)) }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action != ACTION_INSTALLED) return
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (confirm != null) startActivity(confirm)
            }
            PackageInstaller.STATUS_SUCCESS -> {
                finishInstall(getString(R.string.done))
                buttons.addView(button(getString(R.string.open)) {
                    packageManager.getLaunchIntentForPackage(WINDSURF)?.let { startActivity(it) }
                })
            }
            else -> finishInstall(
                getString(R.string.failed, intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "?")
            )
        }
    }

    private fun finishInstall(message: String) {
        busy = false
        progress.visibility = View.GONE
        status.text = message
        setButtonsEnabled(true)
    }

    // ------------------------------------------------------------------ views

    private fun setButtonsEnabled(enabled: Boolean) {
        for (i in 0 until buttons.childCount) buttons.getChildAt(i).isEnabled = enabled
    }

    private fun text(s: String, size: Float, color: Int, top: Int = 0, bold: Boolean = false) = TextView(this).apply {
        text = s
        textSize = size
        setTextColor(color)
        gravity = Gravity.CENTER
        if (bold) typeface = Typeface.DEFAULT_BOLD
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(top) }
    }

    private fun button(title: String, onClick: () -> Unit) = Button(this).apply {
        text = title
        isAllCaps = false
        textSize = 16f
        setTextColor(Color.WHITE)
        background = GradientDrawable().apply { setColor(PRIMARY); cornerRadius = dp(14).toFloat() }
        setPadding(dp(16), dp(14), dp(16), dp(14))
        setOnClickListener { onClick() }
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) }
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()

    companion object {
        const val WINDSURF = "io.github.lorenzomontorsi.windsurf"
        const val RELEASES = "https://api.github.com/repos/LorenzoMontorsi/WindSurf-Android/releases?per_page=30"
        const val ACTION_INSTALLED = "io.github.lorenzomontorsi.windsurf.installer.INSTALLED"
        val BACKGROUND = Color.rgb(0x0E, 0x14, 0x1F)
        val PRIMARY = Color.rgb(0x1E, 0x6F, 0xD9)
        val ACCENT = Color.rgb(0x2F, 0xB3, 0xE8)
        val MUTED = Color.rgb(0x9A, 0xA7, 0xB8)
    }
}
