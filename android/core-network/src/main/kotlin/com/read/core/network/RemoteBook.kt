package com.read.core.network

import java.io.File
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class RemoteBook(
    val fingerprint: String,
    val format: String,
    val title: String,
    val author: String? = null,
    val description: String? = null,
    val language: String? = null,
    @SerialName("file_size") val fileSize: Long = 0,
    @SerialName("has_cover") val hasCover: Boolean = false,
    @SerialName("source_kind") val sourceKind: String = "",
    @SerialName("updated_at") val updatedAt: Long = 0,
)

data class LibraryQuery(
    val text: String? = null,
    val format: String? = null,
    val limit: Int = 100,
    val offset: Int = 0,
    val unassignedOnly: Boolean = false,
)

interface LibraryClient {
    suspend fun listBooks(
        baseUrl: String,
        token: String,
        query: LibraryQuery = LibraryQuery(),
    ): List<RemoteBook>
}

interface BookDownloader {
    suspend fun download(
        baseUrl: String,
        token: String,
        fingerprint: String,
        destination: File,
        onProgress: (downloaded: Long, total: Long) -> Unit = { _, _ -> },
    ): File
}
