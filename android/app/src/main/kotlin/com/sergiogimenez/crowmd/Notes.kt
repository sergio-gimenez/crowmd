package com.sergiogimenez.crowmd

import android.app.Application
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.webkit.MimeTypeMap
import android.webkit.WebResourceResponse
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.net.toUri
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

class App : Application() {
    /** Lives as long as the process: a save goes on when the window closes. */
    val notes by lazy { Notes(this) }
}

data class Heading(val level: Int, val text: String, val line: Int)

/** An open note. What the window shows of it is observable state. */
class Tab(val id: Int, name: String) {
    var name by mutableStateOf(name)
    /** Null for a note that has no file yet. */
    var uri by mutableStateOf<Uri?>(null)
    /** Place in the open folder, when it is in it. */
    var path by mutableStateOf<String?>(null)
    /** There are changes that are not in the file. */
    var dirty by mutableStateOf(false)

    var outline by mutableStateOf(emptyList<Heading>())
    var words by mutableIntStateOf(0)
    var line by mutableIntStateOf(1)
    var column by mutableIntStateOf(1)
    var section by mutableIntStateOf(-1)
    var canUndo by mutableStateOf(false)
    var canRedo by mutableStateOf(false)

    var text = ""
    var pos = 0
    var top = 0.0
    var form = Paths.Text("", crlf = false, bom = false)
    /** When the file last changed, as far as we know. */
    var modified = 0L
    /** The file changed under unsaved changes, and nobody has chosen yet. */
    var conflict = false
    val saving = Mutex()
    var autosave: Job? = null
}

/** Something to tell, with at most one thing to do about it. */
class Notice(val text: String, val action: String? = null, val run: () -> Unit = {})

/** Questions that need an answer before going on. */
sealed interface Question {
    data class Close(val tab: Tab) : Question
    data class Changed(val tab: Tab) : Question
    data object NewNote : Question
}

/** The open notes and their files. Everything here runs on the main thread. */
class Notes(private val app: App) {
    val settings = SettingsStore(app)
    val palettes = Palette.load(app)

    val tabs = mutableStateListOf<Tab>()
    var current by mutableStateOf<Tab?>(null)
        private set
    var folder by mutableStateOf<Folder?>(null)
        private set
    /** Folder on show in the sidebar, relative to the open one. */
    var browsing by mutableStateOf("")
        private set
    var files by mutableStateOf(emptyList<Folder.Entry>())
        private set
    var question by mutableStateOf<Question?>(null)
    val notices = MutableSharedFlow<Notice>(extraBufferCapacity = 8)

    /** The page, while there is a window. */
    var page: Page? = null
    /** Asks the window for the system's "save as" dialog. */
    var askWhereToSave: (Tab) -> Unit = {}
    var askForFolder: () -> Unit = {}

    private val scope: CoroutineScope = MainScope()
    private val resolver = app.contentResolver
    private val session = File(app.filesDir, "session.json")
    private val drafts = File(app.filesDir, "drafts")
    private var nextId = 1
    private var remembering: Job? = null
    /** After saving an untitled note, close it too. */
    private var closeWhenSaved: Tab? = null

    private class Place(val folder: Folder)
    // Read from the WebView's own threads.
    private val places = ConcurrentHashMap<Int, Place>()

    init {
        settings.value.folder?.let { folder = Folder(app, it) }
        restore()
        if (!settings.value.welcomed) {
            settings.update { it.copy(welcomed = true) }
            if (tabs.isEmpty()) openWelcome()
        }
        refreshFiles()
    }

    fun tell(text: String, action: String? = null, run: () -> Unit = {}) {
        notices.tryEmit(Notice(text, action, run))
    }

    // ───────────── page ─────────────

    /** Puts every tab in a page that has just been made. */
    fun fill(page: Page) {
        this.page = page
        tabs.forEach { place(it); load(it) }
        current?.let { page.call("show", it.id, hasKeyboard()) }
    }

    private fun load(tab: Tab) {
        page?.call(
            "open",
            JSONObject().put("id", tab.id).put("text", tab.text).put("pos", tab.pos).put("top", tab.top).put("base", base(tab)),
        )
    }

    private fun base(tab: Tab): String? = tab.path?.let { docUrl(tab.id, Paths.parent(it)) }

