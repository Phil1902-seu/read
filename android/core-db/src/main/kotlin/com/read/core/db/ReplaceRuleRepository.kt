package com.read.core.db

data class ReplaceRule(
    val id: String,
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

interface ReplaceRuleRepository {
    suspend fun listForBook(fingerprint: String): List<ReplaceRule>
    suspend fun listAll(): List<ReplaceRule>
    suspend fun save(rule: ReplaceRule)
    suspend fun delete(id: String, deletedAt: Long)
}

class RoomReplaceRuleRepository(
    private val dao: ReplaceRuleDao,
) : ReplaceRuleRepository {
    override suspend fun listForBook(fingerprint: String): List<ReplaceRule> =
        dao.listForBook(fingerprint).map { it.toModel() }

    override suspend fun listAll(): List<ReplaceRule> = dao.listAll().map { it.toModel() }

    override suspend fun save(rule: ReplaceRule) {
        dao.upsert(
            ReplaceRuleEntity(
                id = rule.id,
                name = rule.name,
                pattern = rule.pattern,
                replacement = rule.replacement,
                isRegex = rule.isRegex,
                scopeFingerprint = rule.scopeFingerprint,
                enabled = rule.enabled,
                sortOrder = rule.sortOrder,
                updatedAt = rule.updatedAt,
                deletedAt = rule.deletedAt,
            ),
        )
    }

    override suspend fun delete(id: String, deletedAt: Long) = dao.softDelete(id, deletedAt)

    private fun ReplaceRuleEntity.toModel() = ReplaceRule(
        id = id,
        name = name,
        pattern = pattern,
        replacement = replacement,
        isRegex = isRegex,
        scopeFingerprint = scopeFingerprint,
        enabled = enabled,
        sortOrder = sortOrder,
        updatedAt = updatedAt,
        deletedAt = deletedAt,
    )
}
