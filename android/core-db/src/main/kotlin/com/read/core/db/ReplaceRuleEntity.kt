package com.read.core.db

import androidx.room.Entity
import androidx.room.PrimaryKey

/** A synced text replacement rule (global when [scopeFingerprint] is null). */
@Entity(tableName = "replace_rules")
data class ReplaceRuleEntity(
    @PrimaryKey val id: String,
    val name: String,
    val pattern: String,
    val replacement: String,
    val isRegex: Boolean,
    val scopeFingerprint: String?,
    val enabled: Boolean,
    val sortOrder: Long,
    val updatedAt: Long,
    val deletedAt: Long?,
)
