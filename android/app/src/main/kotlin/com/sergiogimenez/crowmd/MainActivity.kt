package com.sergiogimenez.crowmd

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.view.KeyEvent
import android.view.KeyboardShortcutGroup
import android.view.KeyboardShortcutInfo
import android.view.Menu
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.FileProvider
import androidx.core.content.IntentCompat
import androidx.core.graphics.drawable.toDrawable
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.io.File
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    private val notes by lazy { (application as App).notes }
    private val settings get() = notes.settings

    var page by mutableStateOf<Page?>(null)
        private set
    var editing by mutableStateOf(false)
        private set
    var vimMode by mutableStateOf("")
        private set
    var vimKeys by mutableStateOf("")
        private set
    var zen by mutableStateOf(false)
        private set
    var preferences by mutableStateOf(false)
    /** The sidebar on a phone, where it covers the text. */
    var drawer by mutableStateOf(false)
    /** Whether the window has room for a sidebar and a split. Set by the UI. */
    var wide = false

    private var saving: Int? = null

    private val pickFile = registerForActivityResult(OpenDocument()) { uri ->
        uri?.let {
            notes.keepAccess(it)
            notes.open(it)
        }
    }
    private val pickFolder = registerForActivityResult(OpenDocumentTree()) { uri ->
        uri?.let {
            notes.openFolder(it)
            showSidebar()
        }
    }
    private val pickPictures = registerForActivityResult(PickMultipleVisualMedia(20)) { uris ->
        notes.current?.let { tab -> notes.addPictures(tab, uris.map(notes::pictureOf)) }
    }
    private val chooseFile = registerForActivityResult(object : CreateDocument("application/octet-stream") {
        override fun createIntent(context: Context, input: String) = super.createIntent(context, input).apply {
            notes.folder?.tree?.let { tree ->
                val start = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, start)
            }
        }
    }) { uri ->
        notes.tabs.firstOrNull { it.id == saving }?.let { notes.savedAs(it, uri) }
        saving = null
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        saving = savedInstanceState?.getInt("saving")
        notes.askWhereToSave = { tab ->
            saving = tab.id
            chooseFile.launch(if (tab.uri == null) Paths.suggestedName(tab.text) else tab.name)
        }
        notes.askForFolder = { pickFolder.launch(notes.folder?.tree) }

        val supported = Page.supported(this)
        if (supported) makePage()
        if (savedInstanceState == null) receive(intent)

        setContent {
            val s = settings.value
            val dark = when (s.style) {
                "light" -> false
                "dark" -> true
                else -> isSystemInDarkTheme()
            }
            val palette = notes.palettes.firstOrNull { it.id == s.palette } ?: notes.palettes.first()
            val look = remember(palette, dark) { palette.Look(dark, Palette.accent(this, dark)) }
            LaunchedEffect(page, look, s) { configure(palette, look, dark, s) }
            LaunchedEffect(look) {
                window.setBackgroundDrawable(look.bg.toArgb().toDrawable())
                WindowCompat.getInsetsController(window, window.decorView).apply {
                    isAppearanceLightStatusBars = !dark
                    isAppearanceLightNavigationBars = !dark
                }
            }
            if (supported) Window(this, notes, look) else NeedsWebView(look)
        }
    }

    private fun configure(palette: Palette, look: Palette.Look, dark: Boolean, s: Settings) {
        page?.call(
            "configure",
            JSONObject().put("palette", palette.json).put("dark", dark).put("accent", look.accent.hex())
                .put("serif", s.serif).put("fontSize", s.fontSize).put("lineNumbers", s.lineNumbers)
                .put("highlightLine", s.highlightLine).put("sync", s.syncScroll).put("vim", s.vim),
        )
    }

    private fun makePage() {
        val made = Page(this, notes::media, ::message) {
            // The WebView's process ended. The notes are here: start another.
            page?.destroy()
            makePage()
        }
        page = made
        val s = settings.value
        val dark = s.style == "dark" ||
            (s.style == "system" && resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES)
        val palette = notes.palettes.firstOrNull { it.id == s.palette } ?: notes.palettes.first()
        // Before any tab, or the first one would flash in other colors.
        configure(palette, palette.Look(dark, Palette.accent(this, dark)), dark, s)
        notes.fill(made)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        receive(intent)
    }

    private fun receive(intent: Intent) {
        when (intent.action) {
            Intent.ACTION_VIEW, Intent.ACTION_EDIT -> intent.data?.takeIf { it.scheme == "content" }?.let {
                notes.keepAccess(it)
                notes.open(it)
            }
            Intent.ACTION_SEND -> {
                val file = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                val text = intent.getStringExtra(Intent.EXTRA_TEXT)
                if (file?.scheme == "content") notes.open(file) else if (!text.isNullOrBlank()) notes.newNote(text)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        page?.view?.onResume()
        notes.checkFiles()
    }

    override fun onPause() {
        notes.flush()
        super.onPause()
    }

    override fun onStop() {
        notes.flush()
        super.onStop()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        saving?.let { outState.putInt("saving", it) }
    }

    override fun onDestroy() {
        notes.page = null
        notes.askWhereToSave = {}
        notes.askForFolder = {}
        page?.destroy()
        super.onDestroy()
    }

    // ───────────── from the page ─────────────

    private fun message(json: JSONObject) {
        when (json.getString("t")) {
            "focus" -> editing = json.getBoolean("on")
            "vim" -> {
                vimMode = json.getString("mode")
                vimKeys = json.getString("keys")
            }
            "copy" -> getSystemService(ClipboardManager::class.java)
                .setPrimaryClip(ClipData.newPlainText("Code", json.getString("text")))
            "link" -> openLink(json.getString("url"))
            "ask" -> vimAsks(json.getString("ask"), json.optString("arg"))
            else -> notes.message(json)
        }
    }

    private fun openLink(url: String) {
        val external = externalLink(url)
        when {
            external != null -> runCatching { startActivity(Intent(Intent.ACTION_VIEW, external)) }
                .onFailure { notes.tell("No app opens that link") }
            // `file:`, `intent:` and the like have no business in a note.
            Regex("^[A-Za-z][A-Za-z0-9+.-]*:").containsMatchIn(url) -> notes.tell("CrowMD doesn't open that kind of link")
            url.startsWith("#") -> {}
            else -> notes.openLink(url)
        }
    }

    private fun vimAsks(ask: String, arg: String) {
        val tab = notes.current ?: return
        when (ask) {
            "save" -> notes.save(tab)
            "save-as" -> notes.askWhereToSave(tab)
            "save-close" -> notes.saveAndClose(tab)
            "close" -> notes.close(tab)
            "close!" -> notes.drop(tab)
            "open" -> if (arg.isEmpty()) openFile() else notes.openLink(Paths.encode(arg))
            "new" -> notes.newNote()
            "next" -> notes.step(1)
            "previous" -> notes.step(-1)
        }
    }

    // ───────────── actions ─────────────

    fun openFile() = pickFile.launch(arrayOf("text/*", "application/octet-stream"))
    fun openFolder() = pickFolder.launch(notes.folder?.tree)
    fun addPictures() = pickPictures.launch(PickVisualMediaRequest(ImageOnly))

    fun run(command: String) {
        page?.call("run", command)
    }

    fun find() {
        if (settings.value.mode == Mode.Preview) setMode(Mode.Write)
        page?.view?.requestFocus()
        run("find")
    }

    fun goTo(line: Int) {
        drawer = false
        page?.call("goto", line)
    }

    fun setMode(mode: Mode) = settings.update { it.copy(mode = mode) }

    fun showSidebar() {
        if (wide) settings.update { it.copy(sidebar = true) } else drawer = true
    }

    fun toggleSidebar() {
        if (wide) settings.update { it.copy(sidebar = !it.sidebar) } else drawer = !drawer
    }

    fun zoom(step: Int) = settings.update {
        it.copy(fontSize = if (step == 0) Settings().fontSize else (it.fontSize + step).coerceIn(FONT_SIZES))
    }

    fun zen(on: Boolean) {
        if (zen == on) return
        zen = on
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        if (on) {
            bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            bars.hide(WindowInsetsCompat.Type.systemBars())
            drawer = false
            notes.tell("Go back to leave zen mode")
        } else {
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    fun print() {
        val tab = notes.current ?: return
        page?.call("print") { what -> (what as? JSONObject)?.let { Page.print(this, notes::media, tab.name, it) } }
    }

    /** Shares the note as a Markdown file. */
    fun share() {
        val tab = notes.current ?: return
        notes.flush {
            val dir = File(cacheDir, "shared").apply {
                deleteRecursively()
                mkdirs()
            }
            val name = if (tab.uri == null) Paths.suggestedName(tab.text) else tab.name.takeIf(Paths::isSafeName) ?: "note.md"
            val file = File(dir, name).apply { writeText(tab.text) }
            val uri = FileProvider.getUriForFile(this, "$packageName.shared", file)
            val send = Intent(Intent.ACTION_SEND).setType("text/markdown").putExtra(Intent.EXTRA_STREAM, uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            send.clipData = ClipData.newRawUri(name, uri)
            startActivity(Intent.createChooser(send, null))
        }
    }

    // ───────────── keyboard ─────────────

    private class Shortcut(val label: String, val key: Int, val shift: Boolean = false, val run: () -> Unit)

    /** With Ctrl. The rest, for editing, are the page's. */
    private val shortcuts by lazy {
        listOf(
            Shortcut("New note", KeyEvent.KEYCODE_T) { notes.newNote() },
            Shortcut("Open a file", KeyEvent.KEYCODE_O) { openFile() },
            Shortcut("Save", KeyEvent.KEYCODE_S) { notes.current?.let(notes::save) },
            Shortcut("Save as", KeyEvent.KEYCODE_S, shift = true) { notes.current?.let { notes.askWhereToSave(it) } },
            Shortcut("Print, or save as PDF", KeyEvent.KEYCODE_P) { print() },
            Shortcut("Close the tab", KeyEvent.KEYCODE_W) { notes.current?.let(notes::close) },
            Shortcut("Next tab", KeyEvent.KEYCODE_TAB) { notes.step(1) },
            Shortcut("Previous tab", KeyEvent.KEYCODE_TAB, shift = true) { notes.step(-1) },
            Shortcut("Write", KeyEvent.KEYCODE_1) { setMode(Mode.Write) },
            Shortcut("Source", KeyEvent.KEYCODE_2) { setMode(Mode.Source) },
            Shortcut("Split", KeyEvent.KEYCODE_3) { if (wide) setMode(Mode.Split) },
            Shortcut("Preview", KeyEvent.KEYCODE_4) { setMode(Mode.Preview) },
            Shortcut("Find and replace", KeyEvent.KEYCODE_F) { find() },
            Shortcut("Bigger text", KeyEvent.KEYCODE_EQUALS) { zoom(1) },
            Shortcut("Smaller text", KeyEvent.KEYCODE_MINUS) { zoom(-1) },
            Shortcut("Text size as it started", KeyEvent.KEYCODE_0) { zoom(0) },
            Shortcut("Preferences", KeyEvent.KEYCODE_COMMA) { preferences = true },
        )
    }

    // Lint takes androidx's own override of this public method for a private one.
    @SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val action = action(event) ?: return super.dispatchKeyEvent(event)
        // The matching key up is ours too.
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) action()
        return true
    }

    private fun action(event: KeyEvent): (() -> Unit)? {
        val key = when (event.keyCode) {
            KeyEvent.KEYCODE_N -> KeyEvent.KEYCODE_T
            KeyEvent.KEYCODE_PLUS, KeyEvent.KEYCODE_NUMPAD_ADD -> KeyEvent.KEYCODE_EQUALS
            KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> KeyEvent.KEYCODE_MINUS
            else -> event.keyCode
        }
        return when {
            key == KeyEvent.KEYCODE_F9 -> ::toggleSidebar
            key == KeyEvent.KEYCODE_F11 -> ({ zen(!zen) })
            // With vim on, Esc is vim's.
            key == KeyEvent.KEYCODE_ESCAPE && zen && !settings.value.vim -> ({ zen(false) })
            event.isCtrlPressed && !event.isAltPressed ->
                (shortcuts.firstOrNull { it.key == key && it.shift == event.isShiftPressed }
                    // On many layouts plus is typed with shift.
                    ?: shortcuts.firstOrNull { key == KeyEvent.KEYCODE_EQUALS && it.key == key })?.run
            event.isAltPressed && !event.isCtrlPressed && key in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9 ->
                notes.tabs.getOrNull(key - KeyEvent.KEYCODE_1)?.let { tab -> { notes.select(tab) } }
            else -> null
        }
    }

    /** What the system's list of shortcuts shows (Meta + /). */
    override fun onProvideKeyboardShortcuts(data: MutableList<KeyboardShortcutGroup>, menu: Menu?, deviceId: Int) {
        val ctrl = KeyEvent.META_CTRL_ON
        val app = shortcuts.map {
            KeyboardShortcutInfo(it.label, it.key, ctrl or if (it.shift) KeyEvent.META_SHIFT_ON else 0)
        } + KeyboardShortcutInfo("Outline and files", KeyEvent.KEYCODE_F9, 0) +
            KeyboardShortcutInfo("Zen mode", KeyEvent.KEYCODE_F11, 0)
        val editing = listOf(
            "Bold" to KeyEvent.KEYCODE_B, "Italic" to KeyEvent.KEYCODE_I, "Inline code" to KeyEvent.KEYCODE_E,
            "Link" to KeyEvent.KEYCODE_K, "Undo" to KeyEvent.KEYCODE_Z,
        ).map { (label, key) -> KeyboardShortcutInfo(label, key, ctrl) } +
            (1..3).map { KeyboardShortcutInfo("Heading $it", KeyEvent.KEYCODE_0 + it, ctrl or KeyEvent.META_ALT_ON) }
        data += KeyboardShortcutGroup("CrowMD", app)
        data += KeyboardShortcutGroup("Editing", editing)
    }
}
