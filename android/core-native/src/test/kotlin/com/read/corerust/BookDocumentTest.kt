package com.read.corerust

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class BookDocumentTest {
    @Test
    fun opensTxtAndMapsChaptersThroughRustCore() {
        val file = File.createTempFile("read-book-", ".txt")
        file.writeText(
            "第一章 启程\n第一段正文。\n\n第二章 归途\n第二段正文。\n",
        )

        try {
            val book = RustBook.open(file.absolutePath)

            assertEquals(2, book.chapters.size)
            assertEquals("第一章 启程", book.chapters[0].title)
            assertEquals("第二章 归途", book.chapters[1].title)
            assertEquals(null, book.author)

            val chapter = book.chapter(1)
            assertEquals(1, chapter.index)
            val paragraphText = chapter.blocks
                .filterIsInstance<ReaderBlock.Paragraph>()
                .flatMap { it.spans }
                .filterIsInstance<ReaderSpan.Text>()
                .joinToString("") { it.text }
            assertTrue(
                "unexpected chapter text: $paragraphText",
                paragraphText.contains("第二段正文"),
            )
            assertTrue(
                "chapter should expose a heading block",
                chapter.blocks.any { it is ReaderBlock.Heading },
            )
        } finally {
            file.delete()
        }
    }

    @Test
    fun searchesBookAndAppliesCleaningRulesThroughSharedCore() {
        val file = File.createTempFile("read-search-", ".txt")
        file.writeText(
            "第一章 启程\n黑暗森林就在眼前。\n\n第二章 归途\n广告推广 真正的正文。\n",
        )

        try {
            val book = RustBook.open(file.absolutePath)

            val hits = book.search("黑暗森林")
            assertEquals(1, hits.size)
            assertEquals(0, hits[0].chapterIndex)
            assertEquals("第一章 启程", hits[0].title)
            assertTrue(hits[0].snippet.contains("黑暗森林"))

            val rule = TextRule(
                id = "r1",
                name = "去广告",
                pattern = "广告推广 ",
                replacement = "",
                isRegex = false,
                scopeFingerprint = null,
                enabled = true,
                sortOrder = 0,
                updatedAt = 1,
                deletedAt = null,
            )
            val chapter = book.chapter(1, listOf(rule))
            val text = chapter.blocks
                .filterIsInstance<ReaderBlock.Paragraph>()
                .flatMap { it.spans }
                .filterIsInstance<ReaderSpan.Text>()
                .joinToString("") { it.text }
            assertTrue("unexpected cleaned text: $text", text.contains("真正的正文"))
            assertTrue("ad text should be removed: $text", !text.contains("广告推广"))
            assertTrue(book.search("广告推广", listOf(rule)).isEmpty())
        } finally {
            file.delete()
        }
    }
}
