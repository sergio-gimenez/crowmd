package com.sergiogimenez.crowmd

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

@Composable
fun Preferences(notes: Notes, onClose: () -> Unit) {
    val s = notes.settings.value
    val change = notes.settings::update
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(
            Modifier.padding(16.dp).widthIn(max = 560.dp),
            shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.background, tonalElevation = 0.dp,
        ) {
            Column {
                Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 8.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Preferences", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                    IconButton(onClose) { Glyph(R.drawable.ic_close, "Close") }
                }
                Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 24.dp)) {
                    Section("Appearance")
                    Choice(listOf("system" to "System", "light" to "Light", "dark" to "Dark"), s.style) { v -> change { it.copy(style = v) } }
                    Spacer(Modifier.height(12.dp))
                    Schemes(notes)

                    Section("Text")
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Size", Modifier.weight(1f))
                        val step = { by: Int -> change { it.copy(fontSize = (it.fontSize + by).coerceIn(FONT_SIZES)) } }
                        TextButton({ step(-1) }, enabled = s.fontSize > FONT_SIZES.first) { Text("A−") }
                        Text("${s.fontSize}", Modifier.width(28.dp))
                        TextButton({ step(1) }, enabled = s.fontSize < FONT_SIZES.last) { Text("A+") }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Preview typeface", Modifier.weight(1f))
                        Box(Modifier.width(190.dp)) {
                            Choice(listOf("serif" to "Serif", "sans" to "Sans"), if (s.serif) "serif" else "sans") { v ->
                                change { it.copy(serif = v == "serif") }
                            }
                        }
                    }

                    Section("Editor")
                    Toggle("Save automatically", "A moment after you stop typing, once the note has a file", s.autosave) { v -> change { it.copy(autosave = v) } }
                    Toggle("Line numbers", null, s.lineNumbers) { v -> change { it.copy(lineNumbers = v) } }
                    Toggle("Highlight the current line", null, s.highlightLine) { v -> change { it.copy(highlightLine = v) } }
                    Toggle("Scroll panes together", "In Split, on a tablet", s.syncScroll) { v -> change { it.copy(syncScroll = v) } }
                    Toggle("Vim motions", "For a hardware keyboard", s.vim) { v -> change { it.copy(vim = v) } }

                    Spacer(Modifier.height(16.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "CrowMD ${BuildConfig.VERSION_NAME}", Modifier.weight(1f),
                            style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        TextButton({ onClose(); notes.openWelcome() }) { Text("Open the guide") }
                    }
                }
            }
        }
    }
}

@Composable
private fun Section(title: String) = Text(
    title, Modifier.padding(top = 20.dp, bottom = 10.dp),
    style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.primary,
)

@Composable
private fun Choice(options: List<Pair<String, String>>, value: String, pick: (String) -> Unit) {
    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
        options.forEachIndexed { i, (id, label) ->
            SegmentedButton(id == value, { pick(id) }, SegmentedButtonDefaults.itemShape(i, options.size), icon = {}) { Text(label) }
        }
    }
}

@Composable
private fun Toggle(title: String, detail: String?, on: Boolean, set: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).toggleable(on, role = Role.Switch, onValueChange = set).heightIn(min = 56.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title)
            if (detail != null) {
                Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Switch(on, null)
    }
}

/** The schemes as they will look, in the style in use. */
@Composable
private fun Schemes(notes: Notes) {
    val dark = MaterialTheme.colorScheme.background.let { it.red + it.green + it.blue < 1.5f }
    val system = Palette.accent(LocalContext.current, dark)
    Column(Modifier.selectableGroup(), Arrangement.spacedBy(8.dp)) {
        for (row in notes.palettes.chunked(3)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (palette in row) {
                val look = palette.Look(dark, system)
                val on = palette.id == notes.settings.value.palette
                val shape = RoundedCornerShape(12.dp)
                Column(
                    Modifier.weight(1f).clip(shape).background(look.bg)
                        .border(if (on) 2.dp else 1.dp, if (on) look.accent else look.fg.copy(alpha = 0.18f), shape)
                        .selectable(on, role = Role.RadioButton) { notes.settings.update { it.copy(palette = palette.id) } }
                        .padding(12.dp),
                    Arrangement.spacedBy(8.dp),
                ) {
                    Text(palette.name, color = look["heading"], style = MaterialTheme.typography.labelLarge, maxLines = 1)
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        for (color in listOf(look.accent, look["keyword"], look["string"], look["function"], look["number"])) {
                            Box(Modifier.size(11.dp).clip(CircleShape).background(color))
                        }
                    }
                }
            }
        }
    }
}
