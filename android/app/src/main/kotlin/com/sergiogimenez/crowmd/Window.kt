package com.sergiogimenez.crowmd

import android.content.res.Configuration
import android.view.ViewGroup
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import java.text.NumberFormat

/** From here on there is room for the sidebar and for two panes. */
private val WIDE = 600.dp

@Composable
fun Window(activity: MainActivity, notes: Notes, look: Palette.Look) {
    MaterialTheme(look.material()) {
        // Not a Surface: the text on it still has to be told its color.
        CompositionLocalProvider(LocalContentColor provides look.fg) {
            BoxWithConstraints(Modifier.fillMaxSize().background(look.bg)) {
                val wide = maxWidth >= WIDE
                SideEffect { activity.wide = wide }
                val settings = notes.settings.value
                // A phone has no room for a split: it writes instead, and the
                // choice is still there when the window grows.
                val mode = if (!wide && settings.mode == Mode.Split) Mode.Write else settings.mode
                val page = activity.page
                LaunchedEffect(page, mode) { page?.call("setMode", mode.name.lowercase()) }

                val drawer = rememberDrawerState(DrawerValue.Closed)
                LaunchedEffect(activity.drawer, wide) { if (activity.drawer && !wide) drawer.open() else drawer.close() }
                LaunchedEffect(drawer) {
                    snapshotFlow { drawer.currentValue }.collect { if (it == DrawerValue.Closed) activity.drawer = false }
                }
                ModalNavigationDrawer(
                    drawerState = drawer,
                    // Closed, a swipe from the side belongs to the text.
                    gesturesEnabled = drawer.isOpen,
                    drawerContent = {
                        if (!wide) ModalDrawerSheet(Modifier.widthIn(max = 320.dp), drawerContainerColor = look.surface) {
                            Sidebar(activity, notes)
                        }
                    },
                ) {
                    Document(activity, notes, look, mode, wide)
                }
                BackHandler(activity.zen) { activity.zen(false) }
                BackHandler(activity.drawer) { activity.drawer = false }
                Notices(notes)
                Questions(activity, notes)
                if (activity.preferences) Preferences(notes, onClose = { activity.preferences = false })
            }
        }
    }
}

@Composable
private fun Document(activity: MainActivity, notes: Notes, look: Palette.Look, mode: Mode, wide: Boolean) {
    val zen = activity.zen
    val tab = notes.current
    RestWithoutKeyboard(activity)
    Row(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        if (wide && notes.settings.value.sidebar && !zen) {
            Column(Modifier.width(280.dp).fillMaxHeight().background(look.surface.copy(alpha = 0.52f))) { Sidebar(activity, notes) }
            VerticalDivider()
        }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            if (!zen) {
                TopBar(activity, notes, mode, wide)
                if (notes.tabs.size > 1) TabStrip(notes)
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
                activity.page?.let { page ->
                    key(page) {
                        AndroidView(
                            factory = {
                                page.view.also { (it.parent as? ViewGroup)?.removeView(it) }
                            },
                            Modifier.fillMaxSize(),
                        )
                    }
                }
                if (tab == null) Welcome(activity, notes, look)
                else if (wide && !zen) Status(activity, tab, look, Modifier.align(Alignment.BottomEnd))
            }
            if (tab != null && !zen && mode != Mode.Preview && activity.editing) FormatBar(activity, tab, look)
        }
    }
}

/** Puts the text at rest, with every mark hidden, when the keyboard goes. */
@Composable
private fun RestWithoutKeyboard(activity: MainActivity) {
    val shown = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val hardware = LocalConfiguration.current.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
    var before by remember { mutableStateOf(false) }
    LaunchedEffect(shown) {
        if (before && !shown && !hardware) activity.page?.call("blur")
        before = shown
    }
}

// ───────────── bars ─────────────

@Composable
fun Glyph(icon: Int, label: String?, tint: Color = MaterialTheme.colorScheme.onSurface, size: Dp = 21.dp) =
    Icon(painterResource(icon), label, Modifier.size(size), tint)

@Composable
private fun TopBar(activity: MainActivity, notes: Notes, mode: Mode, wide: Boolean) {
    val tab = notes.current
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(activity::toggleSidebar) { Glyph(R.drawable.ic_sidebar, "Outline and files") }
        if (wide) IconButton(activity::openFile) { Glyph(R.drawable.ic_folder_open, "Open a file") }
        Title(notes, tab, wide)
        if (tab != null) Views(activity, mode, wide)
        MainMenu(activity, notes)
    }
}

