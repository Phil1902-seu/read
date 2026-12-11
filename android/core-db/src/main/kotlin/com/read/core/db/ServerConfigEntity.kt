package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

@Entity(tableName = "server_config")
data class ServerConfigEntity(
    @PrimaryKey val id: Int = 0,
    val baseUrl: String,
    val token: String,
)
