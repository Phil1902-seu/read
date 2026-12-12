package com.read.app

import com.read.core.db.PageMode
import com.read.core.db.ReaderSettings
import com.read.core.db.ReaderSettingsRepository
import com.read.core.db.ReaderTheme
import com.read.core.db.ReadingProgress
import com.read.core.db.ReadingProgressRepository
import com.read.core.db.ReadingSession
import com.read.core.db.ReadingSessionRepository
import com.read.core.db.ReplaceRule
import com.read.core.db.ReplaceRuleRepository
import com.read.corerust.BookChapter
import com.read.corerust.ChapterSummary
import com.read.corerust.ReaderBlock
import com.read.corerust.ReaderSpan
import com.read.corerust.SearchHit
import com.read.corerust.TextRule
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderViewModelTest {
    private val chapters = listOf(
        chapter(0, "第一章 启程", "第一段正文。"),
        chapter(1, "第二章 归途", "第二段正文。"),
        chapter(2, "第三章 重逢", "第三段正文。"),
    )

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun openRestoresSavedChapterAndRendersBlocks() = runTest {
        val progress = FakeProgressRepository(
            ReadingProgress("rf1:1:a", chapterIndex = 1, updatedAt = 1_700_000_000_000),
        )
        val parser = FakeBookParser(chapters)
        val viewModel = ReaderViewModel(parser, progress, UnconfinedTestDispatcher())

        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        val state = viewModel.uiState.value
        assertEquals(false, state.isLoading)
        assertEquals("/data/books/a.epub", parser.openedPath)
        assertEquals("夜航", state.title)
        assertEquals("圣埃克苏佩里", state.author)
        assertEquals(1, state.chapterIndex)
        assertEquals("第二章 归途", state.chapterTitle)
        assertEquals("第二段正文。", paragraphText(state.blocks))
        assertEquals("2 / 3", state.progressLabel)
        assertEquals(true, state.canGoPrevious)
        assertEquals(true, state.canGoNext)
    }

    @Test
    fun outOfRangeProgressFallsBackToLastChapter() = runTest {
        val progress = FakeProgressRepository(
            ReadingProgress("rf1:1:a", chapterIndex = 99, updatedAt = 0),
        )
        val viewModel = ReaderViewModel(FakeBookParser(chapters), progress, UnconfinedTestDispatcher())

        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        assertEquals(2, viewModel.uiState.value.chapterIndex)
        assertEquals(false, viewModel.uiState.value.canGoNext)
    }

    @Test
    fun movingBetweenChaptersSavesProgress() = runTest {
        val progress = FakeProgressRepository()
        val viewModel = ReaderViewModel(FakeBookParser(chapters), progress, UnconfinedTestDispatcher())
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")
        assertEquals(0, progress.stored?.chapterIndex)

        viewModel.next()

        assertEquals(1, viewModel.uiState.value.chapterIndex)
        assertEquals("第二段正文。", paragraphText(viewModel.uiState.value.blocks))
        assertEquals(1, progress.stored?.chapterIndex)

        viewModel.previous()

        assertEquals(0, viewModel.uiState.value.chapterIndex)
        assertEquals(0, progress.stored?.chapterIndex)
    }

    @Test
    fun chapterOutOfRangeIsIgnored() = runTest {
        val progress = FakeProgressRepository()
        val viewModel = ReaderViewModel(FakeBookParser(chapters), progress, UnconfinedTestDispatcher())
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        viewModel.openChapter(9)

        assertEquals(0, viewModel.uiState.value.chapterIndex)
    }

    @Test
    fun parserFailureShowsErrorInsteadOfCrashing() = runTest {
        val viewModel = ReaderViewModel(
            FakeBookParser(chapters, fail = true),
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
        )

        viewModel.open("rf1:1:a", "夜航", "/data/books/broken.epub")

        assertEquals(false, viewModel.uiState.value.isLoading)
        assertNotNull(viewModel.uiState.value.error)
    }

    @Test
    fun readerSettingsAreLoadedAndPersistedOnChange() = runTest {
        val settingsRepository = FakeSettingsRepository(
            ReaderSettings(fontSize = 20, pageMode = PageMode.Page, theme = ReaderTheme.Night),
        )
        val viewModel = ReaderViewModel(
            FakeBookParser(chapters),
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
            clock = { 1_000 },
            settingsRepository = settingsRepository,
        )

        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        assertEquals(20, viewModel.uiState.value.settings.fontSize)
        assertEquals(PageMode.Page, viewModel.uiState.value.settings.pageMode)

        viewModel.showSettings()
        assertTrue(viewModel.uiState.value.settingsVisible)

        viewModel.updateSettings { it.copy(fontSize = 24, theme = ReaderTheme.EyeCare) }

        assertEquals(24, viewModel.uiState.value.settings.fontSize)
        assertEquals(ReaderTheme.EyeCare, viewModel.uiState.value.settings.theme)
        assertEquals(24, settingsRepository.stored?.fontSize)

        viewModel.hideSettings()
        assertFalse(viewModel.uiState.value.settingsVisible)
    }

    @Test
    fun searchFindsHitsAndJumpsToChapter() = runTest {
        val parser = FakeBookParser(chapters)
        parser.searchResults = listOf(SearchHit(2, "第三章 重逢", "…重逢…"))
        val viewModel = ReaderViewModel(parser, FakeProgressRepository(), UnconfinedTestDispatcher())
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        viewModel.showSearch()
        viewModel.onSearchQueryChange("重逢")
        viewModel.runSearch()

        assertEquals(listOf(SearchHitItem(2, "第三章 重逢", "…重逢…")), viewModel.uiState.value.searchHits)
        assertEquals("重逢", parser.lastQuery)

        viewModel.openSearchHit(viewModel.uiState.value.searchHits.first())

        assertEquals(2, viewModel.uiState.value.chapterIndex)
        assertFalse(viewModel.uiState.value.searchVisible)
    }

    @Test
    fun readingSessionIsRecordedWhenLeavingReader() = runTest {
        var now = 1_000_000L
        val sessions = FakeSessionRepository()
        val viewModel = ReaderViewModel(
            FakeBookParser(chapters),
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
            clock = { now },
            sessionRepository = sessions,
        )
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        now += 30_000
        viewModel.onReaderInteraction()
        now += 15_000
        viewModel.finishReading()

        assertEquals(45L, sessions.recorded.single().durationSeconds)
        assertEquals(45L, viewModel.uiState.value.readSeconds)
    }

    @Test
    fun idleReadingStopsCountingAfterTimeout() = runTest {
        var now = 0L
        val sessions = FakeSessionRepository()
        val viewModel = ReaderViewModel(
            FakeBookParser(chapters),
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
            clock = { now },
            sessionRepository = sessions,
        )
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        now = 120_000
        viewModel.tickReading()
        now = 200_000
        viewModel.finishReading()

        assertEquals(60L, sessions.recorded.single().durationSeconds)
    }

    @Test
    fun chromeVisibilityTogglesForImmersiveReading() = runTest {
        val viewModel = ReaderViewModel(FakeBookParser(chapters), FakeProgressRepository(), UnconfinedTestDispatcher())
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        assertTrue(viewModel.uiState.value.chromeVisible)

        viewModel.toggleChrome()

        assertFalse(viewModel.uiState.value.chromeVisible)
    }

    @Test
    fun rulesAreAppliedWhenLoadingChaptersAndReloadedAfterToggle() = runTest {
        val rule = ReplaceRule(
            id = "r1",
            name = "去广告",
            pattern = "广告",
            replacement = "",
            isRegex = false,
            scopeFingerprint = null,
            enabled = true,
            sortOrder = 0,
            updatedAt = 1,
            deletedAt = null,
        )
        val rulesRepository = FakeRuleRepository(mutableListOf(rule))
        val parser = FakeBookParser(chapters)
        val viewModel = ReaderViewModel(
            parser,
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
            clock = { 2_000 },
            rulesRepository = rulesRepository,
        )

        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        assertEquals(listOf("r1"), parser.lastRules.map { it.id })
        assertEquals(listOf("r1"), viewModel.uiState.value.rules.map { it.id })

        viewModel.setRuleEnabled(rule, false)

        assertFalse(rulesRepository.rules.single().enabled)
        assertTrue(parser.lastRules.isEmpty())
        assertTrue(viewModel.uiState.value.rules.isEmpty())
    }

    @Test
    fun addingBookScopedRulePersistsAndReloadsChapter() = runTest {
        val rulesRepository = FakeRuleRepository()
        val parser = FakeBookParser(chapters)
        val viewModel = ReaderViewModel(
            parser,
            FakeProgressRepository(),
            UnconfinedTestDispatcher(),
            clock = { 3_000 },
            rulesRepository = rulesRepository,
        )
        viewModel.open("rf1:1:a", "夜航", "/data/books/a.epub")

        viewModel.addRule(
            RuleDraft(
                name = "去广告",
                pattern = "广告",
                replacement = "",
                isRegex = false,
                bookOnly = true,
            ),
        )

        val saved = rulesRepository.rules.single()
        assertEquals("rf1:1:a", saved.scopeFingerprint)
        assertEquals(listOf("去广告"), viewModel.uiState.value.rules.map { it.name })
        assertEquals(listOf("去广告"), parser.lastRules.map { it.name })
    }

    private fun paragraphText(blocks: List<ReaderBlock>): String = blocks
        .filterIsInstance<ReaderBlock.Paragraph>()
        .flatMap { it.spans }
        .filterIsInstance<ReaderSpan.Text>()
        .joinToString("") { it.text }

    private companion object {
        fun chapter(index: Int, title: String, body: String) = BookChapter(
            index = index,
            title = title,
            blocks = listOf(
                ReaderBlock.Heading(level = 1, text = title),
                ReaderBlock.Paragraph(listOf(ReaderSpan.Text(body))),
            ),
        )
    }

    private class FakeProgressRepository(
        initial: ReadingProgress? = null,
    ) : ReadingProgressRepository {
        var stored: ReadingProgress? = initial
            private set

        override suspend fun load(fingerprint: String): ReadingProgress? = stored

        override suspend fun save(progress: ReadingProgress) {
            stored = progress
        }
    }

    private class FakeBookParser(
        private val chapterList: List<BookChapter>,
        private val fail: Boolean = false,
    ) : BookParser {
        var openedPath: String? = null
            private set
        var lastRules: List<TextRule> = emptyList()
            private set
        var lastQuery: String? = null
            private set
        var searchResults: List<SearchHit> = emptyList()

        override fun open(path: String): ParsedBook {
            if (fail) throw IOException("文件已损坏")
            openedPath = path
            return object : ParsedBook {
                override val title: String = "夜航"
                override val author: String? = "圣埃克苏佩里"
                override val chapters: List<ChapterSummary> =
                    chapterList.map { ChapterSummary(it.index, it.title) }

                override fun chapter(index: Int): BookChapter = chapterList[index]

                override fun chapter(index: Int, rules: List<TextRule>): BookChapter {
                    lastRules = rules
                    return chapterList[index]
                }

                override fun search(query: String, rules: List<TextRule>): List<SearchHit> {
                    lastQuery = query
                    lastRules = rules
                    return searchResults
                }
            }
        }
    }

    private class FakeSettingsRepository(
        initial: ReaderSettings = ReaderSettings(),
    ) : ReaderSettingsRepository {
        var stored: ReaderSettings = initial
            private set

        override suspend fun load(): ReaderSettings = stored

        override suspend fun save(settings: ReaderSettings) {
            stored = settings
        }
    }

    private class FakeSessionRepository : ReadingSessionRepository {
        val recorded = mutableListOf<ReadingSession>()

        override suspend fun record(session: ReadingSession) {
            recorded += session
        }

        override suspend fun totalSeconds(fingerprint: String): Long =
            recorded.filter { it.fingerprint == fingerprint }.sumOf { it.durationSeconds }
    }

    private class FakeRuleRepository(
        val rules: MutableList<ReplaceRule> = mutableListOf(),
    ) : ReplaceRuleRepository {
        override suspend fun listForBook(fingerprint: String): List<ReplaceRule> = rules
            .filter {
                it.enabled && it.deletedAt == null &&
                    (it.scopeFingerprint == null || it.scopeFingerprint == fingerprint)
            }
            .sortedBy { it.sortOrder }

        override suspend fun listAll(): List<ReplaceRule> = rules.toList()

        override suspend fun save(rule: ReplaceRule) {
            val index = rules.indexOfFirst { it.id == rule.id }
            if (index >= 0) rules[index] = rule else rules += rule
        }

        override suspend fun delete(id: String, deletedAt: Long) {
            val index = rules.indexOfFirst { it.id == id }
            if (index >= 0) {
                rules[index] = rules[index].copy(
                    enabled = false,
                    deletedAt = deletedAt,
                    updatedAt = deletedAt,
                )
            }
        }
    }
}
