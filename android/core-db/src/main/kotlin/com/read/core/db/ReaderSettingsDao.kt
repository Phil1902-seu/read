package com.read.core.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query

@Dao
interface ReaderSettingsDao {
    @Query("SELECT * FROM reader_settings WHERE id = 1")
    suspend fun find(): ReaderSettingsEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(settings: ReaderSettingsEntity)
}