    /** Works out where in the open folder a tab is, so its pictures show. */
    private fun place(tab: Tab) {
        val folder = folder
        tab.path = tab.uri?.let { uri -> folder?.pathOf(uri) ?: tab.path?.takeIf { uri.toString().startsWith(folder?.tree.toString()) } }
        if (folder != null && tab.path != null) places[tab.id] = Place(folder) else places.remove(tab.id)
        page?.call("setBase", tab.id, base(tab))
    }

    /** A picture or video for the page. Called from its threads. */
    fun media(tab: Int, path: String): WebResourceResponse? = runCatching {
        val folder = places[tab]?.folder ?: return null
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(path.substringAfterLast('.', "").lowercase())
        if (mime == null || mime.substringBefore('/') !in setOf("image", "video", "audio")) return null
        val clean = Paths.resolve("", path) ?: return null
        val stream = resolver.openInputStream(folder.find(clean) ?: return null) ?: return null
        // The same name can be another picture tomorrow.
        WebResourceResponse(mime, null, 200, "OK", mapOf("Cache-Control" to "no-cache"), stream)
    }.getOrNull()

    fun message(json: JSONObject) {
        val tab = tabs.firstOrNull { it.id == json.optInt("id", -1) }
        when (json.getString("t")) {
            "dirty" -> tab?.dirty = true
            "change" -> tab?.let { changed(it, json) }
            "outline" -> tab?.apply {
                val items = json.getJSONArray("items")
                outline = List(items.length()) { i ->
                    items.getJSONObject(i).let { Heading(it.getInt("level"), it.getString("text"), it.getInt("line")) }
                }
                words = json.getInt("words")
            }
            "cursor" -> tab?.apply {
                line = json.getInt("line")
                column = json.getInt("col")
                section = json.getInt("section")
                canUndo = json.getBoolean("undo")
                canRedo = json.getBoolean("redo")
            }
            "image" -> tab?.let {
                val bytes = android.util.Base64.decode(json.getString("data"), android.util.Base64.DEFAULT)
                val type = json.getString("type")
                val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(type) ?: "png"
                addPictures(it, listOf(Picture(json.getString("name").ifEmpty { "image.$extension" }, type) { bytes }))
            }
        }
    }

    private fun changed(tab: Tab, json: JSONObject) {
        tab.pos = json.getInt("pos")
        tab.top = json.getDouble("top")
        val text = json.getString("text")
        if (text == tab.text) return
        tab.text = text
        tab.dirty = true
        remember(1000)
        if (settings.value.autosave && tab.uri != null && !tab.conflict) {
            tab.autosave?.cancel()
            tab.autosave = scope.launch {
                delay(700)
                write(tab, quiet = true)
            }
        }
    }

    /** Collects what the page has not sent yet, and keeps it. */
    fun flush(then: () -> Unit = {}) {
        val page = page
        if (page == null || current == null) {
            remember(0)
            return then()
        }
        page.call("flush") { answer ->
            (answer as? JSONObject)?.let { json -> tabs.firstOrNull { it.id == json.optInt("id") }?.let { changed(it, json) } }
            remember(0)
            then()
        }
    }

    // ───────────── tabs ─────────────

    private fun add(name: String, text: String, setUp: Tab.() -> Unit = {}): Tab {
        val tab = Tab(nextId++, name)
        tab.text = text
        tab.setUp()
        tabs += tab
        place(tab)
        load(tab)
        select(tab)
        return tab
    }

    fun select(tab: Tab) {
        current = tab
        page?.call("show", tab.id, hasKeyboard())
        remember(500)
    }

    /** With real keys, a note is ready to type in as soon as it shows. */
    private fun hasKeyboard() = app.resources.configuration.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO

    fun step(by: Int) {
        if (tabs.isNotEmpty()) select(tabs[(tabs.indexOf(current) + by).mod(tabs.size)])
    }

    fun newNote(text: String = "") {
        add("Untitled", text) { dirty = text.isNotEmpty() }
        page?.startTyping()
    }

    fun openWelcome() {
        val text = app.assets.open("web/welcome.md").use { it.readBytes().decodeToString() }
        add("Welcome.md", text)
    }

    /** Asks first if it would lose something. */
    fun close(tab: Tab) = flush {
        when {
            !tab.dirty || (tab.uri == null && tab.text.isBlank()) -> drop(tab)
            tab.uri != null && settings.value.autosave && !tab.conflict -> scope.launch { if (write(tab)) drop(tab) }
            else -> question = Question.Close(tab)
        }
    }

