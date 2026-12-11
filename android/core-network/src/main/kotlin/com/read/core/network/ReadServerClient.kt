package com.read.core.network

import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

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
        .readTimeout(8, TimeUnit.SECONDS)
        .build(),
    private val json: Json = Json { ignoreUnknownKeys = true },
) : HealthChecker {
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
}
