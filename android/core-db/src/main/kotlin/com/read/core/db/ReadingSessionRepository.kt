package com.read.core.db

data class ReadingSession(
    val fingerprint: String,
    val startedAt: Long,
    val endedAt: Long,
    val durationSeconds: Long,
)

interface ReadingSessionRepository {
    suspend fun record(session: ReadingSession)
    suspend fun totalSeconds(fingerprint: String): Long
}

class RoomReadingSessionRepository(
    private val dao: ReadingSessionDao,
) : ReadingSessionRepository {
    override suspend fun record(session: ReadingSession) {
        dao.insert(
            ReadingSessionEntity(
                fingerprint = session.fingerprint,
                startedAt = session.startedAt,
                endedAt = session.endedAt,
                durationSeconds = session.durationSeconds,
            ),
        )
    }

    override suspend fun totalSeconds(fingerprint: String): Long = dao.totalSeconds(fingerprint)
}
