package com.read.corerust

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

data class ChapterSummary(
    val index: Int,
    val title: String,
)

sealed interface ReaderSpan {
    data class Text(val text: String) : ReaderSpan
    data class Bold(val text: String) : ReaderSpan
    data class Italic(val text: String) : ReaderSpan
    data class Link(val text: String) : ReaderSpan
}

sealed interface ReaderBlock {
    data class Heading(val level: Int, val text: String) : ReaderBlock
    data class Paragraph(val spans: List<ReaderSpan>) : ReaderBlock
    data class Image(val alt: String?) : ReaderBlock
    data object Separator : ReaderBlock
}

data class BookChapter(
    val index: Int,
    val title: String,
    val blocks: List<ReaderBlock>,
)

/**
 * A book opened through `read-core` (via UniFFI).
 *
 * Chapters are parsed by Rust and delivered as JSON, then mapped to the
 * immutable models above for Compose rendering.
 */
class RustBook private constructor(private val handle: MobileBook) {
    val title: String = handle.title()
    val author: String? = handle.author()
    val chapters: List<ChapterSummary> = parseChapters(handle.chaptersJson())

    fun chapter(index: Int): BookChapter = parseChapter(handle.chapterJson(index.toUInt()))

    companion object {
        fun open(path: String): RustBook = RustBook(MobileBook.openFile(path))
    }
}

private val json = Json { ignoreUnknownKeys = true }

internal fun parseChapters(source: String): List<ChapterSummary> =
    json.parseToJsonElement(source).jsonArray.map { element ->
        val item = element.jsonObject
        ChapterSummary(
            index = item.int("index"),
            title = item.string("title").orEmpty(),
        )
    }

internal fun parseChapter(source: String): BookChapter {
    val root = json.parseToJsonElement(source).jsonObject
    return BookChapter(
        index = root.int("chapter_index"),
        title = root.string("title").orEmpty(),
        blocks = root["blocks"]?.jsonArray.orEmpty().mapNotNull(::parseBlock),
    )
}

private fun parseBlock(element: JsonElement): ReaderBlock? {
    val block = element.jsonObject
    return when (block.string("kind")) {
        "heading" -> ReaderBlock.Heading(
            level = block.int("level"),
            text = block.string("text").orEmpty(),
        )
        "paragraph" -> ReaderBlock.Paragraph(
            spans = block["runs"]?.jsonArray.orEmpty().mapNotNull(::parseSpan),
        )
        "image" -> ReaderBlock.Image(alt = block.string("alt"))
        "separator" -> ReaderBlock.Separator
        else -> null
    }
}

private fun parseSpan(element: JsonElement): ReaderSpan? {
    val entry = element.jsonObject.entries.firstOrNull() ?: return null
    val value = entry.value
    return when (entry.key) {
        "Text" -> ReaderSpan.Text(value.jsonPrimitive.content)
        "Bold" -> ReaderSpan.Bold(value.jsonPrimitive.content)
        "Italic" -> ReaderSpan.Italic(value.jsonPrimitive.content)
        "Link" -> ReaderSpan.Link(text = value.jsonObject.string("text").orEmpty())
        else -> null
    }
}

private fun JsonObject.string(key: String): String? = this[key]?.jsonPrimitive?.contentOrNull

private fun JsonObject.int(key: String): Int = this[key]?.jsonPrimitive?.int ?: 0
