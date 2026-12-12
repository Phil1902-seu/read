package com.read.core.db

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class RoomBookCacheRepositoryTest {
    private lateinit var database: ReadDatabase

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(
            ApplicationProvider.getApplicationContext<Context>(),
            ReadDatabase::class.java,
        ).build()
    }

    @After
    fun tearDown() {
        database.close()
    }

    @Test
    fun cachedBookCanBeReadBack() = runTest {
        val repository = RoomBookCacheRepository(database.cachedBookDao())
        val book = CachedBook(
            fingerprint = "rf1:1024:abc",
            title = "夜航",
            author = "圣埃克苏佩里",
            format = "epub",
            fileSize = 1024,
            localPath = "/data/books/rf1:1024:abc.epub",
            cachedAt = 1_700_000_000_000,
        )

        repository.put(book)

        assertEquals(book, repository.find("rf1:1024:abc"))
        assertEquals(listOf(book), repository.observeCached().first())
    }

    @Test
    fun removingCachedBookDeletesItLocally() = runTest {
        val repository = RoomBookCacheRepository(database.cachedBookDao())
        repository.put(
            CachedBook(
                fingerprint = "rf1:12:def",
                title = "山月记",
                author = null,
                format = "txt",
                fileSize = 12,
                localPath = "/data/books/rf1:12:def.txt",
                cachedAt = 1_700_000_000_100,
            ),
        )

        repository.remove("rf1:12:def")

        assertNull(repository.find("rf1:12:def"))
        assertEquals(emptyList<CachedBook>(), repository.observeCached().first())
    }
}
