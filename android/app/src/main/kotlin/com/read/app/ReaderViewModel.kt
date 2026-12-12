package com.read.app

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.read.core.db.ReadingProgress
import com.read.core.db.ReadingProgressRepository
import com.read.corerust.ChapterSummary
import com.read.corerust.ReaderBlock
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

data class ReaderUiState(
    val isLoading: Boolean = false,
    val title: String = "",
    val author: String? = null,
    val chapters: List<ChapterSummary> = emptyList(),
    val chapterIndex: Int = 0,
    val chapterTitle: String = "",
    val blocks: List<ReaderBlock> = emptyList(),
    val tocVisible: Boolean = false,
    val error: String? = null,
) {
    val canGoPrevious: Boolean get() = chapterIndex > 0
    val canGoNext: Boolean get() = chapterIndex + 1 < chapters.size
    val progressLabel: String
        get() = if (chapters.isEmpty()) "" else "${chapterIndex + 1} / ${chapters.size}"
}

class ReaderViewModel(
    private val parser: BookParser,
    private val progressRepository: ReadingProgressRepository,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val clock: () -> Long = System::currentTimeMillis,
) : ViewModel() {
    private val _uiState = MutableStateFlow(ReaderUiState())
    val uiState: StateFlow<ReaderUiState> = _uiState.asStateFlow()

    private var fingerprint: String = ""
    private var book: ParsedBook? = null
    private var loadJob: Job? = null

    fun open(fingerprint: String, fallbackTitle: String, filePath: String) {
        if (this.fingerprint == fingerprint && book != null) return
        this.fingerprint = fingerprint
        book = null
        loadJob?.cancel()
        _uiState.value = ReaderUiState(isLoading = true, title = fallbackTitle)
        loadJob = viewModelScope.launch {
            try {
                val opened = withContext(ioDispatcher) { parser.open(filePath) }
                book = opened
                val savedIndex = progressRepository.load(fingerprint)?.chapterIndex ?: 0
                val index = savedIndex.coerceIn(0, (opened.chapters.size - 1).coerceAtLeast(0))
                val chapter = withContext(ioDispatcher) { opened.chapter(index) }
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
                    )
                }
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
        if (_uiState.value.isLoading) return
        if (index !in opened.chapters.indices) {
            hideToc()
            return
        }
        if (index == _uiState.value.chapterIndex && _uiState.value.blocks.isNotEmpty()) {
            hideToc()
            return
        }
        viewModelScope.launch {
            _uiState.update { it.copy(isLoading = true) }
            try {
                val chapter = withContext(ioDispatcher) { opened.chapter(index) }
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

    fun dismissError() {
        _uiState.update { it.copy(error = null) }
    }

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
