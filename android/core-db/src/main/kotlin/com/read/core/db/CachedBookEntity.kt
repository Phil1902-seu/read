package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

@Entity(tableName = "cached_books")
data class CachedBookEntity(
    @PrimaryKey val fingerprint: String,
    val title: String,
    val author: String?,
    val format: String,
    val fileSize: Long,
    val localPath: String,
    val cachedAt: Long,
)
