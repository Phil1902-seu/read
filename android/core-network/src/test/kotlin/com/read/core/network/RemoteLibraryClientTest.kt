package com.read.core.network

import java.io.File
import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class RemoteLibraryClientTest {
    private val server = MockWebServer()

    @get:Rule
    val tempFolder = TemporaryFolder()

    @After
    fun tearDown() {
        server.shutdown()
    }

    @Test
    fun listBooksSendsTokenAndParsesServerPayload() = runTest {
        server.enqueue(
            MockResponse()
                .setResponseCode(200)
                .setHeader("Content-Type", "application/json")
                .setBody(
                    """
                    [
                      {
                        "fingerprint": "rf1:1024:abc",
                        "format": "epub",
                        "title": "夜航",
                        "author": "圣埃克苏佩里",
                        "description": "一封夜航员的信",
                        "language": "zh",
                        "file_size": 1024,
                        "has_cover": true,
                        "file_path": "/books/night.epub",
                        "source_kind": "books_ro",
                        "updated_at": 1700000000000
                      },
                      {
                        "fingerprint": "rf1:12:def",
                        "format": "txt",
                        "title": "山月记",
                        "author": null,
                        "description": null,
                        "language": null,
                        "file_size": 12,
                        "has_cover": false,
                        "file_path": "/data/uploads/moon.txt",
                        "source_kind": "upload",
                        "updated_at": 1700000001000
                      }
                    ]
                    """.trimIndent(),
                ),
        )

        val books = ReadServerClient().listBooks(
            baseUrl = server.url("/").toString(),
            token = "secret-token",
            query = LibraryQuery(text = "夜", limit = 50, offset = 40),
        )

        assertEquals(2, books.size)
        assertEquals(
            RemoteBook(
                fingerprint = "rf1:1024:abc",
                format = "epub",
                title = "夜航",
                author = "圣埃克苏佩里",
                description = "一封夜航员的信",
                language = "zh",
                fileSize = 1024,
                hasCover = true,
                sourceKind = "books_ro",
                updatedAt = 1700000000000,
            ),
            books.first(),
        )
        assertEquals(false, books[1].hasCover)
        assertEquals(null, books[1].author)

        val request = server.takeRequest()
        assertEquals("GET", request.method)
        assertEquals("/api/v1/books", request.requestUrl?.encodedPath)
        assertEquals("Bearer secret-token", request.getHeader("Authorization"))
        assertEquals("夜", request.requestUrl?.queryParameter("q"))
        assertEquals("50", request.requestUrl?.queryParameter("limit"))
        assertEquals("40", request.requestUrl?.queryParameter("offset"))
    }

    @Test
    fun listBooksReportsInvalidToken() = runTest {
        server.enqueue(
            MockResponse()
                .setResponseCode(401)
                .setBody("""{"error":"未授权：请填写访问令牌"}"""),
        )

        val error = assertThrows(ServerConnectionException::class.java) {
            kotlinx.coroutines.runBlocking {
                ReadServerClient().listBooks(server.url("/").toString(), "bad-token")
            }
        }

        assertTrue(error.message.orEmpty().contains("令牌"))
    }

    @Test
    fun downloadWritesWholeFileAndReportsProgress() = runTest {
        server.enqueue(
            MockResponse()
                .setResponseCode(200)
                .setHeader("Content-Type", "application/epub+zip")
                .setBody("epub-bytes"),
        )
        val destination = File(tempFolder.root, "cached/book.epub")
        val progress = mutableListOf<Pair<Long, Long>>()

        val file = ReadServerClient().download(
            baseUrl = server.url("/").toString(),
            token = "secret-token",
            fingerprint = "rf1:1024:abc",
            destination = destination,
            onProgress = { downloaded, total -> progress.add(downloaded to total) },
        )

        assertEquals("epub-bytes", file.readText())
        assertTrue(file.exists())
        assertEquals(10L to 10L, progress.last())
        val request = server.takeRequest()
        assertEquals("/api/v1/books/rf1:1024:abc/file", request.requestUrl?.encodedPath)
        assertEquals("Bearer secret-token", request.getHeader("Authorization"))
        assertEquals(null, request.getHeader("Range"))
    }

    @Test
    fun downloadResumesFromPartialFileWithRangeHeader() = runTest {
        val destination = File(tempFolder.root, "cached/book.txt")
        destination.parentFile?.mkdirs()
        File(destination.parentFile, "book.txt.part").writeText("abc")
        server.enqueue(
            MockResponse()
                .setResponseCode(206)
                .setHeader("Content-Range", "bytes 3-5/6")
                .setBody("def"),
        )

        val file = ReadServerClient().download(
            baseUrl = server.url("/").toString(),
            token = "",
            fingerprint = "rf1:6:def",
            destination = destination,
        )

        assertEquals("abcdef", file.readText())
        assertTrue(!File(destination.parentFile, "book.txt.part").exists())
        val request = server.takeRequest()
        assertEquals("bytes=3-", request.getHeader("Range"))
        assertEquals(null, request.getHeader("Authorization"))
    }

    @Test
    fun downloadReportsMissingBook() = runTest {
        server.enqueue(MockResponse().setResponseCode(404))

        assertThrows(ServerConnectionException::class.java) {
            kotlinx.coroutines.runBlocking {
                ReadServerClient().download(
                    baseUrl = server.url("/").toString(),
                    token = "",
                    fingerprint = "rf1:1:gone",
                    destination = File(tempFolder.root, "gone.txt"),
                )
            }
        }
    }
}
