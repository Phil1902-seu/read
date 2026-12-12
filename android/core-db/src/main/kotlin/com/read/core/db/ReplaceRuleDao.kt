package com.read.core.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query

@Dao
interface ReplaceRuleDao {
    @Query(
        """
        SELECT * FROM replace_rules
        WHERE deletedAt IS NULL AND enabled = 1
          AND (scopeFingerprint IS NULL OR scopeFingerprint = :fingerprint)
        ORDER BY sortOrder ASC, updatedAt ASC
        """,
    )
    suspend fun listForBook(fingerprint: String): List<ReplaceRuleEntity>

    @Query("SELECT * FROM replace_rules ORDER BY sortOrder ASC, updatedAt ASC")
    suspend fun listAll(): List<ReplaceRuleEntity>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(rule: ReplaceRuleEntity)

    @Query(
        "UPDATE replace_rules SET enabled = 0, deletedAt = :deletedAt, updatedAt = :deletedAt WHERE id = :id",
    )
    suspend fun softDelete(id: String, deletedAt: Long)
}
