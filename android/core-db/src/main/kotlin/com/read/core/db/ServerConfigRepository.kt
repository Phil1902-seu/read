package com.read.core.db

data class ServerConfig(
    val baseUrl: String = "",
    val token: String = "",
)

interface ServerConfigRepository {
    suspend fun load(): ServerConfig
    suspend fun save(config: ServerConfig)
}

class RoomServerConfigRepository(
    private val dao: ServerConfigDao,
) : ServerConfigRepository {
    override suspend fun load(): ServerConfig = dao.get()
        ?.let { ServerConfig(it.baseUrl, it.token) }
        ?: ServerConfig()

    override suspend fun save(config: ServerConfig) {
        dao.upsert(ServerConfigEntity(baseUrl = config.baseUrl, token = config.token))
    }
}
