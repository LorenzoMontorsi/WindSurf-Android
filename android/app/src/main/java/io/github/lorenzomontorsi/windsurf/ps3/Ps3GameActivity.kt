package io.github.lorenzomontorsi.windsurf.ps3

import android.app.AlertDialog
import android.content.Context
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.view.Gravity
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.armsx3.core.ARMSX3
import com.armsx3.core.BootResult
import com.armsx3.core.Digital1Flags
import com.armsx3.core.Digital2Flags
import com.armsx3.core.EmulatorState
import io.github.lorenzomontorsi.windsurf.Prefs
import io.github.lorenzomontorsi.windsurf.R
import io.github.lorenzomontorsi.windsurf.controller.ControllerOverlay
import io.github.lorenzomontorsi.windsurf.controller.PadLayout
import io.github.lorenzomontorsi.windsurf.controller.VirtualPad
import io.github.lorenzomontorsi.windsurf.controller.XButton
import kotlin.concurrent.thread
import kotlin.math.abs

/**
 * Full-screen PS3 game activity. Renders Vulkan output from libarmsx3-core.so onto a SurfaceView
 * and reuses WindSurf's PCSX2-style ControllerOverlay and physical gamepad handling.
 */
class Ps3GameActivity : AppCompatActivity(), SurfaceHolder.Callback {
    companion object {
        const val EXTRA_GAME_PATH = "ps3_game_path"
        const val EXTRA_GAME_TITLE = "ps3_game_title"
    }

    private lateinit var prefs: Prefs
    private lateinit var root: FrameLayout
    private lateinit var surfaceView: SurfaceView
    private lateinit var pad: VirtualPad
    private var overlay: ControllerOverlay? = null
    private var editBar: View? = null

