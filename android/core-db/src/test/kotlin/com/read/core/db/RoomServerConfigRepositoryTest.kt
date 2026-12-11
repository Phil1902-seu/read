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
class RoomServerConfigRepositoryTest {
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
    fun emptyConfigIsReturnedBeforeFirstSave() = runTest {
        val repository = RoomServerConfigRepository(database.serverConfigDao())

        assertEquals(ServerConfig(), repository.load())
    }

    @Test
    fun savedAddressAndTokenCanBeReadByANewRepository() = runTest {
        val expected = ServerConfig("http://nas.local:8080", "secret-token")
        RoomServerConfigRepository(database.serverConfigDao()).save(expected)

        val restored = RoomServerConfigRepository(database.serverConfigDao()).load()

        assertEquals(expected, restored)
    }
}
