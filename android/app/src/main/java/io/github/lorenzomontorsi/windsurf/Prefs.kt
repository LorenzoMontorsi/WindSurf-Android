package io.github.lorenzomontorsi.windsurf

import android.content.Context
import android.content.SharedPreferences
import androidx.preference.PreferenceManager

/** Typed access to the settings edited in [SettingsActivity] (res/xml/settings.xml). */
class Prefs(context: Context) {
    val sp: SharedPreferences = PreferenceManager.getDefaultSharedPreferences(context)

    enum class InputMode { XINPUT, KEYBOARD }
    enum class Renderer { OPENGL, VULKAN, GDI }

    val inputMode get() = if (sp.getString("input_mode", "keyboard") != "xinput") InputMode.KEYBOARD else InputMode.XINPUT
    val showOverlay get() = sp.getBoolean("show_overlay", true)
    val overlayOpacity get() = sp.getInt("overlay_opacity", 60).coerceIn(10, 100) / 100f
    val vibrateOnTouch get() = sp.getBoolean("haptics", true)
    val rumble get() = sp.getBoolean("rumble", true)
    val renderer: Renderer
        get() = when (sp.getString("renderer", "opengl")) {
            "vulkan" -> Renderer.VULKAN
            "gdi" -> Renderer.GDI
            else -> Renderer.OPENGL
        }
    val dxvk get() = sp.getBoolean("dxvk", false)
    val accurateX86 get() = sp.getBoolean("accurate_x86", false)
    val wineDebug: String? get() = sp.getString("winedebug", "")?.trim()?.takeIf { it.isNotEmpty() }
    val mapStorageToD get() = sp.getBoolean("map_storage", true)

    var layoutJson: String?
        get() = sp.getString("pad_layout", null)
        set(v) = sp.edit().putString("pad_layout", v).apply()
}
