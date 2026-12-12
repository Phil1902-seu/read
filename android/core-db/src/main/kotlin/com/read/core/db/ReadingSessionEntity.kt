package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

@Entity(tableName = "reading_sessions")
data class ReadingSessionEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val fingerprint: String,
    val startedAt: Long,
    val endedAt: Long,
    val durationSeconds: Long,
)
