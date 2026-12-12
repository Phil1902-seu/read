package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

@Entity(tableName = "reading_progress")
data class ReadingProgressEntity(
    @PrimaryKey val fingerprint: String,
    val chapterIndex: Int,
    val updatedAt: Long,
)
