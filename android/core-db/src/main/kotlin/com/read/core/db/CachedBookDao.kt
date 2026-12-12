package com.read.core.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

@Dao
interface CachedBookDao {
    @Query("SELECT * FROM cached_books ORDER BY cachedAt DESC")
    fun observeAll(): Flow<List<CachedBookEntity>>

    @Query("SELECT * FROM cached_books WHERE fingerprint = :fingerprint")
    suspend fun find(fingerprint: String): CachedBookEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(book: CachedBookEntity)

    @Query("DELETE FROM cached_books WHERE fingerprint = :fingerprint")
    suspend fun delete(fingerprint: String)
}
