package com.read.app

import com.read.corerust.BookChapter
import com.read.corerust.ChapterSummary
import com.read.corerust.RustBook
import com.read.corerust.SearchHit
import com.read.corerust.TextRule

interface ParsedBook {
    val title: String
    val author: String?
    val chapters: List<ChapterSummary>
    fun chapter(index: Int): BookChapter

    /** Chapter with user replacement rules applied (source anchors preserved). */
    fun chapter(index: Int, rules: List<TextRule>): BookChapter = chapter(index)

    /** Full text search across the whole book, matching cleaned text. */
    fun search(query: String, rules: List<TextRule>): List<SearchHit> = emptyList()
}

fun interface BookParser {
    fun open(path: String): ParsedBook
}

/** Opens local cached books through the shared Rust core. */
class RustBookParser : BookParser {
    override fun open(path: String): ParsedBook = RustParsedBook(RustBook.open(path))
}

private class RustParsedBook(private val book: RustBook) : ParsedBook {
    override val title: String get() = book.title
    override val author: String? get() = book.author
    override val chapters: List<ChapterSummary> get() = book.chapters

    override fun chapter(index: Int): BookChapter = book.chapter(index)

    override fun chapter(index: Int, rules: List<TextRule>): BookChapter = book.chapter(index, rules)

    override fun search(query: String, rules: List<TextRule>): List<SearchHit> = book.search(query, rules)
}
