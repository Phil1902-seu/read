package com.read.corerust

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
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

data class SearchHit(
    val chapterIndex: Int,
    val title: String,
    val snippet: String,
)

/** A replacement rule serialized to the Rust core's JSON contract. */
@Serializable
data class TextRule(
    val id: String,
    val name: String,
    val pattern: String,
    val replacement: String,
    @SerialName("is_regex") val isRegex: Boolean,
    @SerialName("scope_fingerprint") val scopeFingerprint: String?,
    val enabled: Boolean,
    @SerialName("sort_order") val sortOrder: Long,
    @SerialName("updated_at") val updatedAt: Long,
    @SerialName("deleted_at") val deletedAt: Long?,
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
    val fingerprint: String = handle.fingerprint()
    val chapters: List<ChapterSummary> = parseChapters(handle.chaptersJson())

    fun chapter(index: Int, rules: List<TextRule> = emptyList()): BookChapter = if (rules.isEmpty()) {
        parseChapter(handle.chapterJson(index.toUInt()))
    } else {
        parseChapter(
            handle.chapterJsonWithRules(
                index.toUInt(),
                json.encodeToString(rules),
                fingerprint,
            ),
        )
    }

    fun search(query: String, rules: List<TextRule> = emptyList()): List<SearchHit> {
        val source = if (rules.isEmpty()) {
            handle.searchJson(query, null, null)
        } else {
            handle.searchJson(query, json.encodeToString(rules), fingerprint)
        }
        return parseSearchHits(source)
    }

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

internal fun parseSearchHits(source: String): List<SearchHit> =
    json.parseToJsonElement(source).jsonArray.map { element ->
        val item = element.jsonObject
        SearchHit(
            chapterIndex = item.int("chapter_index"),
            title = item.string("chapter_title").orEmpty(),
            snippet = item.string("snippet").orEmpty(),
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
