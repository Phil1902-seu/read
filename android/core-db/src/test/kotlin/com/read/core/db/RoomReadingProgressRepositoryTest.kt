package com.read.core.db

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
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
class RoomReadingProgressRepositoryTest {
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
    fun progressIsEmptyBeforeFirstSave() = runTest {
        val repository = RoomReadingProgressRepository(database.readingProgressDao())

        assertNull(repository.load("rf1:1024:abc"))
    }

    @Test
    fun savedChapterIsRestoredAndOverwrittenForSameBook() = runTest {
        val repository = RoomReadingProgressRepository(database.readingProgressDao())
        repository.save(ReadingProgress("rf1:1024:abc", chapterIndex = 3, updatedAt = 1_700_000_000_000))

        assertEquals(
            ReadingProgress("rf1:1024:abc", chapterIndex = 3, updatedAt = 1_700_000_000_000),
            repository.load("rf1:1024:abc"),
        )

        repository.save(ReadingProgress("rf1:1024:abc", chapterIndex = 8, updatedAt = 1_700_000_001_000))

        assertEquals(8, repository.load("rf1:1024:abc")?.chapterIndex)
    }
}
