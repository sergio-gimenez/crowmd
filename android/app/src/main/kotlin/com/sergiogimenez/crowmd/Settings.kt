package com.sergiogimenez.crowmd

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.core.net.toUri

enum class Mode { Write, Source, Split, Preview }

/** Same preferences, names and defaults as the desktop, but for `autosave`. */
data class Settings(
    /** "system", "light" or "dark". */
    val style: String = "system",
    val palette: String = "adwaita",
    val fontSize: Int = 17,
    val serif: Boolean = true,
    val lineNumbers: Boolean = false,
    val highlightLine: Boolean = false,
    val syncScroll: Boolean = true,
    val vim: Boolean = false,
    /** On: Android may end an app that is not on screen at any time. */
    val autosave: Boolean = true,
    val mode: Mode = Mode.Write,
    val sidebar: Boolean = false,
    val folder: Uri? = null,
    val welcomed: Boolean = false,
)

val FONT_SIZES = 13..28

class SettingsStore(context: Context) {
    private val prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    // Permission to a folder doesn't survive a backup, so it isn't in one.
    private val device = context.getSharedPreferences("device", Context.MODE_PRIVATE)

    var value by mutableStateOf(load())
        private set

    private fun load(): Settings {
        val d = Settings()
        return Settings(
            style = prefs.getString("style", d.style)!!,
            palette = prefs.getString("palette", d.palette)!!,
            fontSize = prefs.getInt("font_size", d.fontSize).coerceIn(FONT_SIZES),
            serif = prefs.getBoolean("preview_serif", d.serif),
            lineNumbers = prefs.getBoolean("line_numbers", d.lineNumbers),
            highlightLine = prefs.getBoolean("highlight_line", d.highlightLine),
            syncScroll = prefs.getBoolean("sync_scroll", d.syncScroll),
            vim = prefs.getBoolean("vim", d.vim),
            autosave = prefs.getBoolean("autosave", d.autosave),
            mode = Mode.entries.firstOrNull { it.name == prefs.getString("mode", null) } ?: d.mode,
            sidebar = prefs.getBoolean("sidebar", d.sidebar),
            folder = device.getString("folder", null)?.toUri(),
            welcomed = prefs.getBoolean("welcomed", d.welcomed),
        )
    }

    fun update(change: (Settings) -> Settings) {
        val s = change(value)
        if (s == value) return
        value = s
        prefs.edit {
            putString("style", s.style)
            putString("palette", s.palette)
            putInt("font_size", s.fontSize)
            putBoolean("preview_serif", s.serif)
            putBoolean("line_numbers", s.lineNumbers)
            putBoolean("highlight_line", s.highlightLine)
            putBoolean("sync_scroll", s.syncScroll)
            putBoolean("vim", s.vim)
            putBoolean("autosave", s.autosave)
            putString("mode", s.mode.name)
            putBoolean("sidebar", s.sidebar)
            putBoolean("welcomed", s.welcomed)
        }
        device.edit { putString("folder", s.folder?.toString()) }
    }
}
