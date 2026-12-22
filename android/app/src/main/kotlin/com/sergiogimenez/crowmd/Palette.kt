package com.sergiogimenez.crowmd

import android.content.Context
import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.toArgb
import org.json.JSONArray
import org.json.JSONObject

/** A color scheme of the desktop app, read from what web/build.mjs extracts. */
class Palette(val json: JSONObject) {
    val id: String = json.getString("id")
    val name: String = json.getString("name")

    /** `system` stands in for the accent of the scheme that has none. */
    inner class Look(private val dark: Boolean, private val system: Color) {
        private val colors = json.getJSONObject(if (dark) "dark" else "light")

        operator fun get(name: String) = Color(android.graphics.Color.parseColor(colors.getString(name)))

        val bg get() = this["bg"]
        val surface get() = this["surface"]
        val fg get() = this["fg"]
        val accent get() = if (colors.isNull("accent")) system else this["accent"]

        fun material(): ColorScheme {
            val on = if (accent.isLight()) Color(0xD9000000) else Color.White
            val tint = { a: Float -> fg.copy(alpha = a).compositeOver(bg) }
            val chosen = accent.copy(alpha = 0.22f).compositeOver(bg)
            return (if (dark) darkColorScheme() else lightColorScheme()).copy(
                primary = accent, onPrimary = on,
                primaryContainer = chosen, onPrimaryContainer = fg,
                secondary = accent, onSecondary = on,
                secondaryContainer = chosen, onSecondaryContainer = fg,
                tertiary = accent, onTertiary = on,
                background = bg, onBackground = fg,
                surface = bg, onSurface = fg,
                surfaceVariant = tint(0.08f), onSurfaceVariant = tint(0.68f),
                surfaceTint = bg,
                surfaceContainerLowest = bg, surfaceContainerLow = surface,
                surfaceContainer = tint(0.05f), surfaceContainerHigh = tint(0.07f), surfaceContainerHighest = tint(0.11f),
                inverseSurface = tint(0.9f), inverseOnSurface = bg, inversePrimary = accent,
                outline = tint(0.35f), outlineVariant = tint(0.14f),
                error = this["red"], onError = bg,
            )
        }
    }

    companion object {
        fun load(context: Context): List<Palette> {
            val list = JSONArray(context.assets.open("web/palettes.json").use { it.readBytes().decodeToString() })
            return List(list.length()) { Palette(list.getJSONObject(it)) }
        }

        /** The system's accent, as Adwaita follows GNOME's. */
        fun accent(context: Context, dark: Boolean): Color = when {
            Build.VERSION.SDK_INT >= 31 ->
                Color(context.getColor(if (dark) android.R.color.system_accent1_200 else android.R.color.system_accent1_600))
            dark -> Color(0xFF78AEED)
            else -> Color(0xFF1C71D8)
        }
    }
}

private fun Color.isLight() = red * 0.299f + green * 0.587f + blue * 0.114f > 0.62f

fun Color.hex() = "#%06x".format(toArgb() and 0xffffff)
