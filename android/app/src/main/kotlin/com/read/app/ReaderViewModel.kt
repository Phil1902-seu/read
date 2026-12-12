package com.read.app

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.read.core.db.PageMode
import com.read.core.db.ReaderSettings
import com.read.core.db.ReaderSettingsRepository
import com.read.core.db.ReadingProgress
import com.read.core.db.ReadingProgressRepository
import com.read.core.db.ReadingSessionRepository
import com.read.core.db.ReplaceRule
import com.read.core.db.ReplaceRuleRepository
import com.read.corerust.ChapterSummary
import com.read.corerust.ReaderBlock
import com.read.corerust.TextRule
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class SearchHitItem(
    val chapterIndex: Int,
    val title: String,
    val snippet: String,
)

/** Draft collected by the "add replacement rule" dialog. */
data class RuleDraft(
    val name: String,
    val pattern: String,
    val replacement: String,
    val isRegex: Boolean,
    val bookOnly: Boolean,
)

data class ReaderUiState(
    val isLoading: Boolean = false,
    val title: String = "",
    val author: String? = null,
    val bookFingerprint: String = "",
    val chapters: List<ChapterSummary> = emptyList(),
    val chapterIndex: Int = 0,
    val chapterTitle: String = "",
    val blocks: List<ReaderBlock> = emptyList(),
    val tocVisible: Boolean = false,
    val error: String? = null,
    val settings: ReaderSettings = ReaderSettings(),
    val settingsVisible: Boolean = false,
    val chromeVisible: Boolean = true,
    val searchVisible: Boolean = false,
    val searchQuery: String = "",
    val searchHits: List<SearchHitItem> = emptyList(),
    val isSearching: Boolean = false,
    val searchError: String? = null,
    val rules: List<ReplaceRule> = emptyList(),
    val readSeconds: Long = 0,
) {
    val canGoPrevious: Boolean get() = chapterIndex > 0
    val canGoNext: Boolean get() = chapterIndex + 1 < chapters.size
    val progressLabel: String
        get() = if (chapters.isEmpty()) "" else "${chapterIndex + 1} / ${chapters.size}"
    val isPageMode: Boolean get() = settings.pageMode == PageMode.Page
    val readTimeLabel: String
        get() = when {
            readSeconds <= 0 -> "还没有阅读记录"
            readSeconds < 60 -> "不到 1 分钟"
            else -> "${readSeconds / 60} 分钟"
        }
}

