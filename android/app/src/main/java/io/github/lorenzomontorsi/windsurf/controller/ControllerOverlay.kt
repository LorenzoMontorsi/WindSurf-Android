package io.github.lorenzomontorsi.windsurf.controller

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.min

/**
 * On-screen gamepad drawn over the Wine desktop.
 *
 * Touches that hit no control return false, so they reach the Wine window below
 * (taps and drags still work as a mouse there).
 */
@SuppressLint("ViewConstructor")
class ControllerOverlay(
    context: Context,
    private val pad: VirtualPad,
    var elements: List<Element>,
    private val onMenu: () -> Unit,
) : View(context) {

    var controlsVisible = true
        set(v) { field = v; releaseAll(); invalidate() }
    var opacity = 0.6f
        set(v) { field = v; invalidate() }
    var haptics = true

    /** Layout editing: drag controls around; [selected] is resized by the edit bar. */
    var editMode = false
        set(v) { field = v; releaseAll(); selected = null; invalidate() }
    var selected: Element? = null
        private set

    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 4f }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
    }
    private val path = Path()
    private val rect = RectF()

    /** Which control each pointer holds. */
    private val owner = HashMap<Int, Element>()
    private val pressed = HashSet<String>()
    private val stickPos = HashMap<String, Pair<Float, Float>>()
    private var dpadBits = 0
    private var dragDx = 0f
    private var dragDy = 0f

    // ---------------------------------------------------------------- geometry

    private val unit get() = min(width, height).toFloat()
    private fun cx(e: Element) = e.x * width
    private fun cy(e: Element) = e.y * height
    private fun radius(e: Element) = e.size * unit / 2f

    private fun halfExtents(e: Element): Pair<Float, Float> {
        val r = radius(e)
        return when (e.kind) {
            Kind.SHOULDER -> r * 1.6f to r * 0.75f
            Kind.PILL -> r * 1.9f to r * 0.6f
            else -> r to r
        }
    }

    private fun hit(e: Element, x: Float, y: Float, slack: Float = 1.1f): Boolean {
        val (hw, hh) = halfExtents(e)
        return when (e.kind) {
            Kind.SHOULDER, Kind.PILL -> kotlin.math.abs(x - cx(e)) <= hw * slack && kotlin.math.abs(y - cy(e)) <= hh * slack
            else -> hypot(x - cx(e), y - cy(e)) <= hw * slack
        }
    }

    private fun find(x: Float, y: Float, filter: (Element) -> Boolean = { true }): Element? =
        elements.lastOrNull { visible(it) && filter(it) && hit(it, x, y) }

    private fun visible(e: Element) = e.kind == Kind.MENU || controlsVisible || editMode

    // ---------------------------------------------------------------- touch

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean {
        val i = ev.actionIndex
        val id = ev.getPointerId(i)
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val x = ev.getX(i); val y = ev.getY(i)
                // with the pad shown the mouse is the right stick: a touch outside the controls
                // is swallowed, else it would jump the cursor or turn the camera; with the pad
                // hidden, Wine gets it as a mouse click (installers, desktop programs)
                val e = find(x, y) ?: return owner.isNotEmpty() || (controlsVisible && !editMode)
                owner[id] = e
                if (editMode) {
                    selected = e
                    dragDx = cx(e) - x; dragDy = cy(e) - y
                    invalidate()
                } else {
                    press(e, x, y)
                }
                return true
            }
            MotionEvent.ACTION_MOVE -> {
                for (p in 0 until ev.pointerCount) {
                    val pid = ev.getPointerId(p)
                    val e = owner[pid] ?: continue
                    val x = ev.getX(p); val y = ev.getY(p)
                    if (editMode) {
                        e.x = ((x + dragDx) / width).coerceIn(0.02f, 0.98f)
                        e.y = ((y + dragDy) / height).coerceIn(0.02f, 0.98f)
                        invalidate()
                    } else if (e.kind == Kind.STICK || e.kind == Kind.DPAD) {
                        move(e, x, y)
                    } else if (e.kind != Kind.MENU && !hit(e, x, y, 1.3f)) {
                        // slide from one button to another, as on the PCSX2 touch pad
                        val next = find(x, y) { it.kind == Kind.BUTTON || it.kind == Kind.SHOULDER || it.kind == Kind.PILL }
                        release(e)
                        if (next != null) { owner[pid] = next; press(next, x, y) } else owner.remove(pid)
                    }
                }
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_CANCEL -> {
                if (ev.actionMasked == MotionEvent.ACTION_CANCEL) { releaseAll(); return true }
                val e = owner.remove(id) ?: return false
                if (editMode) return true
                if (e.kind == Kind.MENU && hit(e, ev.getX(i), ev.getY(i), 1.5f)) onMenu()
                release(e)
                return true
            }
        }
        return false
    }

    private fun press(e: Element, x: Float, y: Float) {
        if (haptics) performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
        pressed.add(e.id)
        when (e.kind) {
            Kind.STICK, Kind.DPAD -> move(e, x, y)
            Kind.MENU -> {}
            else -> pad.setTouchButton(e.bit, true)
        }
        invalidate()
    }

    private fun move(e: Element, x: Float, y: Float) {
        val r = radius(e)
        var dx = (x - cx(e)) / r
        var dy = (y - cy(e)) / r
        if (e.kind == Kind.STICK) {
            val len = hypot(dx, dy)
            if (len > 1f) { dx /= len; dy /= len }
            stickPos[e.id] = dx to dy
            pad.setTouchStick(e.id == "rstick", dx, dy)
        } else {
            var bits = 0
            if (hypot(dx, dy) > 0.2f) {
                // 8 directions, 45° each
                val sector = Math.floorMod(Math.round(Math.toDegrees(atan2(dy, dx).toDouble()) / 45.0).toInt(), 8)
                bits = when (sector) {
                    0 -> XButton.DPAD_RIGHT
                    1 -> XButton.DPAD_RIGHT or XButton.DPAD_DOWN
                    2 -> XButton.DPAD_DOWN
                    3 -> XButton.DPAD_DOWN or XButton.DPAD_LEFT
                    4 -> XButton.DPAD_LEFT
                    5 -> XButton.DPAD_LEFT or XButton.DPAD_UP
                    6 -> XButton.DPAD_UP
                    else -> XButton.DPAD_UP or XButton.DPAD_RIGHT
                }
            }
            if (bits != dpadBits) {
                if (bits != 0 && haptics) performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                pad.setTouchButton(dpadBits and bits.inv(), false)
                pad.setTouchButton(bits, true)
                dpadBits = bits
            }
        }
        invalidate()
    }

    private fun release(e: Element) {
        pressed.remove(e.id)
        when (e.kind) {
            Kind.STICK -> { stickPos.remove(e.id); pad.setTouchStick(e.id == "rstick", 0f, 0f) }
            Kind.DPAD -> { pad.setTouchButton(dpadBits, false); dpadBits = 0 }
            Kind.MENU -> {}
            else -> pad.setTouchButton(e.bit, false)
        }
        invalidate()
    }

    fun releaseAll() {
        owner.clear(); pressed.clear(); stickPos.clear(); dpadBits = 0
        pad.reset()
    }

    /** Edit bar: grow or shrink the selected control. */
    fun resizeSelected(factor: Float) {
        selected?.let { it.size = (it.size * factor).coerceIn(0.04f, 0.6f); invalidate() }
    }

    // ---------------------------------------------------------------- drawing

    override fun onDraw(canvas: Canvas) {
        val a = (opacity * 255).toInt()
        for (e in elements) {
            if (!visible(e)) continue
            val on = e.id in pressed || (editMode && e === selected)
            drawElement(canvas, e, on, if (e.kind == Kind.MENU) maxOf(a, 140) else a)
        }
        if (editMode) {
            text.color = Color.WHITE
            text.textSize = unit * 0.04f
            canvas.drawText("✎", width / 2f, height * 0.5f, text)
        }
    }

    private fun drawElement(c: Canvas, e: Element, on: Boolean, alpha: Int) {
        val x = cx(e); val y = cy(e); val r = radius(e)
        val base = if (on) 0x60FFFFFF else 0x30000000
        fill.color = base; fill.alpha = if (on) alpha else alpha / 2
        stroke.color = Color.WHITE; stroke.alpha = alpha
        stroke.strokeWidth = maxOf(3f, unit * 0.004f)
        text.color = Color.WHITE; text.alpha = alpha

        when (e.kind) {
            Kind.BUTTON -> {
                c.drawCircle(x, y, r, fill)
                c.drawCircle(x, y, r, stroke)
                if (e.symbol != Symbol.NONE) drawSymbol(c, e, x, y, r * 0.45f, alpha) else label(c, e.label, x, y, r * 0.55f)
            }
            Kind.SHOULDER, Kind.PILL, Kind.MENU -> {
                val (hw, hh) = if (e.kind == Kind.MENU) r to r * 0.6f else halfExtents(e)
                rect.set(x - hw, y - hh, x + hw, y + hh)
                c.drawRoundRect(rect, hh, hh, fill)
                c.drawRoundRect(rect, hh, hh, stroke)
                label(c, e.label, x, y, if (e.kind == Kind.PILL) hh * 0.8f else hh * 1.0f)
            }
            Kind.DPAD -> drawDpad(c, x, y, r, alpha)
            Kind.STICK -> {
                c.drawCircle(x, y, r, fill)
                c.drawCircle(x, y, r, stroke)
                val (dx, dy) = stickPos[e.id] ?: (0f to 0f)
                fill.color = if (on) 0xA0FFFFFF.toInt() else 0x70FFFFFF; fill.alpha = alpha
                c.drawCircle(x + dx * r * 0.55f, y + dy * r * 0.55f, r * 0.42f, fill)
            }
        }
    }

    private fun label(c: Canvas, s: String, x: Float, y: Float, size: Float) {
        text.textSize = size
        c.drawText(s, x, y - (text.descent() + text.ascent()) / 2, text)
    }

    private fun drawSymbol(c: Canvas, e: Element, x: Float, y: Float, s: Float, alpha: Int) {
        stroke.color = e.color; stroke.alpha = alpha
        stroke.strokeWidth = s * 0.22f
        when (e.symbol) {
            Symbol.TRIANGLE -> {
                path.reset()
                path.moveTo(x, y - s); path.lineTo(x + s * 0.95f, y + s * 0.7f); path.lineTo(x - s * 0.95f, y + s * 0.7f); path.close()
                c.drawPath(path, stroke)
            }
            Symbol.CIRCLE -> c.drawCircle(x, y, s * 0.85f, stroke)
            Symbol.CROSS -> {
                val d = s * 0.8f
                c.drawLine(x - d, y - d, x + d, y + d, stroke)
                c.drawLine(x - d, y + d, x + d, y - d, stroke)
            }
            Symbol.SQUARE -> {
                val d = s * 0.75f
                c.drawRect(x - d, y - d, x + d, y + d, stroke)
            }
            Symbol.NONE -> {}
        }
        stroke.strokeWidth = maxOf(3f, unit * 0.004f)
    }

    private fun drawDpad(c: Canvas, x: Float, y: Float, r: Float, alpha: Int) {
        val w = r * 0.36f
        val arms = listOf(
            XButton.DPAD_UP to RectF(x - w, y - r, x + w, y - w * 0.6f),
            XButton.DPAD_DOWN to RectF(x - w, y + w * 0.6f, x + w, y + r),
            XButton.DPAD_LEFT to RectF(x - r, y - w, x - w * 0.6f, y + w),
            XButton.DPAD_RIGHT to RectF(x + w * 0.6f, y - w, x + r, y + w),
        )
        for ((bit, rc) in arms) {
            val on = dpadBits and bit != 0
            fill.color = if (on) 0x60FFFFFF else 0x30000000; fill.alpha = if (on) alpha else alpha / 2
            stroke.color = Color.WHITE; stroke.alpha = alpha
            c.drawRoundRect(rc, w * 0.3f, w * 0.3f, fill)
            c.drawRoundRect(rc, w * 0.3f, w * 0.3f, stroke)
        }
    }
}
