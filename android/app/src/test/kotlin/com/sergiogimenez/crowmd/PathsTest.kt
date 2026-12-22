package com.sergiogimenez.crowmd

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PathsTest {
    @Test
    fun linksResolveFromTheNoteAndStayInTheFolder() {
        assertEquals("ideas/a.md", Paths.resolve("ideas", "a.md"))
        assertEquals("b/c.md", Paths.resolve("ideas/deep", "../../b/./c.md"))
        assertEquals("a.md", Paths.resolve("ideas", "/a.md"))
        assertNull(Paths.resolve("ideas", "../../etc/passwd"))
        assertNull(Paths.resolve("", ".."))
    }

    @Test
    fun linksDecode() {
        assertEquals("my note.md", Paths.decode("my%20note.md#part"))
        assertEquals("a+b.md", Paths.decode("a+b.md"))
        assertEquals("100%.md", Paths.decode("100%.md"))
        assertEquals("año/🐦.md", Paths.decode(Paths.encode("año/🐦.md")))
    }

    @Test
    fun picturesAreLinkedAsOnTheDesktop() {
        assertEquals("![a\\[1\\]](assets/a%20%281%29.png)", Paths.picture("a[1]", "assets/a (1).png"))
        assertEquals("shot.png", Paths.numbered("shot.png", 1))
        assertEquals("shot-2.png", Paths.numbered("shot.png", 2))
        assertEquals("shot-3", Paths.numbered("shot", 3))
        assertEquals("", Paths.altOf("1000012345.jpg"))
        assertEquals("shot", Paths.altOf("shot.png"))
    }

    @Test
    fun notesGetANameFromTheirText() {
        assertEquals("queueing-at-the-edge.md", Paths.suggestedName("\n# Queueing at the edge!\n\ntext"))
        assertEquals("note.md", Paths.suggestedName("---\n"))
        assertEquals("canción-nº-2.md", Paths.suggestedName("Canción nº 2"))
    }

    @Test
    fun namesThatLeaveTheFolderAreRefused() {
        assertTrue(Paths.isSafeName("a b.md"))
        for (bad in listOf("", "..", "a/b", "a\\b", "a\u0000")) assertFalse(bad, Paths.isSafeName(bad))
    }

    @Test
    fun filesAreWrittenBackAsTheyWere() {
        for (raw in listOf("a\nb\n", "a\r\nb\r\n", "\uFEFFa\r\nb", "", "ñ")) {
            val bytes = raw.encodeToByteArray()
            val read = Paths.read(bytes)!!
            assertFalse('\r' in read.text)
            assertArrayEquals(raw, bytes, read.encode(read.text))
        }
    }

    @Test
    fun whatIsNotTextIsNotOpened() {
        assertNull(Paths.read(byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47)))
        assertNull(Paths.read("a\u0000b".encodeToByteArray()))
    }
}
