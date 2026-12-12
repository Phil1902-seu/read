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
class RoomReplaceRuleRepositoryTest {
    private lateinit var database: ReadDatabase
    private lateinit var repository: RoomReplaceRuleRepository

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(
            ApplicationProvider.getApplicationContext<Context>(),
            ReadDatabase::class.java,
        ).build()
        repository = RoomReplaceRuleRepository(database.replaceRuleDao())
    }

    @After
    fun tearDown() {
        database.close()
    }

    @Test
    fun listsEnabledGlobalAndBookRulesInSortOrder() = runTest {
        repository.save(rule(id = "global-late", scope = null, sortOrder = 2))
        repository.save(rule(id = "other-book", scope = "rf1:other", sortOrder = 0))
        repository.save(rule(id = "global-first", scope = null, sortOrder = 1))
        repository.save(rule(id = "this-book", scope = "rf1:mine", sortOrder = 0))
        repository.save(rule(id = "disabled", scope = null, sortOrder = 0, enabled = false))

        val rules = repository.listForBook("rf1:mine")

        assertEquals(listOf("this-book", "global-first", "global-late"), rules.map { it.id })
    }

    @Test
    fun softDeleteHidesRuleFromBookListAndReEnablingWorks() = runTest {
        repository.save(rule(id = "ad", scope = null, sortOrder = 0))

        repository.delete("ad", deletedAt = 500)

        assertEquals(emptyList<ReplaceRule>(), repository.listForBook("rf1:mine"))

        repository.save(rule(id = "ad", scope = null, sortOrder = 0).copy(deletedAt = null))

        assertEquals(listOf("ad"), repository.listForBook("rf1:mine").map { it.id })
    }

    private fun rule(
        id: String,
        scope: String?,
        sortOrder: Long,
        enabled: Boolean = true,
    ) = ReplaceRule(
        id = id,
        name = "广告",
        pattern = "广告",
        replacement = "",
        isRegex = false,
        scopeFingerprint = scope,
        enabled = enabled,
        sortOrder = sortOrder,
        updatedAt = 100,
        deletedAt = null,
    )
}
