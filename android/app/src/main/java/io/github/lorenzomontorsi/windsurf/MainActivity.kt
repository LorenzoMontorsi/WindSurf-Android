package io.github.lorenzomontorsi.windsurf

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.view.View
import android.widget.Button
import android.widget.ProgressBar
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import java.io.File
import kotlin.concurrent.thread

/**
 * Home screen and the target of "Open with WindSurf" for .exe and .msi files.
 *
 * In an APK made by windsurf-pack it only prepares and starts the packed game ([GamePack]).
 */
class MainActivity : AppCompatActivity() {
    private lateinit var rt: RuntimeManager
    private lateinit var launcher: Launcher
    private lateinit var pack: GamePack
    private lateinit var status: TextView
    private lateinit var progress: ProgressBar
    private var busy = false
    /** Back from the storage access settings: look for the game data again. */
    private var retryOnResume = false
    /** File received from another app, run as soon as the runtime is ready. */
    private var pending: Uri? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        rt = RuntimeManager(this)
        launcher = Launcher(this)
        pack = GamePack(this)
        status = findViewById(R.id.status)
        progress = findViewById(R.id.progress)

        findViewById<Button>(R.id.btn_open).setOnClickListener {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), REQ_OPEN)
        }
        findViewById<Button>(R.id.btn_winecfg).setOnClickListener { runCommand("C:\\windows\\system32\\winecfg.exe") }
        findViewById<Button>(R.id.btn_files).setOnClickListener { runCommand("C:\\windows\\system32\\winefile.exe") }
        findViewById<Button>(R.id.btn_cmd).setOnClickListener { runCommand("C:\\windows\\system32\\cmd.exe") }
        findViewById<Button>(R.id.btn_ps3).setOnClickListener { startActivity(Intent(this, io.github.lorenzomontorsi.windsurf.ps3.Ps3LauncherActivity::class.java)) }
        findViewById<Button>(R.id.btn_settings).setOnClickListener { startActivity(Intent(this, SettingsActivity::class.java)) }
        findViewById<Button>(R.id.btn_download).setOnClickListener { install { p -> rt.download(p) } }
        findViewById<Button>(R.id.btn_import).setOnClickListener {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), REQ_RUNTIME)
        }
        findViewById<Button>(R.id.btn_storage).setOnClickListener { requestStorage() }
        findViewById<Button>(R.id.btn_reset).setOnClickListener { confirmResetPrefix() }

        if (pack.isPresent) {
            pack.applyOnce(Prefs(this))
            pack.info?.title?.takeIf { it.isNotEmpty() }?.let { title = it }
            findViewById<View>(R.id.btn_open).visibility = View.GONE
            findViewById<View>(R.id.btn_ps3).visibility = View.GONE
        } else {
            handleIntent(intent)
        }
        ensureRuntime()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (!pack.isPresent) handleIntent(intent)
        if (!busy) launchPending()
    }

    override fun onResume() {
        super.onResume()
        refresh()
        if (retryOnResume) {
            retryOnResume = false
            launchGame()
        }
    }

    private fun handleIntent(intent: Intent?) {
        val uri = when (intent?.action) {
            Intent.ACTION_VIEW -> intent.data
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri
            }
            else -> null
        } ?: return
        pending = uri
    }

    // ---------------------------------------------------------------- runtime

    private fun ensureRuntime() {
        when {
            rt.bundledUpdateAvailable -> install { p -> rt.installBundled(p) }
            rt.isInstalled -> launchPending()
            else -> refresh() // offer download / import
        }
    }

    private fun install(job: (RuntimeManager.Progress) -> String?) {
        if (busy) return
        busy = true
        refresh()
        thread(name = "runtime-install") {
            val err = job { stage, fraction ->
                runOnUiThread {
                    status.text = getString(stage)
                    progress.isIndeterminate = fraction < 0
                    if (fraction >= 0) progress.progress = (fraction * 1000).toInt()
                }
            }
            runOnUiThread {
                busy = false
                refresh()
                if (err != null) {
                    AlertDialog.Builder(this).setTitle(R.string.err_install_title).setMessage(err)
                        .setPositiveButton(android.R.string.ok, null).show()
                } else {
                    launchPending()
                }
            }
        }
    }

    private fun refresh() {
        val ready = rt.isInstalled && !busy
        progress.visibility = if (busy) View.VISIBLE else View.GONE
        if (!busy) {
            status.text = if (rt.isInstalled) getString(R.string.runtime_ready, rt.installedVersion)
            else getString(R.string.runtime_missing)
        }
        for (id in listOf(R.id.btn_open, R.id.btn_winecfg, R.id.btn_files, R.id.btn_cmd, R.id.btn_reset)) {
            findViewById<View>(id).isEnabled = ready
        }
        val canGetRuntime = !busy && (!rt.isInstalled || rt.bundledVersion == null)
        findViewById<View>(R.id.btn_download).visibility = if (canGetRuntime) View.VISIBLE else View.GONE
        findViewById<View>(R.id.btn_import).visibility = if (canGetRuntime) View.VISIBLE else View.GONE
        findViewById<View>(R.id.btn_storage).visibility = if (hasStorageAccess()) View.GONE else View.VISIBLE
    }

    // ---------------------------------------------------------------- launching

    private fun launchPending() {
        if (pack.isPresent) {
            launchGame()
            return
        }
        val uri = pending ?: return
        if (!rt.isInstalled) return
        pending = null
        if (!hasStorageAccess()) requestStorage()
        status.text = getString(R.string.preparing, launcher.displayName(uri) ?: "")
        thread(name = "resolve") {
            try {
                val target = launcher.resolve(uri)
                val intent = launcher.intentFor(target)
                runOnUiThread { startActivity(intent) }
            } catch (e: Exception) {
                runOnUiThread {
                    refresh()
                    AlertDialog.Builder(this).setMessage(e.message ?: e.toString())
                        .setPositiveButton(android.R.string.ok, null).show()
                }
            }
        }
    }

    /** Unpacks the packed game if needed, then starts it. */
    private fun launchGame() {
        if (!rt.isInstalled || busy) return
        if (!pack.isUnpacked) {
            if (pack.needsDataFile && pack.findData() == null) {
                askForData()
                return
            }
            // install() comes back here when it is done
            install { p -> pack.unpack(p) }
            return
        }
        pack.leftoverData?.let { data ->
            offerToDelete(data)
            return
        }
        try {
            val target = Launcher.Target(pack.exeFile.path, NativeBridge.FileKind.PE_OTHER, false)
            // the game's registry settings, brought from the PC: imported once per pack
            val before = pack.pendingRegistry(launcher.toWindowsPath(pack.gameDir.path))?.let { reg ->
                listOf("run\tC:\\windows\\regedit.exe\t/S ${Launcher.quoteArg(launcher.toWindowsPath(reg.path))}\tC:\\windows")
            } ?: emptyList()
            startActivity(launcher.intentFor(target, pack.info?.args ?: "", before))
            if (before.isNotEmpty()) pack.registryImported()
            finish()
        } catch (e: Launcher.LaunchException) {
            AlertDialog.Builder(this).setMessage(e.message).setPositiveButton(android.R.string.ok, null).show()
        }
    }

    /** A game too big for its APK: its data file must be copied to the phone first. */
    private fun askForData() {
        val info = pack.info ?: return
        val size = android.text.format.Formatter.formatFileSize(this, info.dataSize)
        var msg = getString(R.string.game_data_message, info.dataFile, size, packageName)
        val access = hasStorageAccess()
        if (!access) msg += "\n\n" + getString(R.string.game_data_access)
        AlertDialog.Builder(this)
            .setTitle(R.string.game_data_title)
            .setMessage(msg)
            .setPositiveButton(if (access) R.string.retry else R.string.allow_access) { _, _ ->
                if (access) launchGame() else {
                    retryOnResume = true
                    requestStorage()
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .setCancelable(false)
            .show()
    }

    /** The game is unpacked: its data file, in Download, only takes room now. */
    private fun offerToDelete(data: File) {
        val size = android.text.format.Formatter.formatFileSize(this, data.length())
        val go = { pack.forgetLeftover(); launchGame() }
        AlertDialog.Builder(this)
            .setTitle(R.string.game_data_done_title)
            .setMessage(getString(R.string.game_data_done_message, data.name, size))
            .setPositiveButton(R.string.delete) { _, _ -> data.delete(); go() }
            .setNegativeButton(R.string.keep) { _, _ -> go() }
            .setCancelable(false)
            .show()
    }

    private fun runCommand(program: String) {
        try {
            startActivity(launcher.intentForCommand(program))
        } catch (e: Launcher.LaunchException) {
            AlertDialog.Builder(this).setMessage(e.message).setPositiveButton(android.R.string.ok, null).show()
        }
    }

    private fun confirmResetPrefix() {
        AlertDialog.Builder(this)
            .setTitle(R.string.reset_title)
            .setMessage(R.string.reset_message)
            .setPositiveButton(R.string.reset_confirm) { _, _ ->
                thread {
                    File(filesDir, "prefix").deleteRecursively()
                    runOnUiThread { refresh() }
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data
        if (resultCode != Activity.RESULT_OK || uri == null) return
        when (requestCode) {
            REQ_OPEN -> { pending = uri; launchPending() }
            REQ_RUNTIME -> install { p -> rt.installFrom(uri, p) }
        }
    }

    // ---------------------------------------------------------------- storage

    private fun hasStorageAccess(): Boolean =
        if (Build.VERSION.SDK_INT >= 30) Environment.isExternalStorageManager()
        else checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

    /** Games read the files next to their .exe, so WindSurf needs access to shared storage. */
    private fun requestStorage() {
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName")))
            } catch (_: Exception) {
                startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
            }
        } else {
            requestPermissions(arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE), REQ_STORAGE)
        }
    }

    companion object {
        private const val REQ_OPEN = 1
        private const val REQ_RUNTIME = 2
        private const val REQ_STORAGE = 3
    }
}
