package com.read.app

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.read.core.db.BookCacheRepository
import com.read.core.db.CachedBook
import com.read.core.db.ServerConfig
import com.read.core.db.ServerConfigRepository
import com.read.core.network.BookDownloader
import com.read.core.network.LibraryClient
import com.read.core.network.LibraryQuery
import com.read.core.network.RemoteBook
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DownloadProgress(val downloaded: Long, val total: Long) {
    val fraction: Float?
        get() = if (total > 0) (downloaded.toFloat() / total).coerceIn(0f, 1f) else null
}

data class LibraryBook(
    val book: RemoteBook,
    val cached: Boolean = false,
    val localPath: String? = null,
)

data class LibraryUiState(
    val isLoading: Boolean = true,
    val serverAddress: String = "",
    val query: String = "",
    val books: List<LibraryBook> = emptyList(),
    val downloads: Map<String, DownloadProgress> = emptyMap(),
    val error: String? = null,
    val message: String? = null,
)

class LibraryViewModel(
    private val configRepository: ServerConfigRepository,
    private val libraryClient: LibraryClient,
    private val downloader: BookDownloader,
    private val bookCache: BookCacheRepository,
    private val downloadDir: File,
    private val clock: () -> Long = System::currentTimeMillis,
) : ViewModel() {
    private val _uiState = MutableStateFlow(LibraryUiState())
    val uiState: StateFlow<LibraryUiState> = _uiState.asStateFlow()

    private var config = ServerConfig()
    private var cachedBooks: List<CachedBook> = emptyList()
    private var refreshing = false

    init {
        viewModelScope.launch {
            bookCache.observeCached().collect { cached ->
                cachedBooks = cached
                val cachedByFingerprint = cached.associateBy { it.fingerprint }
                _uiState.update { state ->
                    state.copy(
                        books = state.books.map {
                            val entry = cachedByFingerprint[it.book.fingerprint]
                            it.copy(cached = entry != null, localPath = entry?.localPath)
                        },
                    )
                }
            }
        }
        refresh()
    }

    fun onQueryChange(value: String) {
        _uiState.update { it.copy(query = value) }
    }

    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                _uiState.update { it.copy(isLoading = true) }
                val saved = runCatching { configRepository.load() }.getOrNull() ?: ServerConfig()
                config = saved
                val baseUrl = saved.baseUrl.trim()
                if (baseUrl.isBlank()) {
                    _uiState.update {
                        it.copy(
                            isLoading = false,
                            error = "还没有配置服务器地址，请先在设置中连接书房",
                        )
                    }
                    return@launch
                }

                val books = libraryClient.listBooks(
                    baseUrl = baseUrl,
                    token = saved.token,
                    query = LibraryQuery(
                        text = _uiState.value.query.trim().ifBlank { null },
                        limit = 200,
                    ),
                )
                val cachedByFingerprint = cachedBooks.associateBy { it.fingerprint }
                _uiState.update { state ->
                    state.copy(
                        isLoading = false,
                        serverAddress = baseUrl,
                        error = null,
                        books = books.map { book ->
                            val entry = cachedByFingerprint[book.fingerprint]
                            LibraryBook(book, entry != null, entry?.localPath)
                        },
                    )
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _uiState.update { state ->
                    state.copy(
                        isLoading = false,
                        serverAddress = config.baseUrl,
                        error = error.message ?: "无法连接服务器，请检查网络后重试",
                        books = state.books.ifEmpty { cachedBooks.map { it.toOfflineBook() } },
                    )
                }
            } finally {
                refreshing = false
            }
        }
    }

    fun download(fingerprint: String) {
        val state = _uiState.value
        if (fingerprint in state.downloads) return
        val book = state.books.firstOrNull { it.book.fingerprint == fingerprint }?.book ?: return
        val baseUrl = config.baseUrl.trim()
        if (baseUrl.isBlank()) {
            _uiState.update { it.copy(error = "还没有配置服务器地址，请先在设置中连接书房") }
            return
        }

        viewModelScope.launch {
            _uiState.update {
                it.copy(
                    downloads = it.downloads + (fingerprint to DownloadProgress(0, book.fileSize)),
                )
            }
            try {
                val destination = File(downloadDir, "${safeFileName(fingerprint)}.${book.format}")
                val file = downloader.download(
                    baseUrl = baseUrl,
                    token = config.token,
                    fingerprint = fingerprint,
                    destination = destination,
                ) { downloaded, total ->
                    _uiState.update { current ->
                        current.copy(
                            downloads = current.downloads + (
                                fingerprint to DownloadProgress(downloaded, total)
                                ),
                        )
                    }
                }
                bookCache.put(
                    CachedBook(
                        fingerprint = fingerprint,
                        title = book.title,
                        author = book.author,
                        format = book.format,
                        fileSize = book.fileSize,
                        localPath = file.absolutePath,
                        cachedAt = clock(),
                    ),
                )
                _uiState.update {
                    it.copy(
                        downloads = it.downloads - fingerprint,
                        error = null,
                        message = "《${book.title}》已缓存，可离线阅读",
                    )
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _uiState.update {
                    it.copy(
                        downloads = it.downloads - fingerprint,
                        error = error.message ?: "下载失败，请稍后重试",
                    )
                }
            }
        }
    }

    fun consumeMessage() {
        _uiState.update { it.copy(message = null) }
    }

    fun dismissError() {
        _uiState.update { it.copy(error = null) }
    }

    private fun safeFileName(fingerprint: String): String =
        fingerprint.replace(Regex("[^A-Za-z0-9._-]"), "_")

    private fun CachedBook.toOfflineBook() = LibraryBook(
        book = RemoteBook(
            fingerprint = fingerprint,
            format = format,
            title = title,
            author = author,
            fileSize = fileSize,
            updatedAt = cachedAt,
        ),
        cached = true,
        localPath = localPath,
    )
}
