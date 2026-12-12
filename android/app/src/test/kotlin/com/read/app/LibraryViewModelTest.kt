package com.read.app

import com.read.core.db.BookCacheRepository
import com.read.core.db.CachedBook
import com.read.core.db.ServerConfig
import com.read.core.db.ServerConfigRepository
import com.read.core.network.BookDownloader
import com.read.core.network.LibraryClient
import com.read.core.network.LibraryQuery
import com.read.core.network.RemoteBook
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class LibraryViewModelTest {
    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun loadsRemoteBooksAndMarksCachedOnes() = runTest {
        val cache = FakeBookCacheRepository(listOf(cachedBook("rf1:1:a")))
        val queries = mutableListOf<LibraryQuery>()
        val client = object : LibraryClient {
            override suspend fun listBooks(
                baseUrl: String,
                token: String,
                query: LibraryQuery,
            ): List<RemoteBook> {
                assertEquals("token", token)
                queries += query
                return listOf(remoteBook("rf1:1:a", "夜航"), remoteBook("rf1:2:b", "山月记"))
            }
        }
        val viewModel = LibraryViewModel(
            configRepository = FakeServerConfigRepository(ServerConfig("http://nas.local:8080", "token")),
            libraryClient = client,
            downloader = FakeDownloader(tempFolder.root),
            bookCache = cache,
            downloadDir = tempFolder.root,
        )
        viewModel.onQueryChange("夜")
        viewModel.refresh()

        assertEquals("夜", queries.last().text)
        assertNull(viewModel.uiState.value.error)
        assertEquals(listOf(true, false), viewModel.uiState.value.books.map { it.cached })
        assertEquals("http://nas.local:8080", viewModel.uiState.value.serverAddress)
    }

    @Test
    fun missingServerAddressShowsSetupHintWithoutCallingServer() = runTest {
        var called = false
        val viewModel = LibraryViewModel(
            configRepository = FakeServerConfigRepository(ServerConfig()),
            libraryClient = object : LibraryClient {
                override suspend fun listBooks(
                    baseUrl: String,
                    token: String,
                    query: LibraryQuery,
                ): List<RemoteBook> {
                    called = true
                    return emptyList()
                }
            },
            downloader = FakeDownloader(tempFolder.root),
            bookCache = FakeBookCacheRepository(),
            downloadDir = tempFolder.root,
        )

        assertEquals(false, called)
        assertTrue(viewModel.uiState.value.error.orEmpty().contains("配置服务器"))
    }

    @Test
    fun networkFailureFallsBackToCachedBooks() = runTest {
        val cache = FakeBookCacheRepository(listOf(cachedBook("rf1:1:a")))
        val viewModel = LibraryViewModel(
            configRepository = FakeServerConfigRepository(ServerConfig("http://nas.local:8080", "")),
            libraryClient = object : LibraryClient {
                override suspend fun listBooks(
                    baseUrl: String,
                    token: String,
                    query: LibraryQuery,
                ): List<RemoteBook> = throw IOException("cannot reach nas")
            },
            downloader = FakeDownloader(tempFolder.root),
            bookCache = cache,
            downloadDir = tempFolder.root,
        )

        assertEquals("cannot reach nas", viewModel.uiState.value.error)
        assertEquals(listOf("rf1:1:a"), viewModel.uiState.value.books.map { it.book.fingerprint })
        assertEquals(true, viewModel.uiState.value.books.single().cached)
    }

    @Test
    fun downloadStoresBookInCacheAndReportsMessage() = runTest {
        val cache = FakeBookCacheRepository()
        val viewModel = LibraryViewModel(
            configRepository = FakeServerConfigRepository(ServerConfig("http://nas.local:8080", "")),
            libraryClient = object : LibraryClient {
                override suspend fun listBooks(
                    baseUrl: String,
                    token: String,
                    query: LibraryQuery,
                ): List<RemoteBook> = listOf(remoteBook("rf1:1:a", "夜航"))
            },
            downloader = FakeDownloader(tempFolder.root),
            bookCache = cache,
            downloadDir = tempFolder.root,
        )

        viewModel.download("rf1:1:a")

        assertEquals(listOf("rf1:1:a"), cache.stored.map { it.fingerprint })
        assertEquals(tempFolder.root.absolutePath, File(cache.stored.single().localPath).parentFile?.absolutePath)
        assertEquals(emptyMap<String, DownloadProgress>(), viewModel.uiState.value.downloads)
        assertTrue(viewModel.uiState.value.message.orEmpty().contains("夜航"))
    }

    @Test
    fun downloadFailureKeepsBookUncachedAndShowsError() = runTest {
        val cache = FakeBookCacheRepository()
        val viewModel = LibraryViewModel(
            configRepository = FakeServerConfigRepository(ServerConfig("http://nas.local:8080", "")),
            libraryClient = object : LibraryClient {
                override suspend fun listBooks(
                    baseUrl: String,
                    token: String,
                    query: LibraryQuery,
                ): List<RemoteBook> = listOf(remoteBook("rf1:1:a", "夜航"))
            },
            downloader = FakeDownloader(tempFolder.root, fail = true),
            bookCache = cache,
            downloadDir = tempFolder.root,
        )

        viewModel.download("rf1:1:a")

        assertEquals(emptyList<CachedBook>(), cache.stored)
        assertEquals(emptyMap<String, DownloadProgress>(), viewModel.uiState.value.downloads)
        assertNotNull(viewModel.uiState.value.error)
    }

    private fun remoteBook(fingerprint: String, title: String) = RemoteBook(
        fingerprint = fingerprint,
        format = "epub",
        title = title,
        author = "作者",
        fileSize = 1024,
        hasCover = true,
        updatedAt = 1_700_000_000_000,
    )

    private fun cachedBook(fingerprint: String) = CachedBook(
        fingerprint = fingerprint,
        title = "已缓存的书",
        author = null,
        format = "epub",
        fileSize = 1024,
        localPath = "/data/books/$fingerprint.epub",
        cachedAt = 1_700_000_000_000,
    )

    private class FakeServerConfigRepository(
        private val config: ServerConfig,
    ) : ServerConfigRepository {
        override suspend fun load(): ServerConfig = config
        override suspend fun save(config: ServerConfig) = Unit
    }

    private class FakeBookCacheRepository(
        initial: List<CachedBook> = emptyList(),
    ) : BookCacheRepository {
        private val state = MutableStateFlow(initial)
        val stored: List<CachedBook> get() = state.value

        override fun observeCached(): Flow<List<CachedBook>> = state

        override suspend fun find(fingerprint: String): CachedBook? =
            state.value.firstOrNull { it.fingerprint == fingerprint }

        override suspend fun put(book: CachedBook) {
            state.value = state.value.filterNot { it.fingerprint == book.fingerprint } + book
        }

        override suspend fun remove(fingerprint: String) {
            state.value = state.value.filterNot { it.fingerprint == fingerprint }
        }
    }

    private class FakeDownloader(
        private val directory: File,
        private val fail: Boolean = false,
    ) : BookDownloader {
        override suspend fun download(
            baseUrl: String,
            token: String,
            fingerprint: String,
            destination: File,
            onProgress: (downloaded: Long, total: Long) -> Unit,
        ): File {
            if (fail) throw IOException("网络中断")
            destination.parentFile?.mkdirs()
            destination.writeText("content")
            onProgress(7, 7)
            return destination
        }
    }
}
