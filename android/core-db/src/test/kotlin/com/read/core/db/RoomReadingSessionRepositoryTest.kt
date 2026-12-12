package com.read.core.db

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class RoomReadingSessionRepositoryTest {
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
    fun totalSecondsIsZeroBeforeAnySession() = runTest {
        val repository = RoomReadingSessionRepository(database.readingSessionDao())

        assertEquals(0L, repository.totalSeconds("rf1:1:a"))
    }

    @Test
    fun recordsSessionsAndSumsPerBook() = runTest {
        val repository = RoomReadingSessionRepository(database.readingSessionDao())

        repository.record(
            ReadingSession(
                fingerprint = "rf1:1:a",
                startedAt = 1_000,
                endedAt = 121_000,
                durationSeconds = 120,
            ),
        )
        repository.record(
            ReadingSession(
                fingerprint = "rf1:1:a",
                startedAt = 200_000,
                endedAt = 290_000,
                durationSeconds = 90,
            ),
        )
        repository.record(
            ReadingSession(
                fingerprint = "rf1:1:b",
                startedAt = 300_000,
                endedAt = 330_000,
                durationSeconds = 30,
            ),
        )

        assertEquals(210L, repository.totalSeconds("rf1:1:a"))
        assertEquals(30L, repository.totalSeconds("rf1:1:b"))
    }
}