    fun drop(tab: Tab) {
        val at = tabs.indexOf(tab)
        if (at < 0) return
        tab.autosave?.cancel()
        tabs.removeAt(at)
        places.remove(tab.id)
        page?.call("close", tab.id)
        if (current == tab) {
            current = null
            tabs.getOrNull(at.coerceAtMost(tabs.size - 1))?.let(::select)
        }
        remember(0)
    }

    fun saveAndClose(tab: Tab) {
        if (tab.conflict) {
            question = Question.Changed(tab)
        } else if (tab.uri == null) {
            closeWhenSaved = tab
            askWhereToSave(tab)
        } else {
            scope.launch { if (write(tab)) drop(tab) }
        }
    }

    // ───────────── files ─────────────

    /** Opens a file, or shows its tab if it has one. */
    fun open(uri: Uri, path: String? = null, toWrite: Boolean = false) {
        tabs.firstOrNull { sameFile(it.uri, uri) }?.let { return select(it) }
        scope.launch {
            val (read, info) = withContext(Dispatchers.IO) { runCatching { bytes(uri) } to resolver.info(uri) }
            val raw = read.getOrElse { return@launch tell("That file can't be opened") }
            val form = Paths.read(raw) ?: return@launch tell("${info?.name ?: "That file"} is not a text file")
            // It may have been opened twice while it was being read.
            tabs.firstOrNull { sameFile(it.uri, uri) }?.let { return@launch select(it) }
            val blank = tabs.singleOrNull()?.takeIf { it.uri == null && !it.dirty && it.text.isBlank() }
            add(info?.name ?: Paths.name(uri.lastPathSegment ?: "Note"), form.text) {
                this.uri = uri
                this.path = path
                this.form = form
                modified = info?.modified ?: 0
            }
            blank?.let(::drop)
            if (toWrite) page?.startTyping()
        }
    }

    private fun sameFile(a: Uri?, b: Uri): Boolean {
        if (a == null) return false
        if (a == b) return true
        val folder = folder ?: return false
        return folder.pathOf(a)?.let { it == folder.pathOf(b) } == true
    }

    private fun bytes(uri: Uri): ByteArray =
        resolver.openInputStream(uri)?.use { it.readBytes() } ?: throw IOException("No content")

    fun save(tab: Tab) = flush {
        when {
            // Dismissing the question is not an answer to it.
            tab.conflict -> question = Question.Changed(tab)
            tab.uri == null -> askWhereToSave(tab)
            else -> scope.launch { if (write(tab)) tell("Saved") }
        }
    }

    /** The person chose a file in the system's dialog, or not. */
    fun savedAs(tab: Tab, uri: Uri?) {
        val close = closeWhenSaved == tab
        closeWhenSaved = null
        if (uri == null) return
        keepAccess(uri)
        scope.launch {
            val info = withContext(Dispatchers.IO) { resolver.info(uri) }
            tab.uri = uri
            tab.name = info?.name ?: tab.name
            tab.modified = 0
            tab.conflict = false
            tab.dirty = true
            place(tab)
            if (write(tab) && close) drop(tab)
            refreshFiles()
        }
    }

    /** Writes a note to its file. False if it could not, or should not yet. */
    private suspend fun write(tab: Tab, quiet: Boolean = false): Boolean = tab.saving.withLock {
        val uri = tab.uri ?: return false
        if (!tab.dirty) return true
        val text = tab.text
        val result = withContext(Dispatchers.IO) {
            runCatching {
                val now = resolver.info(uri)?.modified ?: 0
                if (tab.modified != 0L && now != 0L && now != tab.modified && !tab.conflict) {
                    val there = Paths.read(bytes(uri))?.text
                    if (there != null && there != text) return@runCatching null
                }
                // "wt": without the t, a shorter note would keep the end of the old one.
                (resolver.openOutputStream(uri, "wt") ?: throw IOException("Not writable")).use { it.write(tab.form.encode(text)) }
                resolver.info(uri)?.modified ?: 0
            }
        }
        val modified = result.getOrElse {
            tell("${tab.name} could not be saved", "Save a copy") { askWhereToSave(tab) }
            return false
        }
        if (modified == null) {
            tab.conflict = true
            question = Question.Changed(tab)
            return false
        }
        tab.modified = modified
        tab.conflict = false
        // Typing may have gone on in the meantime.
        if (tab.text == text) tab.dirty = false
        remember(if (quiet) 500 else 0)
        true
    }

