package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

/** Single-row table (`id = 1`) holding the reader typography and page settings. */
@Entity(tableName = "reader_settings")
data class ReaderSettingsEntity(
    @PrimaryKey val id: Int = 1,
    val fontSize: Int,
    val lineHeight: Float,
    val paragraphSpacing: Int,
    val horizontalMargin: Int,
    val theme: String,
    val pageMode: String,
)