    private val handler = Handler(Looper.getMainLooper())
    private var gamePath: String = ""
    private var surfaceReady = false
    private var bootStarted = false
    private var vibrating = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = Prefs(this)
        gamePath = intent.getStringExtra(EXTRA_GAME_PATH).orEmpty()
        if (gamePath.isEmpty()) {
            finish()
            return
        }

        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (Build.VERSION.SDK_INT >= 28) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }

        pad = VirtualPad(
            mode = Prefs.InputMode.XINPUT,
            keySink = { _, _ -> },
            mouseSink = { _, _, _ -> },
            padSink = ::sendPadToPs3,
        )

        root = FrameLayout(this)
        surfaceView = SurfaceView(this)
        surfaceView.holder.addCallback(this)
        root.addView(
            surfaceView,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )

        val elements = PadLayout.load(prefs.layoutJson)
        pad.setElements(elements)
        val ov = ControllerOverlay(this, pad, elements) { showMenu() }.apply {
            controlsVisible = prefs.showOverlay
            opacity = prefs.overlayOpacity
            haptics = prefs.vibrateOnTouch
        }
        root.addView(
            ov,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )
        overlay = ov

        setContentView(root)
        immersive()
        if (prefs.rumble) handler.post(rumbleTick)
    }

    override fun onResume() {
        super.onResume()
        immersive()
        if (ARMSX3.initialized) {
            runCatching { ARMSX3.instance.setAppBackgrounded(false) }
        }
    }

    override fun onPause() {
        super.onPause()
        if (ARMSX3.initialized) {
            runCatching { ARMSX3.instance.setAppBackgrounded(true) }
        }
        stopVibration()
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        stopVibration()
        if (ARMSX3.initialized) {
            runCatching { ARMSX3.instance.kill() }
        }
        super.onDestroy()
    }

    private fun immersive() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }

    // ---------------------------------------------------------------- SurfaceHolder.Callback

    override fun surfaceCreated(holder: SurfaceHolder) {
        // Surface dimensions arrive in surfaceChanged().
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (width <= 0 || height <= 0) return
        val event = if (surfaceReady) ARMSX3.SURFACE_CHANGED else ARMSX3.SURFACE_CREATED
        surfaceReady = true
        if (ARMSX3.initialized) {
            runCatching {
                ARMSX3.instance.surfaceSizeChanged(width, height)
                ARMSX3.instance.surfaceEvent(holder.surface, event)
            }
        }
        if (!bootStarted) {
            bootStarted = true
            startBoot(holder, width, height)
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        if (surfaceReady && ARMSX3.initialized) {
            runCatching { ARMSX3.instance.surfaceEvent(holder.surface, ARMSX3.SURFACE_DESTROYED) }
        }
        surfaceReady = false
    }

    private fun startBoot(holder: SurfaceHolder, width: Int, height: Int) {
        thread(name = "ps3-boot") {
            val init = Ps3Runtime.ensureInitialized(this)
            if (init.isFailure) {
                val msg = init.exceptionOrNull()?.message ?: "Core init failed"
                runOnUiThread { showBootError(msg) }
                return@thread
            }
            runCatching {
                ARMSX3.instance.surfaceSizeChanged(width, height)
                ARMSX3.instance.surfaceEvent(holder.surface, ARMSX3.SURFACE_CREATED)
            }
            val code = runCatching { ARMSX3.instance.boot(gamePath) }.getOrElse {
                runOnUiThread { showBootError(it.message ?: it.toString()) }
                return@thread
            }
            val result = BootResult.fromInt(code)
            if (result != BootResult.NoErrors) {
                val detail = runCatching { ARMSX3.instance.takeGameError() }.getOrDefault("")
                val msg = if (detail.isNotBlank()) "${result.name}: $detail" else result.name
                runOnUiThread { showBootError(msg) }
            }
        }
    }

    private fun showBootError(reason: String) {
        if (isFinishing || isDestroyed) return
        AlertDialog.Builder(this)
            .setMessage(getString(R.string.ps3_boot_failed, reason))
            .setPositiveButton(android.R.string.ok) { _, _ -> finish() }
            .setOnCancelListener { finish() }
            .show()
    }

    // ---------------------------------------------------------------- PS3 controller mapping

    private fun sendPadToPs3(
        buttons: Int,
        lt: Float,
        rt: Float,
        lx: Float,
        ly: Float,
        rx: Float,
        ry: Float,
    ) {
        if (!ARMSX3.initialized) return

        var d1 = 0
        if (buttons and XButton.BACK != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_SELECT.bit
        if (buttons and XButton.LEFT_THUMB != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_L3.bit
        if (buttons and XButton.RIGHT_THUMB != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_R3.bit
        if (buttons and XButton.START != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_START.bit
        if (buttons and XButton.DPAD_UP != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_UP.bit
        if (buttons and XButton.DPAD_RIGHT != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_RIGHT.bit
        if (buttons and XButton.DPAD_DOWN != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_DOWN.bit
        if (buttons and XButton.DPAD_LEFT != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_LEFT.bit
        if (buttons and XButton.GUIDE != 0) d1 = d1 or Digital1Flags.CELL_PAD_CTRL_PS.bit

        var d2 = 0
        if (lt > 0.25f || (buttons and XButton.LT != 0)) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_L2.bit
        if (rt > 0.25f || (buttons and XButton.RT != 0)) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_R2.bit
        if (buttons and XButton.LEFT_SHOULDER != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_L1.bit
        if (buttons and XButton.RIGHT_SHOULDER != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_R1.bit
        if (buttons and XButton.Y != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_TRIANGLE.bit
        if (buttons and XButton.B != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_CIRCLE.bit
        if (buttons and XButton.A != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_CROSS.bit
        if (buttons and XButton.X != 0) d2 = d2 or Digital2Flags.CELL_PAD_CTRL_SQUARE.bit

        fun axisToByte(v: Float): Int {
            val c = v.coerceIn(-1f, 1f)
            return (128.5f + c * (if (c < 0f) 128f else 127f)).toInt().coerceIn(0, 255)
        }

        runCatching {
            ARMSX3.instance.overlayPadData(
                0,
                d1,
                d2,
                axisToByte(lx),
                axisToByte(ly),
                axisToByte(rx),
                axisToByte(ry),
            )
        }
    }

    // ---------------------------------------------------------------- physical gamepad

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
            showMenu()
            return true
        }
        val bit = keycodeToBit(event.keyCode)
        if (bit != 0 && isGamepad(event.device)) {
            if (event.repeatCount == 0) {
                pad.setPhysicalButton(bit, event.action == KeyEvent.ACTION_DOWN)
            }
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.source and InputDevice.SOURCE_JOYSTICK != InputDevice.SOURCE_JOYSTICK) {
            return super.dispatchGenericMotionEvent(event)
        }
        if (event.action != MotionEvent.ACTION_MOVE) return super.dispatchGenericMotionEvent(event)
        fun dz(v: Float) = if (abs(v) < 0.08f) 0f else v
        val lt = maxOf(event.getAxisValue(MotionEvent.AXIS_LTRIGGER), event.getAxisValue(MotionEvent.AXIS_BRAKE))
        val rt = maxOf(event.getAxisValue(MotionEvent.AXIS_RTRIGGER), event.getAxisValue(MotionEvent.AXIS_GAS))
        pad.setPhysicalAxes(
            dz(event.getAxisValue(MotionEvent.AXIS_X)),
            dz(event.getAxisValue(MotionEvent.AXIS_Y)),
            dz(event.getAxisValue(MotionEvent.AXIS_Z)),
            dz(event.getAxisValue(MotionEvent.AXIS_RZ)),
            lt,
            rt,
            event.getAxisValue(MotionEvent.AXIS_HAT_X),
            event.getAxisValue(MotionEvent.AXIS_HAT_Y),
        )
        return true
    }

    private fun isGamepad(dev: InputDevice?): Boolean {
        if (dev == null) return false
        val s = dev.sources
        return (s and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
            (s and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
    }

    private fun keycodeToBit(code: Int): Int = when (code) {
        KeyEvent.KEYCODE_BUTTON_A -> XButton.A
        KeyEvent.KEYCODE_BUTTON_B -> XButton.B
        KeyEvent.KEYCODE_BUTTON_X -> XButton.X
        KeyEvent.KEYCODE_BUTTON_Y -> XButton.Y
        KeyEvent.KEYCODE_BUTTON_L1 -> XButton.LEFT_SHOULDER
        KeyEvent.KEYCODE_BUTTON_R1 -> XButton.RIGHT_SHOULDER
        KeyEvent.KEYCODE_BUTTON_L2 -> XButton.LT
        KeyEvent.KEYCODE_BUTTON_R2 -> XButton.RT
        KeyEvent.KEYCODE_BUTTON_THUMBL -> XButton.LEFT_THUMB
        KeyEvent.KEYCODE_BUTTON_THUMBR -> XButton.RIGHT_THUMB
        KeyEvent.KEYCODE_BUTTON_START -> XButton.START
        KeyEvent.KEYCODE_BUTTON_SELECT -> XButton.BACK
        KeyEvent.KEYCODE_BUTTON_MODE -> XButton.GUIDE
        KeyEvent.KEYCODE_DPAD_UP -> XButton.DPAD_UP
        KeyEvent.KEYCODE_DPAD_DOWN -> XButton.DPAD_DOWN
        KeyEvent.KEYCODE_DPAD_LEFT -> XButton.DPAD_LEFT
        KeyEvent.KEYCODE_DPAD_RIGHT -> XButton.DPAD_RIGHT
        else -> 0
    }

    // ---------------------------------------------------------------- in-game menu

    private fun showMenu() {
        val ov = overlay ?: return
        val state = if (ARMSX3.initialized) {
            runCatching { EmulatorState.fromInt(ARMSX3.instance.getState()) }.getOrDefault(EmulatorState.Stopped)
        } else {
            EmulatorState.Stopped
        }
        val isPaused = state == EmulatorState.Paused
        val items = arrayOf(
            getString(if (isPaused) R.string.ps3_menu_resume else R.string.ps3_menu_pause),
            getString(R.string.ps3_menu_home),
            getString(if (ov.controlsVisible) R.string.menu_hide_pad else R.string.menu_show_pad),
            getString(R.string.menu_edit_layout),
            getString(R.string.ps3_menu_exit),
        )
        AlertDialog.Builder(this)
            .setItems(items) { _, which ->
                when (which) {
                    0 -> runCatching { if (isPaused) ARMSX3.instance.resume() else ARMSX3.instance.pause() }
                    1 -> runCatching { ARMSX3.instance.openHomeMenu() }
                    2 -> {
                        ov.controlsVisible = !ov.controlsVisible
                        prefs.sp.edit().putBoolean("show_overlay", ov.controlsVisible).apply()
                    }
                    3 -> enterEditMode()
                    4 -> {
                        runCatching { ARMSX3.instance.kill() }
                        finish()
                    }
                }
                immersive()
            }
            .setOnDismissListener { immersive() }
            .show()
    }

    private fun enterEditMode() {
        val ov = overlay ?: return
        ov.controlsVisible = true
        ov.editMode = true
        if (editBar != null) return
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setBackgroundColor(0xCC111418.toInt())
            setPadding(16, 8, 16, 8)
            addView(Button(this@Ps3GameActivity).apply {
                setText(R.string.edit_done)
                setOnClickListener {
                    prefs.layoutJson = PadLayout.toJson(ov.elements)
                    exitEditMode()
                }
            })
            addView(Button(this@Ps3GameActivity).apply {
                setText(R.string.edit_reset)
                setOnClickListener {
                    val defaults = PadLayout.defaults()
                    ov.elements = defaults
                    ov.invalidate()
                    pad.setElements(defaults)
                    prefs.layoutJson = null
                }
            })
        }
        val lp = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.TOP or Gravity.CENTER_HORIZONTAL,
        )
        root.addView(bar, lp)
        editBar = bar
    }

    private fun exitEditMode() {
        overlay?.editMode = false
        editBar?.let { root.removeView(it) }
        editBar = null
        immersive()
    }

    // ---------------------------------------------------------------- rumble

    @Suppress("DEPRECATION")
    private val vibrator: Vibrator? by lazy {
        getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
    }

    private val rumbleTick = object : Runnable {
        override fun run() {
            if (ARMSX3.initialized) {
                val raw = runCatching { ARMSX3.instance.getPadRumble(0) }.getOrDefault(0)
                val large = (raw ushr 8) and 0xFF
                val small = raw and 0xFF
                val amp = maxOf(large, small)
                if (amp > 10) {
                    vibrate(amp)
                } else if (vibrating) {
                    stopVibration()
                }
            }
            handler.postDelayed(this, 80L)
        }
    }

    @Suppress("DEPRECATION")
    private fun vibrate(amplitude: Int) {
        val v = vibrator ?: return
        vibrating = true
        if (Build.VERSION.SDK_INT >= 26) {
            v.vibrate(VibrationEffect.createOneShot(100L, amplitude.coerceIn(1, 255)))
        } else {
            v.vibrate(100L)
        }
    }

    @Suppress("DEPRECATION")
    private fun stopVibration() {
        if (!vibrating) return
        vibrating = false
        vibrator?.cancel()
    }
}
