package com.sergiogimenez.crowmd

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

fun Modifier.scaled(by: Float) = scale(by)

@Composable
fun Sidebar(activity: MainActivity, notes: Notes) {
    var files by rememberSaveable { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().padding(8.dp).selectableGroup(),
        Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
    ) {
        for ((label, isFiles) in listOf("Outline" to false, "Files" to true)) {
            val on = files == isFiles
            Text(
                label,
                Modifier.clip(RoundedCornerShape(10.dp))
                    .background(if (on) MaterialTheme.colorScheme.onSurface.copy(alpha = 0.1f) else Color.Transparent)
                    .selectable(on, role = Role.Tab) { files = isFiles; if (isFiles) notes.refreshFiles() }
                    .padding(horizontal = 18.dp, vertical = 10.dp),
                style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.Bold,
            )
        }
    }
    if (files) Files(activity, notes) else Outline(activity, notes.current)
}

@Composable
private fun Item(text: String, on: Boolean = false, icon: Int? = null, indent: Int = 0, strong: Boolean = false, run: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 1.dp).clip(RoundedCornerShape(10.dp))
            .background(if (on) MaterialTheme.colorScheme.onSurface.copy(alpha = 0.09f) else Color.Transparent)
            .clickable(role = Role.Button, onClick = run).heightIn(min = 46.dp)
            .padding(start = (12 + indent * 14).dp, end = 12.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, null, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
        Text(
            text, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis,
            fontWeight = if (strong) FontWeight.SemiBold else FontWeight.Normal,
        )
    }
}

@Composable
private fun Hint(text: String, action: String? = null, run: () -> Unit = {}) {
    Column(Modifier.fillMaxWidth().padding(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        if (action != null) TextButton(run) { Text(action) }
    }
}

@Composable
private fun Outline(activity: MainActivity, tab: Tab?) {
    if (tab == null) return Hint("No note is open")
    if (tab.outline.isEmpty()) Hint("The headings of the note show here")
    val top = tab.outline.minOfOrNull { it.level } ?: 1
    LazyColumn {
        itemsIndexed(tab.outline) { i, h ->
            Item(h.text.ifEmpty { "Untitled" }, on = i == tab.section, indent = h.level - top, strong = h.level == top) { activity.goTo(h.line) }
        }
        item {
            Text(
                words(tab.words), Modifier.padding(horizontal = 18.dp, vertical = 14.dp),
                style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun Files(activity: MainActivity, notes: Notes) {
    val folder = notes.folder
        ?: return Hint("Open the folder where you keep your notes. Their pictures and links work from then on.", "Open a folder") { activity.openFolder() }
    val at = notes.browsing
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (at.isNotEmpty()) {
            IconButton({ notes.browse(Paths.parent(at)) }) { Glyph(R.drawable.ic_back, "Up one folder") }
        }
        Box(Modifier.weight(1f).clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = "Open another folder", onClick = activity::openFolder)) {
            Text(
                if (at.isEmpty()) folder.name else Paths.name(at),
                Modifier.padding(start = if (at.isEmpty()) 14.dp else 4.dp, top = 10.dp, bottom = 10.dp),
                style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton({ notes.question = Question.NewNote }) { Glyph(R.drawable.ic_add, "New note here") }
    }
    if (notes.files.isEmpty()) Hint("No Markdown files here yet")
    LazyColumn {
        items(notes.files, key = { it.path }) { entry ->
            Item(
                if (entry.isFolder) entry.name else entry.name.substringBeforeLast('.'),
                on = entry.path == notes.current?.path,
                icon = if (entry.isFolder) R.drawable.ic_folder else R.drawable.ic_file,
            ) {
                if (entry.isFolder) {
                    notes.browse(entry.path)
                } else {
                    activity.drawer = false
                    notes.open(entry.uri, entry.path)
                }
            }
        }
    }
}
