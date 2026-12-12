package com.read.core.db

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

data class CachedBook(
    val fingerprint: String,
    val title: String,
    val author: String?,
    val format: String,
    val fileSize: Long,
    val localPath: String,
    val cachedAt: Long,
)

interface BookCacheRepository {
    fun observeCached(): Flow<List<CachedBook>>
    suspend fun find(fingerprint: String): CachedBook?
    suspend fun put(book: CachedBook)
    suspend fun remove(fingerprint: String)
}

class RoomBookCacheRepository(
    private val dao: CachedBookDao,
) : BookCacheRepository {
    override fun observeCached(): Flow<List<CachedBook>> = dao.observeAll().map { rows ->
        rows.map { it.toCachedBook() }
    }

    override suspend fun find(fingerprint: String): CachedBook? =
        dao.find(fingerprint)?.toCachedBook()

    override suspend fun put(book: CachedBook) {
        dao.upsert(
            CachedBookEntity(
                fingerprint = book.fingerprint,
                title = book.title,
                author = book.author,
                format = book.format,
                fileSize = book.fileSize,
                localPath = book.localPath,
                cachedAt = book.cachedAt,
            ),
        )
    }

    override suspend fun remove(fingerprint: String) {
        dao.delete(fingerprint)
    }

    private fun CachedBookEntity.toCachedBook() = CachedBook(
        fingerprint = fingerprint,
        title = title,
        author = author,
        format = format,
        fileSize = fileSize,
        localPath = localPath,
        cachedAt = cachedAt,
    )
}