class ReaderViewModel(
    private val parser: BookParser,
    private val progressRepository: ReadingProgressRepository,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val clock: () -> Long = System::currentTimeMillis,
    private val settingsRepository: ReaderSettingsRepository? = null,
    private val sessionRepository: ReadingSessionRepository? = null,
    private val rulesRepository: ReplaceRuleRepository? = null,
) : ViewModel() {
    private val _uiState = MutableStateFlow(ReaderUiState())
    val uiState: StateFlow<ReaderUiState> = _uiState.asStateFlow()

    private val sessionTimer = ReadingSessionTimer(clock)

    private var fingerprint: String = ""
    private var book: ParsedBook? = null
    private var rules: List<ReplaceRule> = emptyList()
    private var loadJob: Job? = null
    private var chapterJob: Job? = null

    init {
        settingsRepository?.let { repository ->
            viewModelScope.launch {
                runCatching { repository.load() }.getOrNull()?.let { loaded ->
                    _uiState.update { it.copy(settings = loaded) }
                }
            }
        }
    }

    fun open(fingerprint: String, fallbackTitle: String, filePath: String) {
        if (this.fingerprint == fingerprint && book != null) {
            startReadingSession()
            return
        }
        finishReading()
        this.fingerprint = fingerprint
        book = null
        rules = emptyList()
        loadJob?.cancel()
        _uiState.value = ReaderUiState(
            isLoading = true,
            title = fallbackTitle,
            bookFingerprint = fingerprint,
            settings = _uiState.value.settings,
        )
        loadJob = viewModelScope.launch {
            try {
                val opened = withContext(ioDispatcher) { parser.open(filePath) }
                book = opened
                rules = runCatching {
                    rulesRepository?.listForBook(fingerprint).orEmpty()
                }.getOrDefault(emptyList())
                val savedIndex = progressRepository.load(fingerprint)?.chapterIndex ?: 0
                val index = savedIndex.coerceIn(0, (opened.chapters.size - 1).coerceAtLeast(0))
                val chapter = withContext(ioDispatcher) { opened.chapter(index, textRules()) }
                val readSeconds = runCatching {
                    sessionRepository?.totalSeconds(fingerprint) ?: 0L
                }.getOrDefault(0L)
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        title = opened.title.ifBlank { fallbackTitle },
                        author = opened.author,
                        chapters = opened.chapters,
                        chapterIndex = index,
                        chapterTitle = chapter.title,
                        blocks = chapter.blocks,
                        error = null,
                        rules = rules,
                        readSeconds = readSeconds,
                    )
                }
                sessionTimer.start(fingerprint, clock())
                saveProgress(index)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _uiState.update {
                    it.copy(isLoading = false, error = error.message ?: "无法打开这本书")
                }
            }
        }
    }

    fun openChapter(index: Int) {
        val opened = book ?: return
        if (index !in opened.chapters.indices) {
            hideToc()
            return
        }
        if (index == _uiState.value.chapterIndex && _uiState.value.blocks.isNotEmpty()) {
            hideToc()
            return
        }
        chapterJob?.cancel()
        chapterJob = viewModelScope.launch {
            _uiState.update { it.copy(isLoading = true) }
            try {
                val chapter = withContext(ioDispatcher) { opened.chapter(index, textRules()) }
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        chapterIndex = index,
                        chapterTitle = chapter.title,
                        blocks = chapter.blocks,
                        tocVisible = false,
                        error = null,
                    )
                }
                saveProgress(index)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _uiState.update {
                    it.copy(isLoading = false, error = error.message ?: "章节加载失败")
                }
            }
        }
    }

    fun next() = openChapter(_uiState.value.chapterIndex + 1)

    fun previous() = openChapter(_uiState.value.chapterIndex - 1)

    fun showToc() {
        _uiState.update { it.copy(tocVisible = true) }
    }

    fun hideToc() {
        _uiState.update { it.copy(tocVisible = false) }
    }

    fun toggleChrome() {
        _uiState.update { it.copy(chromeVisible = !it.chromeVisible) }
    }

    fun showSettings() {
        _uiState.update { it.copy(settingsVisible = true, searchVisible = false) }
    }

    fun hideSettings() {
        _uiState.update { it.copy(settingsVisible = false) }
    }

    fun updateSettings(transform: (ReaderSettings) -> ReaderSettings) {
        val updated = transform(_uiState.value.settings)
        if (updated == _uiState.value.settings) return
        _uiState.update { it.copy(settings = updated) }
        settingsRepository?.let { repository ->
            viewModelScope.launch { runCatching { repository.save(updated) } }
        }
    }

    fun showSearch() {
        _uiState.update { it.copy(searchVisible = true, settingsVisible = false) }
    }

    fun hideSearch() {
        _uiState.update {
            it.copy(
                searchVisible = false,
                searchQuery = "",
                searchHits = emptyList(),
                isSearching = false,
                searchError = null,
            )
        }
    }

    fun onSearchQueryChange(value: String) {
        _uiState.update { it.copy(searchQuery = value) }
    }

    fun runSearch() {
        val opened = book ?: return
        val query = _uiState.value.searchQuery.trim()
        if (query.isBlank()) {
            _uiState.update { it.copy(searchHits = emptyList(), searchError = null) }
            return
        }
        viewModelScope.launch {
            _uiState.update { it.copy(isSearching = true, searchError = null) }
            try {
                val hits = withContext(ioDispatcher) { opened.search(query, textRules()) }
                _uiState.update {
                    it.copy(
                        isSearching = false,
                        searchHits = hits.map {
                            SearchHitItem(it.chapterIndex, it.title, it.snippet)
                        },
                    )
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _uiState.update {
                    it.copy(
                        isSearching = false,
                        searchHits = emptyList(),
                        searchError = error.message ?: "搜索失败，请稍后重试",
                    )
                }
            }
        }
    }

    fun openSearchHit(hit: SearchHitItem) {
        hideSearch()
        openChapter(hit.chapterIndex)
    }

    fun addRule(draft: RuleDraft) {
        if (draft.pattern.isBlank()) return
        val repository = rulesRepository ?: return
        val now = clock()
        val rule = ReplaceRule(
            id = "rule-$now-${_uiState.value.rules.size}",
            name = draft.name.trim().ifBlank { draft.pattern },
            pattern = draft.pattern,
            replacement = draft.replacement,
            isRegex = draft.isRegex,
            scopeFingerprint = if (draft.bookOnly) fingerprint else null,
            enabled = true,
            sortOrder = _uiState.value.rules.size.toLong(),
            updatedAt = now,
            deletedAt = null,
        )
        viewModelScope.launch {
            runCatching { repository.save(rule) }
            reloadRules()
        }
    }

    fun setRuleEnabled(rule: ReplaceRule, enabled: Boolean) {
        val repository = rulesRepository ?: return
        viewModelScope.launch {
            runCatching {
                repository.save(rule.copy(enabled = enabled, updatedAt = clock()))
            }
            reloadRules()
        }
    }

    fun deleteRule(id: String) {
        val repository = rulesRepository ?: return
        viewModelScope.launch {
            runCatching { repository.delete(id, clock()) }
            reloadRules()
        }
    }

    fun onReaderInteraction() {
        sessionTimer.onInteraction()
    }

    fun startReadingSession() {
        if (!sessionTimer.isTracking && book != null && fingerprint.isNotBlank()) {
            sessionTimer.start(fingerprint, clock())
        }
    }

    fun tickReading() {
        sessionTimer.tick()
    }

    fun finishReading() {
        val session = sessionTimer.finish() ?: return
        _uiState.update { it.copy(readSeconds = it.readSeconds + session.durationSeconds) }
        val repository = sessionRepository ?: return
        viewModelScope.launch { runCatching { repository.record(session) } }
    }

    fun dismissError() {
        _uiState.update { it.copy(error = null) }
    }

    private suspend fun reloadRules() {
        val repository = rulesRepository
        val bookFingerprint = fingerprint
        rules = if (repository != null && bookFingerprint.isNotBlank()) {
            runCatching { repository.listForBook(bookFingerprint) }.getOrDefault(emptyList())
        } else {
            emptyList()
        }
        _uiState.update { it.copy(rules = rules) }
        reloadCurrentChapter()
    }

    private fun reloadCurrentChapter() {
        val opened = book ?: return
        val index = _uiState.value.chapterIndex
        viewModelScope.launch {
            try {
                val chapter = withContext(ioDispatcher) { opened.chapter(index, textRules()) }
                _uiState.update {
                    it.copy(chapterTitle = chapter.title, blocks = chapter.blocks)
                }
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                // Keep the previous chapter on screen when cleaning rules fail.
            }
        }
    }

    private fun textRules(): List<TextRule> = rules.map { it.toTextRule() }

    private fun saveProgress(index: Int) {
        val bookFingerprint = fingerprint
        if (bookFingerprint.isBlank()) return
        viewModelScope.launch {
            runCatching {
                progressRepository.save(
                    ReadingProgress(
                        fingerprint = bookFingerprint,
                        chapterIndex = index,
                        updatedAt = clock(),
                    ),
                )
            }
        }
    }
}

private fun ReplaceRule.toTextRule(): TextRule = TextRule(
    id = id,
    name = name,
    pattern = pattern,
    replacement = replacement,
    isRegex = isRegex,
    scopeFingerprint = scopeFingerprint,
    enabled = enabled,
    sortOrder = sortOrder,
    updatedAt = updatedAt,
    deletedAt = deletedAt,
)