@Composable
private fun RowScope.Title(notes: Notes, tab: Tab?, wide: Boolean) {
    Column(
        Modifier.weight(1f).padding(horizontal = 8.dp),
        horizontalAlignment = if (wide) Alignment.CenterHorizontally else Alignment.Start,
    ) {
        if (tab == null) return@Column
        Text(
            if (tab.dirty) "• ${tab.name}" else tab.name,
            style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold,
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        val folder = notes.folder
        val path = tab.path
        val place = when {
            tab.uri == null -> "Not saved yet"
            folder != null && path != null -> listOf(folder.name, Paths.parent(path)).filter { it.isNotEmpty() }.joinToString("/")
            else -> null
        }
        if (wide && place != null) {
            Text(
                place, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun Views(activity: MainActivity, mode: Mode, wide: Boolean) {
    val views = buildList {
        add(Triple(Mode.Write, R.drawable.ic_write, "Write"))
        add(Triple(Mode.Source, R.drawable.ic_source, "Source"))
        if (wide) add(Triple(Mode.Split, R.drawable.ic_split, "Split"))
        add(Triple(Mode.Preview, R.drawable.ic_preview, "Preview"))
    }
    Row(
        Modifier.clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.surfaceContainer).selectableGroup(),
    ) {
        for ((view, icon, label) in views) {
            val on = view == mode
            Box(
                Modifier.size(width = if (wide) 52.dp else 42.dp, height = 40.dp).padding(3.dp)
                    .clip(RoundedCornerShape(9.dp))
                    .background(if (on) MaterialTheme.colorScheme.onSurface.copy(alpha = 0.16f) else Color.Transparent)
                    .selectable(on, role = Role.Tab) { activity.setMode(view) },
                Alignment.Center,
            ) { Glyph(icon, label, size = 19.dp) }
        }
    }
}

@Composable
private fun MainMenu(activity: MainActivity, notes: Notes) {
    var open by remember { mutableStateOf(false) }
    val tab = notes.current
    Box {
        IconButton({ open = true }) { Glyph(R.drawable.ic_more, "Menu") }
        DropdownMenu(open, { open = false }, containerColor = MaterialTheme.colorScheme.surfaceContainerHigh) {
            @Composable
            fun item(label: String, enabled: Boolean = true, run: () -> Unit) =
                DropdownMenuItem({ Text(label) }, { open = false; run() }, enabled = enabled)
            item("New note") { notes.newNote() }
            item("Open file…") { activity.openFile() }
            item("Open folder…") { activity.openFolder() }
            HorizontalDivider()
            if (tab != null) {
                item("Save") { notes.save(tab) }
                item("Save as…") { notes.flush { notes.askWhereToSave(tab) } }
                item("Share…") { activity.share() }
                item("Print or save as PDF…") { activity.print() }
                HorizontalDivider()
                item("Find and replace") { activity.find() }
                item("Zen mode") { activity.zen(true) }
                item("Close note") { notes.close(tab) }
                HorizontalDivider()
            }
            item("Preferences") { activity.preferences = true }
        }
    }
}

@Composable
private fun TabStrip(notes: Notes) {
    val scroll = rememberScrollState()
    Row(
        Modifier.fillMaxWidth().horizontalScroll(scroll).padding(start = 8.dp, end = 8.dp, bottom = 6.dp),
        Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
    ) {
        for (tab in notes.tabs) key(tab.id) {
            val on = tab == notes.current
            val place = remember { BringIntoViewRequester() }
            LaunchedEffect(on) { if (on) place.bringIntoView() }
            Row(
                Modifier.bringIntoViewRequester(place).height(38.dp).widthIn(min = 110.dp, max = 220.dp).clip(RoundedCornerShape(10.dp))
                    .background(MaterialTheme.colorScheme.onSurface.copy(alpha = if (on) 0.11f else 0.04f))
                    .selectable(on, role = Role.Tab) { notes.select(tab) }.padding(start = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    if (tab.dirty) "• ${tab.name}" else tab.name, Modifier.weight(1f, fill = false),
                    style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    color = if (on) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Box(Modifier.size(38.dp).clickable(role = Role.Button) { notes.close(tab) }, Alignment.Center) {
                    Glyph(R.drawable.ic_close, "Close ${tab.name}", MaterialTheme.colorScheme.onSurfaceVariant, 15.dp)
                }
            }
        }
        IconButton({ notes.newNote() }, Modifier.size(38.dp)) { Glyph(R.drawable.ic_add, "New note", size = 18.dp) }
    }
}

private class Tool(val icon: Int, val label: String, val command: String)

private val tools = listOf(
    listOf(
        Tool(R.drawable.ic_heading, "Heading", "heading"),
        Tool(R.drawable.ic_bold, "Bold", "bold"),
        Tool(R.drawable.ic_italic, "Italic", "italic"),
        Tool(R.drawable.ic_strike, "Strikethrough", "strike"),
        Tool(R.drawable.ic_code, "Inline code", "code"),
        Tool(R.drawable.ic_math, "Math", "math"),
    ),
    listOf(
        Tool(R.drawable.ic_bullet, "Bulleted list", "bullet"),
        Tool(R.drawable.ic_number, "Numbered list", "number"),
        Tool(R.drawable.ic_task, "Task list", "task"),
        Tool(R.drawable.ic_outdent, "Less indented", "outdent"),
        Tool(R.drawable.ic_indent, "More indented", "indent"),
    ),
    listOf(
        Tool(R.drawable.ic_link, "Link", "link"),
        Tool(R.drawable.ic_image, "Pictures", ""),
        Tool(R.drawable.ic_quote, "Quote", "quote"),
        Tool(R.drawable.ic_codeblock, "Code block", "codeblock"),
    ),
)

@Composable
private fun FormatBar(activity: MainActivity, tab: Tab, look: Palette.Look) {
    Column(Modifier.background(look.surface)) {
        HorizontalDivider()
        Row(Modifier.fillMaxWidth().height(48.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
                tools.forEachIndexed { i, group ->
                    if (i > 0) VerticalDivider(Modifier.height(22.dp).padding(horizontal = 3.dp))
                    for (tool in group) IconButton({ if (tool.command.isEmpty()) activity.addPictures() else activity.run(tool.command) }) {
                        Glyph(tool.icon, tool.label)
                    }
                }
            }
            VerticalDivider(Modifier.height(22.dp))
            IconButton({ activity.run("undo") }, enabled = tab.canUndo) {
                Glyph(R.drawable.ic_undo, "Undo", MaterialTheme.colorScheme.onSurface.copy(alpha = if (tab.canUndo) 1f else 0.3f))
            }
            IconButton({ activity.run("redo") }, enabled = tab.canRedo) {
                Glyph(R.drawable.ic_redo, "Redo", MaterialTheme.colorScheme.onSurface.copy(alpha = if (tab.canRedo) 1f else 0.3f))
            }
        }
    }
}

fun words(n: Int) = if (n == 1) "1 word" else "${NumberFormat.getIntegerInstance().format(n)} words"

@Composable
private fun Status(activity: MainActivity, tab: Tab, look: Palette.Look, modifier: Modifier) {
    Row(
        modifier.padding(12.dp).clip(RoundedCornerShape(99.dp)).background(look.bg.copy(alpha = 0.94f)).padding(horizontal = 12.dp, vertical = 5.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        if (activity.vimMode.isNotEmpty()) {
            val color = when {
                activity.vimMode.startsWith("insert") -> look["green"]
                activity.vimMode.startsWith("visual") -> look["purple"]
                activity.vimMode.startsWith("replace") -> look["red"]
                else -> look.accent
            }
            Text(
                listOf(activity.vimMode.uppercase(), activity.vimKeys).filter { it.isNotEmpty() }.joinToString("  "),
                Modifier.clip(RoundedCornerShape(99.dp)).background(color.copy(alpha = 0.16f)).padding(horizontal = 9.dp, vertical = 2.dp),
                color = color, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold,
            )
        }
        val style = MaterialTheme.typography.labelMedium
        val color = MaterialTheme.colorScheme.onSurfaceVariant
        Text("Ln ${tab.line}, Col ${tab.column}", style = style, color = color)
        Text(words(tab.words), style = style, color = color)
    }
}

// ───────────── nothing open ─────────────

@Composable
private fun Welcome(activity: MainActivity, notes: Notes, look: Palette.Look) {
    Column(
        Modifier.fillMaxSize().background(look.bg).padding(32.dp),
        Arrangement.Center, Alignment.CenterHorizontally,
    ) {
        Logo()
        Spacer(Modifier.height(24.dp))
        Column(Modifier.width(240.dp), Arrangement.spacedBy(4.dp)) {
            Button({ notes.newNote() }, Modifier.fillMaxWidth()) { Text("New note") }
            TextButton(activity::openFile, Modifier.fillMaxWidth()) { Text("Open a file") }
            TextButton(activity::openFolder, Modifier.fillMaxWidth()) { Text("Open a folder") }
        }
    }
}

@Composable
private fun Logo() {
    Box(Modifier.size(88.dp).clip(RoundedCornerShape(22.dp))) {
        // The launcher's layers, cropped as a launcher would.
        Image(painterResource(R.drawable.launcher_background), null, Modifier.fillMaxSize())
        Image(painterResource(R.drawable.launcher_foreground), "CrowMD", Modifier.align(Alignment.Center).size(88.dp).scaled(1.5f))
    }
}

@Composable
fun NeedsWebView(look: Palette.Look) {
    MaterialTheme(look.material()) {
        Box(Modifier.fillMaxSize().background(look.bg).padding(32.dp), Alignment.Center) {
            Text(
                "CrowMD needs a newer Android System WebView. Update it in the Play Store and open CrowMD again.",
                Modifier.widthIn(max = 420.dp), color = look.fg, textAlign = TextAlign.Center,
            )
        }
    }
}

// ───────────── notices and questions ─────────────

@Composable
private fun Notices(notes: Notes) {
    val host = remember { SnackbarHostState() }
    LaunchedEffect(notes) {
        notes.notices.collect {
            val answer = host.showSnackbar(it.text, it.action, duration = if (it.action == null) SnackbarDuration.Short else SnackbarDuration.Long)
            if (answer == SnackbarResult.ActionPerformed) it.run()
        }
    }
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(bottom = 52.dp), Alignment.BottomCenter) {
        SnackbarHost(host)
    }
}

@Composable
private fun Questions(activity: MainActivity, notes: Notes) {
    val done = { notes.question = null }
    // With a keyboard, Enter answers at once: it must never be what loses text.
    val safe = remember { FocusRequester() }
    LaunchedEffect(notes.question) {
        if (notes.question is Question.Close || notes.question is Question.Changed) safe.requestFocus()
    }
    when (val q = notes.question) {
        null -> {}
        is Question.Close -> AlertDialog(
            onDismissRequest = done,
            title = { Text("Save ${q.tab.name}?") },
            text = { Text("Its last changes are not saved, and closing it loses them.") },
            confirmButton = { TextButton({ done(); notes.saveAndClose(q.tab) }, Modifier.focusRequester(safe)) { Text("Save") } },
            dismissButton = {
                TextButton({ done(); notes.drop(q.tab) }) { Text("Discard", color = MaterialTheme.colorScheme.error) }
                TextButton(done) { Text("Cancel") }
            },
        )
        is Question.Changed -> AlertDialog(
            // Until there is an answer, neither text replaces the other.
            onDismissRequest = done,
            title = { Text("${q.tab.name} changed somewhere else") },
            text = { Text("Another app changed the file, and you have changes here too.") },
            confirmButton = { TextButton({ done(); notes.settle(q.tab, useFile = false) }) { Text("Keep mine") } },
            dismissButton = {
                TextButton(done, Modifier.focusRequester(safe)) { Text("Not now") }
                TextButton({ done(); notes.settle(q.tab, useFile = true) }) { Text("Load the file") }
            },
        )
        is Question.NewNote -> {
            var name by remember { mutableStateOf("") }
            val focus = remember { FocusRequester() }
            LaunchedEffect(Unit) { focus.requestFocus() }
            AlertDialog(
                onDismissRequest = done,
                title = { Text("New note") },
                text = {
                    OutlinedTextField(name, { name = it }, Modifier.focusRequester(focus), label = { Text("Name") }, singleLine = true, suffix = { Text(".md") })
                },
                confirmButton = { TextButton({ done(); activity.drawer = false; notes.createNote(name) }, enabled = name.isNotBlank()) { Text("Create") } },
                dismissButton = { TextButton(done) { Text("Cancel") } },
            )
        }
    }
}