    /** Back in the app: other programs may have changed the files. */
    fun checkFiles() {
        refreshFiles()
        for (tab in tabs.toList()) {
            val uri = tab.uri ?: continue
            scope.launch {
                val now = withContext(Dispatchers.IO) { resolver.info(uri)?.modified } ?: return@launch
                // Left unsaved when the app went away.
                if (tab.dirty && !tab.conflict && settings.value.autosave) {
                    write(tab, quiet = true)
                    return@launch
                }
                if (now == 0L || tab.modified == 0L || now == tab.modified || tab.saving.isLocked) return@launch
                val read = withContext(Dispatchers.IO) { runCatching { Paths.read(bytes(uri)) }.getOrNull() } ?: return@launch
                when {
                    read.text == tab.text -> tab.modified = now
                    tab.dirty -> {
                        tab.conflict = true
                        question = Question.Changed(tab)
                    }
                    else -> take(tab, read, now)
                }
            }
        }
    }

    private fun take(tab: Tab, read: Paths.Text, modified: Long) {
        tab.form = read
        tab.text = read.text
        tab.modified = modified
        tab.dirty = false
        tab.conflict = false
        page?.call("replace", tab.id, read.text)
        remember(0)
    }

    /** Answer to [Question.Changed]: the file's text, or the one here. */
    fun settle(tab: Tab, useFile: Boolean) {
        scope.launch {
            val uri = tab.uri ?: return@launch
            if (!useFile) {
                // `conflict` still on: this time the check is skipped.
                tab.dirty = true
                write(tab)
                return@launch
            }
            val (read, info) = withContext(Dispatchers.IO) {
                runCatching { Paths.read(bytes(uri)) }.getOrNull() to resolver.info(uri)
            }
            if (read == null) tell("${tab.name} can't be read") else take(tab, read, info?.modified ?: 0)
        }
    }

    /** Keeps permission to a file for the next time, if whoever gave it lets us. */
    fun keepAccess(uri: Uri) {
        for (flags in listOf(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            Intent.FLAG_GRANT_READ_URI_PERMISSION,
        )) {
            if (runCatching { resolver.takePersistableUriPermission(uri, flags) }.isSuccess) return
        }
    }

    // ───────────── folder ─────────────

    fun openFolder(tree: Uri) {
        keepAccess(tree)
        settings.update { it.copy(folder = tree) }
        folder = Folder(app, tree)
        browsing = ""
        tabs.forEach(::place)
        refreshFiles()
    }

    fun browse(path: String) {
        browsing = path
        refreshFiles()
    }

    fun refreshFiles() {
        val folder = folder ?: return
        val path = browsing
        scope.launch {
            val list = withContext(Dispatchers.IO) { runCatching { folder.list(path) }.getOrNull() }
            if (path != browsing || folder !== this@Notes.folder) return@launch
            files = list.orEmpty()
                .filter { !it.name.startsWith('.') && (it.isFolder || Paths.isMarkdown(it.name)) }
                .sortedWith(compareBy<Folder.Entry> { !it.isFolder }.thenBy(String.CASE_INSENSITIVE_ORDER) { it.name })
        }
    }

    /** A new file in the folder the sidebar shows. */
    fun createNote(typed: String) {
        val folder = folder ?: return
        val name = typed.trim().let { if (Paths.isMarkdown(it)) it else "$it.md" }
        if (!Paths.isSafeName(name)) return tell("That name can't be used for a file")
        val dir = browsing
        scope.launch {
            val made = withContext(Dispatchers.IO) {
                runCatching {
                    folder.list(dir).firstOrNull { it.name.equals(name, ignoreCase = true) }?.uri
                        // With a general type the provider keeps the name as it is.
                        ?: folder.create(dir, name, "application/octet-stream")
                }.getOrNull()
            } ?: return@launch tell("$name could not be created")
            open(made, if (dir.isEmpty()) name else "$dir/$name", toWrite = true)
            refreshFiles()
        }
    }

    // ───────────── links and pictures ─────────────

    /** Follows a link to another note. False if it is not one. */
    fun openLink(link: String) {
        val tab = current ?: return
        val folder = folder
        val dir = tab.path?.let(Paths::parent)
        if (folder == null || dir == null) {
            return tell("Open the folder of this note to follow its links", "Open folder") { askForFolder() }
        }
        val path = Paths.resolve(dir, Paths.decode(link)) ?: return tell("That link leaves the open folder")
        scope.launch {
            // Notes often link to each other without the extension.
            val uri = withContext(Dispatchers.IO) { folder.find(path) ?: folder.find("$path.md") }
            if (uri == null) tell("${Paths.name(path)} is not there") else open(uri, path)
        }
    }

