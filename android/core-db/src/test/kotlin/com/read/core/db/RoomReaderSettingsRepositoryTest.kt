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
class RoomReaderSettingsRepositoryTest {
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
    fun returnsDefaultsBeforeAnySave() = runTest {
        val repository = RoomReaderSettingsRepository(database.readerSettingsDao())

        val settings = repository.load()

        assertEquals(17, settings.fontSize)
        assertEquals(ReaderTheme.Parchment, settings.theme)
        assertEquals(PageMode.Scroll, settings.pageMode)
    }

    @Test
    fun savesAndRestoresTypographyThemeAndPageMode() = runTest {
        val repository = RoomReaderSettingsRepository(database.readerSettingsDao())
        val custom = ReaderSettings(
            fontSize = 21,
            lineHeight = 2.2f,
            paragraphSpacing = 14,
            horizontalMargin = 32,
            theme = ReaderTheme.Night,
            pageMode = PageMode.Page,
        )

        repository.save(custom)

        assertEquals(custom, repository.load())

        repository.save(custom.copy(fontSize = 15, theme = ReaderTheme.EyeCare))

        assertEquals(15, repository.load().fontSize)
        assertEquals(ReaderTheme.EyeCare, repository.load().theme)
    }
}
