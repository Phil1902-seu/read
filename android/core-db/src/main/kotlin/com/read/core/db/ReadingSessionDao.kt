package com.read.core.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.Query

@Dao
interface ReadingSessionDao {
    @Insert
    suspend fun insert(session: ReadingSessionEntity): Long

    @Query("SELECT COALESCE(SUM(durationSeconds), 0) FROM reading_sessions WHERE fingerprint = :fingerprint")
    suspend fun totalSeconds(fingerprint: String): Long
}
