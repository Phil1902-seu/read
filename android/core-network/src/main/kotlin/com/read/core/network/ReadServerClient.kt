package com.read.core.network

import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response

@Serializable
data class ServerHealth(
    val status: String,
    val version: String,
    @SerialName("auth_required") val authRequired: Boolean,
)

fun interface HealthChecker {
    suspend fun check(baseUrl: String): ServerHealth
}

class ServerConnectionException(message: String, cause: Throwable? = null) : Exception(message, cause)

class ReadServerClient(
    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .build(),
    private val json: Json = Json { ignoreUnknownKeys = true },
) : HealthChecker, LibraryClient, BookDownloader {
    override suspend fun check(baseUrl: String): ServerHealth = withContext(Dispatchers.IO) {
        val url = normalizeServerAddress(baseUrl).toHttpUrl()
            .newBuilder()
            .addPathSegments("api/v1/health")
            .build()
        val request = Request.Builder().url(url).get().build()

        httpClient.newCall(request).execute().use { response ->
            if (!response.isSuccessful) {
                throw ServerConnectionException("服务器返回 HTTP ${response.code}")
            }
            val body = response.body?.string()
                ?: throw ServerConnectionException("服务器返回了空响应")
            try {
                json.decodeFromString<ServerHealth>(body)
            } catch (error: Exception) {
                throw ServerConnectionException("服务器响应格式无效", error)
            }
        }
    }

    override suspend fun listBooks(
        baseUrl: String,
        token: String,
        query: LibraryQuery,
    ): List<RemoteBook> = withContext(Dispatchers.IO) {
        val url = normalizeServerAddress(baseUrl).toHttpUrl()
            .newBuilder()
            .addPathSegments("api/v1/books")
            .apply {
                query.text?.takeIf { it.isNotBlank() }?.let { addQueryParameter("q", it) }
                query.format?.takeIf { it.isNotBlank() }?.let { addQueryParameter("format", it) }
                addQueryParameter("limit", query.limit.toString())
                addQueryParameter("offset", query.offset.toString())
                if (query.unassignedOnly) addQueryParameter("unassigned", "true")
            }
            .build()
        val request = Request.Builder().url(url).get().withToken(token).build()

        httpClient.newCall(request).execute().use { response ->
            rejectUnauthorized(response)
            if (!response.isSuccessful) {
                throw ServerConnectionException("服务器返回 HTTP ${response.code}")
            }
            val body = response.body?.string()
                ?: throw ServerConnectionException("服务器返回了空响应")
            try {
                json.decodeFromString<List<RemoteBook>>(body)
            } catch (error: Exception) {
                throw ServerConnectionException("服务器响应格式无效", error)
            }
        }
    }

    override suspend fun download(
        baseUrl: String,
        token: String,
        fingerprint: String,
        destination: File,
        onProgress: (downloaded: Long, total: Long) -> Unit,
    ): File = withContext(Dispatchers.IO) {
        destination.parentFile?.mkdirs()
        val part = File(destination.parentFile, "${destination.name}.part")
        val alreadyDownloaded = if (part.isFile) part.length() else 0L

        val url = normalizeServerAddress(baseUrl).toHttpUrl()
            .newBuilder()
            .addPathSegments("api/v1/books/$fingerprint/file")
            .build()
        val request = Request.Builder()
            .url(url)
            .get()
            .apply {
                if (alreadyDownloaded > 0) header("Range", "bytes=$alreadyDownloaded-")
            }
            .withToken(token)
            .build()

        httpClient.newCall(request).execute().use { response ->
            rejectUnauthorized(response)
            if (response.code == 404) {
                throw ServerConnectionException("服务器上找不到这本书，可能已被移除")
            }
            if (!response.isSuccessful) {
                throw ServerConnectionException("下载失败：HTTP ${response.code}")
            }
            val body = response.body ?: throw ServerConnectionException("服务器返回了空响应")

            val append = alreadyDownloaded > 0 && response.code == 206
            if (!append) part.delete()
            val startBytes = if (append) alreadyDownloaded else 0L
            val total = response.header("Content-Range")
                ?.substringAfterLast('/')
                ?.toLongOrNull()
                ?: body.contentLength().takeIf { it >= 0 }?.plus(startBytes)
                ?: -1L

            var downloaded = startBytes
            FileOutputStream(part, append).use { output ->
                body.byteStream().use { input ->
                    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                    while (true) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        output.write(buffer, 0, read)
                        downloaded += read
                        onProgress(downloaded, total)
                    }
                }
            }

            if (destination.exists()) destination.delete()
            if (!part.renameTo(destination)) {
                throw ServerConnectionException("无法写入本地缓存文件")
            }
            destination
        }
    }

    private fun Request.Builder.withToken(token: String): Request.Builder = apply {
        if (token.isNotBlank()) header("Authorization", "Bearer $token")
    }

    private fun rejectUnauthorized(response: Response) {
        if (response.code == 401) {
            throw ServerConnectionException("访问令牌无效，请检查服务器配置中的令牌")
        }
    }
}
