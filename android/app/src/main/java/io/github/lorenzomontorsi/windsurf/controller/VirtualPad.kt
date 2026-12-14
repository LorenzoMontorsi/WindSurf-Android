package io.github.lorenzomontorsi.windsurf.controller

import io.github.lorenzomontorsi.windsurf.NativeBridge
import io.github.lorenzomontorsi.windsurf.Prefs
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * The state of player 1: the on-screen controls and a physical gamepad, merged.
 *
 * In XInput mode the state goes to the shared memory read by the XInput DLL inside Wine.
 * In keyboard mode it becomes key presses ([keySink]), using the keys of each [Element].
 */
class VirtualPad(
    private var mode: Prefs.InputMode,
    private val keySink: (keycode: Int, down: Boolean) -> Unit,
) {
    /** Axes in -1..1, y down is positive (screen convention). */
    class Sticks {
        var lx = 0f; var ly = 0f; var rx = 0f; var ry = 0f
        var lt = 0f; var rt = 0f
    }

    private var touchButtons = 0
    private val touch = Sticks()
    private var physButtons = 0
    private val phys = Sticks()
    var physicalConnected = false
        private set

    private var elements: List<Element> = emptyList()
    private val heldKeys = HashSet<Int>()

    fun setElements(list: List<Element>) {
        elements = list
    }

    fun setMode(m: Prefs.InputMode) {
        if (m == mode) return
        releaseAllKeys()
        mode = m
        push()
    }

    // ---------------------------------------------------------------- input

    fun setTouchButton(bit: Int, down: Boolean) {
        val n = if (down) touchButtons or bit else touchButtons and bit.inv()
        if (n != touchButtons) { touchButtons = n; push() }
    }

    fun setTouchStick(right: Boolean, x: Float, y: Float) {
        if (right) { touch.rx = x; touch.ry = y } else { touch.lx = x; touch.ly = y }
        push()
    }

    fun setPhysicalButton(bit: Int, down: Boolean) {
        physicalConnected = true
        val n = if (down) physButtons or bit else physButtons and bit.inv()
        if (n != physButtons) { physButtons = n; push() }
    }

    fun setPhysicalAxes(lx: Float, ly: Float, rx: Float, ry: Float, lt: Float, rt: Float, hatX: Float, hatY: Float) {
        physicalConnected = true
        phys.lx = lx; phys.ly = ly; phys.rx = rx; phys.ry = ry; phys.lt = lt; phys.rt = rt
        var b = physButtons and (XButton.DPAD_UP or XButton.DPAD_DOWN or XButton.DPAD_LEFT or XButton.DPAD_RIGHT).inv()
        if (hatY < -0.5f) b = b or XButton.DPAD_UP
        if (hatY > 0.5f) b = b or XButton.DPAD_DOWN
        if (hatX < -0.5f) b = b or XButton.DPAD_LEFT
        if (hatX > 0.5f) b = b or XButton.DPAD_RIGHT
        physButtons = b
        push()
    }

    fun reset() {
        touchButtons = 0
        touch.lx = 0f; touch.ly = 0f; touch.rx = 0f; touch.ry = 0f
        push()
    }

    // ---------------------------------------------------------------- output

    private fun pick(a: Float, b: Float) = if (abs(a) >= abs(b)) a else b

    private fun push() {
        val buttons = touchButtons or physButtons
        val lx = pick(touch.lx, phys.lx); val ly = pick(touch.ly, phys.ly)
        val rx = pick(touch.rx, phys.rx); val ry = pick(touch.ry, phys.ry)
        val lt = if (buttons and XButton.LT != 0) 1f else phys.lt
        val rt = if (buttons and XButton.RT != 0) 1f else phys.rt

        when (mode) {
            Prefs.InputMode.XINPUT -> {
                fun axis(v: Float) = (v.coerceIn(-1f, 1f) * 32767f).roundToInt()
                NativeBridge.padSet(
                    0, true, buttons and 0xffff,
                    (lt.coerceIn(0f, 1f) * 255).roundToInt(), (rt.coerceIn(0f, 1f) * 255).roundToInt(),
                    // XInput: up is positive
                    axis(lx), axis(-ly), axis(rx), axis(-ry),
                )
            }
            Prefs.InputMode.KEYBOARD -> {
                NativeBridge.padSet(0, physicalConnected, 0, 0, 0, 0, 0, 0, 0)
                val want = HashSet<Int>()
                for (e in elements) {
                    when (e.kind) {
                        Kind.STICK -> {
                            val (x, y) = if (e.id == "rstick") rx to ry else lx to ly
                            directionKeys(e, x, y, want)
                        }
                        Kind.DPAD -> {
                            val x = (if (buttons and XButton.DPAD_RIGHT != 0) 1f else 0f) - (if (buttons and XButton.DPAD_LEFT != 0) 1f else 0f)
                            val y = (if (buttons and XButton.DPAD_DOWN != 0) 1f else 0f) - (if (buttons and XButton.DPAD_UP != 0) 1f else 0f)
                            directionKeys(e, x, y, want)
                        }
                        else -> {
                            val pressed = e.bit != 0 && (buttons and e.bit != 0 ||
                                (e.bit == XButton.LT && lt > 0.5f) || (e.bit == XButton.RT && rt > 0.5f))
                            if (pressed && e.keys.isNotEmpty()) want.add(e.keys[0])
                        }
                    }
                }
                for (k in heldKeys.toList()) if (k !in want) { heldKeys.remove(k); keySink(k, false) }
                for (k in want) if (heldKeys.add(k)) keySink(k, true)
            }
        }
    }

    private fun directionKeys(e: Element, x: Float, y: Float, out: MutableSet<Int>) {
        if (e.keys.size < 4) return
        if (y < -0.5f) out.add(e.keys[0])
        if (y > 0.5f) out.add(e.keys[1])
        if (x < -0.5f) out.add(e.keys[2])
        if (x > 0.5f) out.add(e.keys[3])
    }

    fun releaseAllKeys() {
        for (k in heldKeys) keySink(k, false)
        heldKeys.clear()
    }

    /** (low, high) motor speed set by the game, 0..1 each. */
    fun rumble(): Pair<Float, Float> {
        val v = NativeBridge.padRumble(0)
        return ((v ushr 16) and 0xffff) / 65535f to (v and 0xffff) / 65535f
    }
}