    class Picture(val name: String, val mime: String, val read: () -> ByteArray)

    fun pictureOf(uri: Uri): Picture {
        val mime = resolver.getType(uri) ?: "image/png"
        val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "png"
        val name = resolver.info(uri)?.name?.takeIf(Paths::isSafeName) ?: "image.$extension"
        return Picture(name, mime) { bytes(uri) }
    }

    /** Copies pictures next to the note and links them at the cursor. */
    fun addPictures(tab: Tab, pictures: List<Picture>) {
        val folder = folder
        val path = tab.path
        if (pictures.isEmpty()) return
        if (tab.uri == null) {
            return tell("Save the note first: its pictures go in a folder next to it", "Save") { askWhereToSave(tab) }
        }
        if (folder == null || path == null) {
            return tell("Open the folder of this note, so pictures can go next to it", "Open folder") { askForFolder() }
        }
        scope.launch {
            val links = withContext(Dispatchers.IO) {
                runCatching {
                    pictures.map {
                        val name = it.name.takeIf(Paths::isSafeName) ?: "image.png"
                        Paths.picture(Paths.altOf(name), folder.addPicture(Paths.parent(path), name, it.mime, it.read()))
                    }
                }.getOrNull()
            }
            if (links == null) tell("The picture could not be stored") else if (current == tab) page?.call("insert", links.joinToString("\n"))
        }
    }

    // ───────────── session ─────────────

    private fun remember(after: Long) {
        remembering?.cancel()
        remembering = scope.launch {
            delay(after)
            val list = JSONArray()
            val texts = mutableMapOf<String, String>()
            for (tab in tabs) {
                val draft = tab.dirty || tab.uri == null
                if (draft) texts["${tab.id}.md"] = tab.text
                list.put(
                    JSONObject().put("id", tab.id).put("name", tab.name).put("uri", tab.uri?.toString()).put("path", tab.path)
                        .put("pos", tab.pos).put("top", tab.top).put("modified", tab.modified).put("dirty", tab.dirty)
                        .put("draft", draft).put("crlf", tab.form.crlf).put("bom", tab.form.bom),
                )
            }
            val json = JSONObject().put("tabs", list).put("current", current?.id ?: -1)
            withContext(Dispatchers.IO) { store(json, texts) }
        }
    }

    @Synchronized
    private fun store(json: JSONObject, texts: Map<String, String>) {
        drafts.mkdirs()
        // Drafts first: the session must never name one that isn't there.
        for ((name, text) in texts) replace(File(drafts, name), text)
        replace(session, json.toString())
        drafts.listFiles()?.filter { it.name !in texts }?.forEach { it.delete() }
    }

    private fun replace(file: File, text: String) {
        val next = File(file.parentFile, "${file.name}.new")
        next.writeText(text)
        next.renameTo(file)
    }

    private fun restore() {
        val json = runCatching { JSONObject(session.readText()) }.getOrNull() ?: return
        val list = json.optJSONArray("tabs") ?: return
        for (i in 0 until list.length()) {
            val o = list.getJSONObject(i)
            val uri = o.optString("uri").ifEmpty { null }?.toUri()
            val draft = if (o.getBoolean("draft")) runCatching { File(drafts, "${o.getInt("id")}.md").readText() }.getOrNull() else null
            val read = if (draft == null && uri != null) runCatching { Paths.read(bytes(uri)) }.getOrNull() else null
            // The file is gone, or permission to it is.
            if (draft == null && read == null) continue
            val tab = Tab(o.getInt("id"), o.getString("name"))
            tab.uri = uri
            tab.path = o.optString("path").ifEmpty { null }
            tab.text = draft ?: read!!.text
            tab.form = read ?: Paths.Text("", o.optBoolean("crlf"), o.optBoolean("bom"))
            tab.modified = if (draft != null) o.optLong("modified") else uri?.let { resolver.info(it)?.modified } ?: 0
            tab.dirty = o.getBoolean("dirty")
            tab.pos = o.optInt("pos")
            tab.top = o.optDouble("top", 0.0)
            tabs += tab
            place(tab)
            nextId = maxOf(nextId, tab.id + 1)
        }
        current = tabs.firstOrNull { it.id == json.optInt("current") } ?: tabs.firstOrNull()
    }
}
