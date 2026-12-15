package io.github.lorenzomontorsi.windsurf

import android.app.AlertDialog
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.view.Gravity
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.github.lorenzomontorsi.windsurf.controller.ControllerOverlay
import io.github.lorenzomontorsi.windsurf.controller.PadLayout
import io.github.lorenzomontorsi.windsurf.controller.VirtualPad
import io.github.lorenzomontorsi.windsurf.controller.XButton
import org.winehq.wine.WineActivity

/**
 * Everything WindSurf adds to Wine's activity: the on-screen controller, physical gamepads,
 * rumble, the in-game menu and full-screen mode.
 */
class GameSession(private val activity: WineActivity) {
    private val prefs = Prefs(activity)
    private val launcher = Launcher(activity)
    private val handler = Handler(Looper.getMainLooper())
    private val pad = VirtualPad(
        prefs.inputMode,
        keySink = { key, down -> activity.injectKey(key, down) },
        mouseSink = { dx, dy, flags -> activity.injectMouse(dx, dy, flags) },
    )
    private var overlay: ControllerOverlay? = null
    private var editBar: View? = null
    private var vibrating = false

    init {
        if (!NativeBridge.padOpen(launcher.padFile.path)) {
            Toast.makeText(activity, R.string.err_pad, Toast.LENGTH_LONG).show()
        }
        pad.reset() // marks pad 0 connected in XInput mode
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (Build.VERSION.SDK_INT >= 28) {
            activity.window.attributes.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        immersive()
    }

    /** Called by WineActivity when it builds the desktop view. */
    fun attach(root: FrameLayout) {
        val elements = PadLayout.load(prefs.layoutJson)
        pad.setElements(elements)
        val ov = ControllerOverlay(activity, pad, elements) { showMenu() }.apply {
            controlsVisible = prefs.showOverlay
            opacity = prefs.overlayOpacity
            haptics = prefs.vibrateOnTouch
        }
        root.addView(ov, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        overlay = ov
        immersive()
        if (prefs.rumble) handler.post(rumbleTick)
    }

    fun release() {
        handler.removeCallbacksAndMessages(null)
        pad.releaseAllKeys()
        stopVibration()
    }

    private fun immersive() {
        WindowCompat.setDecorFitsSystemWindows(activity.window, false)
        WindowInsetsControllerCompat(activity.window, activity.window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }

    // ---------------------------------------------------------------- menu

    fun showMenu() {
        val ov = overlay
        val items = arrayOf(
            activity.getString(if (ov?.controlsVisible == false) R.string.menu_show_pad else R.string.menu_hide_pad),
            activity.getString(R.string.menu_edit_layout),
            activity.getString(R.string.menu_keyboard),
            activity.getString(
                if (prefs.inputMode == Prefs.InputMode.XINPUT) R.string.menu_mode_keyboard else R.string.menu_mode_xinput,
            ),
            activity.getString(R.string.menu_exit),
        )
        AlertDialog.Builder(activity)
            .setTitle(R.string.app_name)
            .setItems(items) { _, which ->
                when (which) {
                    0 -> ov?.let { it.controlsVisible = !it.controlsVisible; prefs.sp.edit().putBoolean("show_overlay", it.controlsVisible).apply() }
                    1 -> startEditing()
                    2 -> showKeyboard()
                    3 -> {
                        val m = if (prefs.inputMode == Prefs.InputMode.XINPUT) Prefs.InputMode.KEYBOARD else Prefs.InputMode.XINPUT
                        prefs.sp.edit().putString("input_mode", if (m == Prefs.InputMode.KEYBOARD) "keyboard" else "xinput").apply()
                        pad.setMode(m)
                    }
                    4 -> confirmExit()
                }
            }
            .setOnDismissListener { immersive() }
            .show()
    }

    private fun confirmExit() {
        AlertDialog.Builder(activity)
            .setMessage(R.string.exit_confirm)
            .setPositiveButton(R.string.menu_exit) { _, _ -> Thread { activity.killWine() }.start() }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun showKeyboard() {
        val target = activity.currentFocus ?: activity.window.decorView
        target.requestFocus()
        val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        @Suppress("DEPRECATION")
        imm.toggleSoftInput(InputMethodManager.SHOW_FORCED, 0)
    }

    private fun startEditing() {
        val ov = overlay ?: return
        ov.editMode = true
        val root = ov.parent as FrameLayout
        val bar = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            setBackgroundColor(0xC0202020.toInt())
            fun add(label: Int, action: () -> Unit) = addView(Button(activity).apply {
                setText(label); setOnClickListener { action() }
            })
            add(R.string.edit_smaller) { ov.resizeSelected(1f / 1.1f) }
            add(R.string.edit_bigger) { ov.resizeSelected(1.1f) }
            add(R.string.edit_reset) {
                ov.elements = PadLayout.defaults()
                pad.setElements(ov.elements)
                ov.invalidate()
            }
            add(R.string.edit_done) {
                prefs.layoutJson = PadLayout.toJson(ov.elements)
                ov.editMode = false
                root.removeView(editBar)
                editBar = null
            }
        }
        root.addView(bar, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
        editBar = bar
        Toast.makeText(activity, R.string.edit_hint, Toast.LENGTH_LONG).show()
    }

    // ---------------------------------------------------------------- physical gamepads

    private fun isGamepad(source: Int) =
        source and InputDevice.SOURCE_GAMEPAD == InputDevice.SOURCE_GAMEPAD ||
            source and InputDevice.SOURCE_JOYSTICK == InputDevice.SOURCE_JOYSTICK

    private fun bitFor(keyCode: Int): Int = when (keyCode) {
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

    /** Returns true if the event was a gamepad button and has been consumed. */
    fun onKeyEvent(event: KeyEvent): Boolean {
        if (!isGamepad(event.source)) return false
        val bit = bitFor(event.keyCode)
        if (bit == 0) return false
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount > 0) return true
        pad.setPhysicalButton(bit, event.action == KeyEvent.ACTION_DOWN)
        return true
    }

    fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (!isGamepad(event.source) || event.action != MotionEvent.ACTION_MOVE) return false
        fun ax(a: Int): Float {
            val v = event.getAxisValue(a)
            val range = event.device?.getMotionRange(a, event.source) ?: return v
            return if (kotlin.math.abs(v) <= range.flat) 0f else v
        }
        val lt = maxOf(ax(MotionEvent.AXIS_LTRIGGER), ax(MotionEvent.AXIS_BRAKE))
        val rt = maxOf(ax(MotionEvent.AXIS_RTRIGGER), ax(MotionEvent.AXIS_GAS))
        pad.setPhysicalAxes(
            ax(MotionEvent.AXIS_X), ax(MotionEvent.AXIS_Y), ax(MotionEvent.AXIS_Z), ax(MotionEvent.AXIS_RZ),
            lt, rt, ax(MotionEvent.AXIS_HAT_X), ax(MotionEvent.AXIS_HAT_Y),
        )
        return true
    }

    // ---------------------------------------------------------------- rumble

    private val vibrator: Vibrator? by lazy {
        @Suppress("DEPRECATION")
        activity.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
    }

    private val rumbleTick = object : Runnable {
        override fun run() {
            val (low, high) = pad.rumble()
            val strength = maxOf(low, high)
            val v = vibrator
            if (v != null && v.hasVibrator()) {
                if (strength > 0.02f) {
                    val amp = (strength * 255).toInt().coerceIn(1, 255)
                    v.vibrate(VibrationEffect.createOneShot(80, amp))
                    vibrating = true
                } else if (vibrating) {
                    stopVibration()
                }
            }
            handler.postDelayed(this, 60)
        }
    }

    private fun stopVibration() {
        vibrator?.cancel()
        vibrating = false
    }
}
