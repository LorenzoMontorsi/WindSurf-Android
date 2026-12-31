package io.github.lorenzomontorsi.windsurf.ps3

import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import io.github.lorenzomontorsi.windsurf.R
import kotlin.concurrent.thread

/**
 * PS3 emulator launcher inside WindSurf, backed by ARMSX3 (upstream RPCS3 ARM64 core).
 * Runs in the :ps3 process so firmware/PKG installs and game execution share one core instance.
 */
class Ps3LauncherActivity : AppCompatActivity() {
    private lateinit var statusView: TextView
    private lateinit var progressView: ProgressBar
    private lateinit var gamesContainer: LinearLayout
    private lateinit var emptyGamesView: TextView
    private lateinit var btnInstallFw: Button
    private lateinit var btnInstallPkg: Button
    private lateinit var btnOpenGame: Button
    private lateinit var btnAddFolder: Button
    private lateinit var btnBootXmb: Button

    private var coreVersion: String? = null
    private var coreError: String? = null
    private var busy = false

    private val pickFirmware = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) runInstallFirmware(uri)
    }

    private val pickPkg = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) runInstallPkg(uri)
    }

    private val pickGameFile = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) handlePickedGameUri(uri, launchImmediately = true)
    }

    private val pickGameFolder = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) handlePickedGameUri(uri, launchImmediately = false)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_ps3_launcher)
        supportActionBar?.setDisplayHomeAsUpEnabled(true)

        statusView = findViewById(R.id.ps3_status)
        progressView = findViewById(R.id.ps3_progress)
        gamesContainer = findViewById(R.id.ps3_games_list)
        emptyGamesView = findViewById(R.id.ps3_empty_games)
        btnInstallFw = findViewById(R.id.btn_ps3_install_fw)
        btnInstallPkg = findViewById(R.id.btn_ps3_install_pkg)
        btnOpenGame = findViewById(R.id.btn_ps3_open_game)
        btnAddFolder = findViewById(R.id.btn_ps3_add_folder)
        btnBootXmb = findViewById(R.id.btn_ps3_boot_xmb)

        btnInstallFw.setOnClickListener { pickFirmware.launch(arrayOf("*/*")) }
        btnInstallPkg.setOnClickListener { pickPkg.launch(arrayOf("*/*")) }
        btnOpenGame.setOnClickListener { pickGameFile.launch(arrayOf("*/*")) }
        btnAddFolder.setOnClickListener { pickGameFolder.launch(null) }
        btnBootXmb.setOnClickListener {
            launchGame(Ps3Runtime.vshFile(this).absolutePath, "PS3 XMB")
        }

        refreshUi()
        initCore()
    }

    override fun onResume() {
        super.onResume()
        refreshUi()
    }

    override fun onSupportNavigateUp(): Boolean {
        finish()
        return true
    }

    private fun initCore() {
        busy = true
        refreshUi()
        thread(name = "ps3-init") {
            val result = Ps3Runtime.ensureInitialized(this)
            runOnUiThread {
                busy = false
                result.onSuccess { ver ->
                    coreVersion = ver
                    coreError = null
                }.onFailure { err ->
                    coreError = err.message ?: err.toString()
                }
                refreshUi()
            }
        }
    }

    private fun runInstallFirmware(uri: Uri) {
        if (busy) return
        busy = true
        progressView.isIndeterminate = true
        statusView.setText(R.string.ps3_installing_fw)
        refreshUi()
        thread(name = "ps3-install-fw") {
            val res = Ps3Runtime.installFirmware(this, uri) { value, max, message ->
                runOnUiThread {
                    if (max > 0) {
                        progressView.isIndeterminate = false
                        progressView.progress = ((value.toDouble() / max.toDouble()) * 1000.0).toInt().coerceIn(0, 1000)
                    } else {
                        progressView.isIndeterminate = true
                    }
                    if (!message.isNullOrBlank()) {
                        statusView.text = message
                    }
                }
            }
            runOnUiThread {
                busy = false
                refreshUi()
                val ok = res.getOrDefault(false)
                val msg = when {
                    res.isFailure -> res.exceptionOrNull()?.message ?: getString(R.string.ps3_fw_failed)
                    ok -> getString(R.string.ps3_fw_installed)
                    else -> getString(R.string.ps3_fw_failed)
                }
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
            }
        }
    }

    private fun runInstallPkg(uri: Uri) {
        if (busy) return
        busy = true
        progressView.isIndeterminate = true
        statusView.setText(R.string.ps3_installing_pkg)
        refreshUi()
        thread(name = "ps3-install-pkg") {
            val res = Ps3Runtime.installPackage(this, uri) { value, max, message ->
                runOnUiThread {
                    if (max > 0) {
                        progressView.isIndeterminate = false
                        progressView.progress = ((value.toDouble() / max.toDouble()) * 1000.0).toInt().coerceIn(0, 1000)
                    } else {
                        progressView.isIndeterminate = true
                    }
                    if (!message.isNullOrBlank()) {
                        statusView.text = message
                    }
                }
            }
            runOnUiThread {
                busy = false
                refreshUi()
                val ok = res.getOrDefault(false)
                val msg = when {
                    res.isFailure -> res.exceptionOrNull()?.message ?: getString(R.string.ps3_pkg_failed)
                    ok -> getString(R.string.ps3_pkg_installed)
                    else -> getString(R.string.ps3_pkg_failed)
                }
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
            }
        }
    }

    private fun handlePickedGameUri(uri: Uri, launchImmediately: Boolean) {
        val path = Ps3Runtime.resolveUriToPath(this, uri)
        if (path == null) {
            AlertDialog.Builder(this)
                .setMessage(R.string.ps3_err_path)
                .setPositiveButton(android.R.string.ok, null)
                .show()
            return
        }
        val entry = Ps3Runtime.addExternalGame(this, path)
        refreshGamesList()
        if (launchImmediately) {
            launchGame(entry.path, entry.title)
        }
    }

    private fun launchGame(path: String, title: String) {
        val intent = Intent(this, Ps3GameActivity::class.java)
            .putExtra(Ps3GameActivity.EXTRA_GAME_PATH, path)
            .putExtra(Ps3GameActivity.EXTRA_GAME_TITLE, title)
        startActivity(intent)
    }

    private fun refreshUi() {
        val ready = coreVersion != null && !busy
        val fwInstalled = Ps3Runtime.isFirmwareInstalled(this)
        progressView.visibility = if (busy) View.VISIBLE else View.GONE

        if (!busy) {
            statusView.text = when {
                coreError != null -> getString(R.string.ps3_status_error, coreError)
                coreVersion == null -> getString(R.string.ps3_initializing)
                fwInstalled -> getString(R.string.ps3_status_ready, coreVersion)
                else -> getString(R.string.ps3_status_no_fw, coreVersion)
            }
        }

        btnInstallFw.isEnabled = ready
        btnInstallPkg.isEnabled = ready
        btnOpenGame.isEnabled = ready
        btnAddFolder.isEnabled = ready
        btnBootXmb.isEnabled = ready && fwInstalled
        refreshGamesList()
    }

    private fun refreshGamesList() {
        gamesContainer.removeAllViews()
        val games = Ps3Runtime.listGames(this)
        emptyGamesView.visibility = if (games.isEmpty()) View.VISIBLE else View.GONE
        val enabled = coreVersion != null && !busy
        for (game in games) {
            val btn = Button(this).apply {
                text = game.title
                isAllCaps = false
                isEnabled = enabled
                setOnClickListener { launchGame(game.path, game.title) }
                if (game.source == "external") {
                    setOnLongClickListener {
                        AlertDialog.Builder(this@Ps3LauncherActivity)
                            .setTitle(R.string.ps3_remove_game_title)
                            .setMessage(getString(R.string.ps3_remove_game_msg, game.title))
                            .setPositiveButton(R.string.delete) { _, _ ->
                                Ps3Runtime.removeExternalGame(this@Ps3LauncherActivity, game.path)
                                refreshGamesList()
                            }
                            .setNegativeButton(android.R.string.cancel, null)
                            .show()
                        true
                    }
                }
            }
            gamesContainer.addView(btn)
        }
    }
}
