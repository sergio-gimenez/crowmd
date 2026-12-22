package com.sergiogimenez.crowmd

import java.net.URLDecoder

/** Names and paths, with nothing of Android in them so they can be tested. */
object Paths {
    /** Folder next to a note where its pictures go, as on the desktop. */
    const val PICTURES = "assets"

    fun isMarkdown(name: String) = name.substringAfterLast('.', "").lowercase() in setOf("md", "markdown", "mdown", "mkd")

    fun parent(path: String) = path.substringBeforeLast('/', "")

    fun name(path: String) = path.substringAfterLast('/')

    /** Resolves a link written in a note of `dir`. Null if it leaves the open folder. */
    fun resolve(dir: String, link: String): String? {
        val out = ArrayDeque(if (link.startsWith("/")) emptyList() else dir.split('/').filter { it.isNotEmpty() })
        for (part in link.split('/')) {
            when (part) {
                "", "." -> {}
                ".." -> out.removeLastOrNull() ?: return null
                else -> out.addLast(part)
            }
        }
        return out.joinToString("/").ifEmpty { null }
    }

    /** `a%20b.md#part` as a path. A plus sign is only a plus sign. */
    fun decode(link: String): String {
        val path = link.substringBefore('#').substringBefore('?')
        return runCatching { URLDecoder.decode(path.replace("+", "%2B"), "UTF-8") }.getOrDefault(path)
    }

    fun encode(path: String): String = buildString {
        for (byte in path.encodeToByteArray()) {
            val c = byte.toInt().toChar()
            if (byte in 0..127 && (c.isLetterOrDigit() || c in "/-_.~!$&'*+,;=:@")) append(c)
            else append('%').append("%02X".format(byte.toInt() and 0xff))
        }
    }

    /** `shot.png`, then `shot-2.png`, `shot-3.png`… */
    fun numbered(name: String, n: Int): String {
        if (n <= 1) return name
        val dot = name.lastIndexOf('.')
        return if (dot <= 0) "$name-$n" else "${name.substring(0, dot)}-$n${name.substring(dot)}"
    }

    /** The Markdown for a picture. Same escapes as src/images.rs. */
    fun picture(alt: String, path: String): String {
        val text = buildString {
            for (c in alt) {
                if (c in "[]\\*_`$<") append('\\')
                append(if (c.isISOControl()) ' ' else c)
            }
        }
        val url = buildString {
            for (c in path) {
                if (c.isWhitespace() || c.isISOControl() || c in "%()<>#?\\\"") {
                    for (b in c.toString().encodeToByteArray()) append("%%%02X".format(b.toInt() and 0xff))
                } else {
                    append(c)
                }
            }
        }
        return "![$text]($url)"
    }

    /** What a picture is about, going by its name: gallery numbers say nothing. */
    fun altOf(name: String): String {
        val stem = name.substringBeforeLast('.')
        return if (stem.none { it.isLetter() }) "" else stem
    }

    fun isSafeName(name: String) =
        name.isNotBlank() && name != "." && name != ".." && name.none { it == '/' || it == '\\' || it.isISOControl() }

    /** A file name for a note without one, from its first heading or line. */
    fun suggestedName(text: String): String {
        val first = text.lineSequence().map { it.trim() }.firstOrNull { line -> line.any { it.isLetterOrDigit() } } ?: ""
        val slug = buildString {
            for (c in first.lowercase()) {
                if (c.isLetterOrDigit()) append(c) else if (isNotEmpty() && last() != '-') append('-')
                if (length >= 48) break
            }
        }.trim('-')
        return slug.ifEmpty { "note" } + ".md"
    }

    /** The text as the editor keeps it, and how to write it back as it was. */
    data class Text(val text: String, val crlf: Boolean, val bom: Boolean) {
        fun encode(now: String): ByteArray =
            ((if (bom) "\uFEFF" else "") + if (crlf) now.replace("\n", "\r\n") else now).encodeToByteArray()
    }

    /** Null if the bytes are not UTF-8 text: saving those would damage them. */
    fun read(bytes: ByteArray): Text? {
        val raw = runCatching { bytes.decodeToString(throwOnInvalidSequence = true) }.getOrNull() ?: return null
        if ('\u0000' in raw) return null
        val bom = raw.startsWith('\uFEFF')
        val body = if (bom) raw.substring(1) else raw
        val breaks = body.count { it == '\n' }
        val crlf = breaks > 0 && body.windowedSequence(2).count { it == "\r\n" } * 2 > breaks
        return Text(body.replace("\r\n", "\n").replace('\r', '\n'), crlf, bom)
    }
}
