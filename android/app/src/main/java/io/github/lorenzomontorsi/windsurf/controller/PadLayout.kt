package io.github.lorenzomontorsi.windsurf.controller

import android.view.KeyEvent
import org.json.JSONArray
import org.json.JSONObject

/** XInput button bits (XINPUT_GAMEPAD_*), shared with native/crates/pad-proto. */
object XButton {
    const val DPAD_UP = 0x0001
    const val DPAD_DOWN = 0x0002
    const val DPAD_LEFT = 0x0004
    const val DPAD_RIGHT = 0x0008
    const val START = 0x0010
    const val BACK = 0x0020
    const val LEFT_THUMB = 0x0040
    const val RIGHT_THUMB = 0x0080
    const val LEFT_SHOULDER = 0x0100
    const val RIGHT_SHOULDER = 0x0200
    const val GUIDE = 0x0400
    const val A = 0x1000
    const val B = 0x2000
    const val X = 0x4000
    const val Y = 0x8000

    /** Pseudo bits for the triggers, turned into analog 0/255 values. */
    const val LT = 0x10000
    const val RT = 0x20000
}

enum class Kind { BUTTON, SHOULDER, PILL, DPAD, STICK, MENU }

/** PlayStation-style symbol drawn on face buttons. */
enum class Symbol { NONE, TRIANGLE, CIRCLE, CROSS, SQUARE }

/**
 * One control of the on-screen pad. Position is the centre, as a fraction of the view
 * width/height; size is the diameter (or height) as a fraction of the shorter side.
 */
data class Element(
    val id: String,
    val kind: Kind,
    var x: Float,
    var y: Float,
    var size: Float,
    val label: String = "",
    val bit: Int = 0,
    val symbol: Symbol = Symbol.NONE,
    val color: Int = 0xFFFFFFFF.toInt(),
    /** Keyboard mode: key for a button, or up/down/left/right keys for a stick/d-pad. */
    val keys: IntArray = IntArray(0),
    /** Keyboard mode: mouse button ([Mouse.LEFT]/[Mouse.RIGHT]) instead of a key, or [Mouse.MOVE] for a stick. */
    val mouse: Int = 0,
)

/** Mouse actions of keyboard mode. */
object Mouse {
    const val LEFT = 1
    const val RIGHT = 2
    const val MOVE = 3
}

object PadLayout {
    /** Default layout, modelled on the PCSX2 / AetherSX2 touch controls for landscape. */
    fun defaults(): List<Element> = listOf(
        Element("l2", Kind.SHOULDER, 0.08f, 0.09f, 0.11f, "L2", XButton.LT, mouse = Mouse.RIGHT),
        Element("l1", Kind.SHOULDER, 0.08f, 0.23f, 0.11f, "L1", XButton.LEFT_SHOULDER, keys = intArrayOf(KeyEvent.KEYCODE_Q)),
        Element("r2", Kind.SHOULDER, 0.92f, 0.09f, 0.11f, "R2", XButton.RT, mouse = Mouse.LEFT),
        Element("r1", Kind.SHOULDER, 0.92f, 0.23f, 0.11f, "R1", XButton.RIGHT_SHOULDER, keys = intArrayOf(KeyEvent.KEYCODE_R)),

        Element("dpad", Kind.DPAD, 0.12f, 0.52f, 0.34f, keys = intArrayOf(
            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT)),
        Element("lstick", Kind.STICK, 0.27f, 0.78f, 0.32f, keys = intArrayOf(
            KeyEvent.KEYCODE_W, KeyEvent.KEYCODE_S, KeyEvent.KEYCODE_A, KeyEvent.KEYCODE_D)),
        Element("rstick", Kind.STICK, 0.73f, 0.78f, 0.32f, mouse = Mouse.MOVE),

        Element("triangle", Kind.BUTTON, 0.88f, 0.38f, 0.13f, bit = XButton.Y, symbol = Symbol.TRIANGLE, color = 0xFF3FC79A.toInt(), keys = intArrayOf(KeyEvent.KEYCODE_E)),
        Element("circle", Kind.BUTTON, 0.955f, 0.52f, 0.13f, bit = XButton.B, symbol = Symbol.CIRCLE, color = 0xFFF0606A.toInt(), keys = intArrayOf(KeyEvent.KEYCODE_ESCAPE)),
        Element("cross", Kind.BUTTON, 0.88f, 0.66f, 0.13f, bit = XButton.A, symbol = Symbol.CROSS, color = 0xFF7C9CF2.toInt(), keys = intArrayOf(KeyEvent.KEYCODE_ENTER)),
        Element("square", Kind.BUTTON, 0.805f, 0.52f, 0.13f, bit = XButton.X, symbol = Symbol.SQUARE, color = 0xFFE58BD0.toInt(), keys = intArrayOf(KeyEvent.KEYCODE_SPACE)),

        Element("l3", Kind.BUTTON, 0.40f, 0.86f, 0.09f, "L3", XButton.LEFT_THUMB, keys = intArrayOf(KeyEvent.KEYCODE_SHIFT_LEFT)),
        Element("r3", Kind.BUTTON, 0.60f, 0.86f, 0.09f, "R3", XButton.RIGHT_THUMB, keys = intArrayOf(KeyEvent.KEYCODE_CTRL_LEFT)),
        Element("select", Kind.PILL, 0.37f, 0.10f, 0.07f, "SELECT", XButton.BACK, keys = intArrayOf(KeyEvent.KEYCODE_TAB)),
        Element("start", Kind.PILL, 0.63f, 0.10f, 0.07f, "START", XButton.START, keys = intArrayOf(KeyEvent.KEYCODE_ENTER)),
        Element("menu", Kind.MENU, 0.50f, 0.10f, 0.08f, "≡"),
    )

    fun toJson(elements: List<Element>): String = JSONArray().apply {
        for (e in elements) put(JSONObject().put("id", e.id).put("x", e.x.toDouble()).put("y", e.y.toDouble()).put("size", e.size.toDouble()))
    }.toString()

    /** Defaults with positions and sizes from [json] applied. */
    fun load(json: String?): List<Element> {
        val list = defaults()
        if (json.isNullOrEmpty()) return list
        try {
            val arr = JSONArray(json)
            val byId = list.associateBy { it.id }
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                byId[o.optString("id")]?.apply {
                    x = o.optDouble("x", x.toDouble()).toFloat().coerceIn(0f, 1f)
                    y = o.optDouble("y", y.toDouble()).toFloat().coerceIn(0f, 1f)
                    size = o.optDouble("size", size.toDouble()).toFloat().coerceIn(0.04f, 0.6f)
                }
            }
        } catch (_: Exception) {
        }
        return list
    }
}
