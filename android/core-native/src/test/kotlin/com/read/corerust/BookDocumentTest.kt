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
}
