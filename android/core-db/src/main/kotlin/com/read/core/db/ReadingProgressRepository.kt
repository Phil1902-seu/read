package com.read.core.db

data class ReadingProgress(
    val fingerprint: String,
    val chapterIndex: Int,
    val updatedAt: Long,
)

interface ReadingProgressRepository {
    suspend fun load(fingerprint: String): ReadingProgress?
    suspend fun save(progress: ReadingProgress)
}

class RoomReadingProgressRepository(
    private val dao: ReadingProgressDao,
) : ReadingProgressRepository {
    override suspend fun load(fingerprint: String): ReadingProgress? =
        dao.find(fingerprint)?.let {
            ReadingProgress(it.fingerprint, it.chapterIndex, it.updatedAt)
        }

    override suspend fun save(progress: ReadingProgress) {
        dao.upsert(
            ReadingProgressEntity(
                fingerprint = progress.fingerprint,
                chapterIndex = progress.chapterIndex,
                updatedAt = progress.updatedAt,
            ),
        )
    }
}
