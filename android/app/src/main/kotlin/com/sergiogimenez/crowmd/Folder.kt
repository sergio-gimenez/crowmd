package com.sergiogimenez.crowmd

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import java.io.FileNotFoundException
import java.io.IOException

private const val LOCAL_FILES = "com.android.externalstorage.documents"

/** A folder the person has opened. Paths are relative to it: `ideas/note.md`. */
class Folder(context: Context, val tree: Uri) {
    data class Entry(val name: String, val path: String, val isFolder: Boolean, val uri: Uri)

    private val resolver: ContentResolver = context.contentResolver
    private val rootId = DocumentsContract.getTreeDocumentId(tree)
    private val local = tree.authority == LOCAL_FILES

    val name: String by lazy { query(document(rootId))?.name ?: Paths.name(rootId.substringAfter(':')).ifEmpty { "Files" } }

    private fun document(id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    private fun localId(path: String) = if (rootId.endsWith(":")) rootId + path else "$rootId/$path"

    fun list(path: String): List<Entry> {
        val id = (if (path.isEmpty()) document(rootId) else find(path) ?: return emptyList())
            .let(DocumentsContract::getDocumentId)
        val out = mutableListOf<Entry>()
        resolver.query(
            DocumentsContract.buildChildDocumentsUriUsingTree(tree, id),
            arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE),
            null, null, null,
        )?.use { c ->
            while (c.moveToNext()) {
                val name = c.getString(1) ?: continue
                out += Entry(
                    name,
                    if (path.isEmpty()) name else "$path/$name",
                    c.getString(2) == Document.MIME_TYPE_DIR,
                    document(c.getString(0)),
                )
            }
        }
        return out
    }

    /** The document at a path, or null if there is none. */
    fun find(path: String): Uri? {
        // Ids of files on the device are their paths. Other providers' mean nothing.
        if (local) return document(localId(path)).takeIf { query(it) != null }
        var at = ""
        var uri: Uri? = null
        for (part in path.split('/')) {
            val entry = list(at).firstOrNull { it.name == part } ?: return null
            uri = entry.uri
            at = entry.path
        }
        return uri
    }

    /** Path of a document opened some other way, if it is in here. */
    fun pathOf(uri: Uri): String? {
        if (!local || uri.authority != tree.authority) return null
        val id = runCatching { DocumentsContract.getDocumentId(uri) }.getOrNull() ?: return null
        val prefix = if (rootId.endsWith(":")) rootId else "$rootId/"
        return id.removePrefix(prefix).takeIf { id.startsWith(prefix) && it.isNotEmpty() }
    }

    fun create(dir: String, name: String, mime: String): Uri {
        val parent = if (dir.isEmpty()) document(rootId) else find(dir) ?: throw FileNotFoundException(dir)
        return DocumentsContract.createDocument(resolver, parent, mime, name) ?: throw IOException("Could not create $name")
    }

    /**
     * Stores a picture in the `assets` folder next to a note in `dir`, and
     * returns its path from the note. Nothing is overwritten, and the same
     * picture again is not stored twice.
     */
    fun addPicture(dir: String, name: String, mime: String, bytes: ByteArray): String {
        val pictures = if (dir.isEmpty()) Paths.PICTURES else "$dir/${Paths.PICTURES}"
        if (find(pictures) == null) create(dir, Paths.PICTURES, Document.MIME_TYPE_DIR)
        val there = list(pictures).associateBy { it.name }
        var n = 1
        while (true) {
            val candidate = Paths.numbered(name, n++)
            val old = there[candidate]
            if (old != null) {
                if (!old.isFolder && resolver.openInputStream(old.uri)?.use { it.readBytes() }.contentEquals(bytes)) {
                    return "${Paths.PICTURES}/$candidate"
                }
                continue
            }
            val uri = create(pictures, candidate, mime)
            resolver.openOutputStream(uri, "wt")?.use { it.write(bytes) } ?: throw IOException("Could not write $candidate")
            // The provider has the last word on the name.
            return "${Paths.PICTURES}/${query(uri)?.name ?: candidate}"
        }
    }

    private fun query(uri: Uri) = resolver.info(uri)
}

data class FileInfo(val name: String?, val modified: Long, val writable: Boolean)

/** Null if the file is gone or no longer ours to read. */
fun ContentResolver.info(uri: Uri): FileInfo? = runCatching {
    query(uri, null, null, null, null)?.use { c ->
        if (!c.moveToFirst()) return null
        val name = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        val modified = c.getColumnIndex(Document.COLUMN_LAST_MODIFIED)
        val flags = c.getColumnIndex(Document.COLUMN_FLAGS)
        FileInfo(
            if (name >= 0) c.getString(name) else null,
            if (modified >= 0) c.getLong(modified) else 0,
            // Apps that share a file don't always say: find out when saving.
            flags < 0 || c.getInt(flags) and Document.FLAG_SUPPORTS_WRITE != 0,
        )
    }
}.getOrNull()
