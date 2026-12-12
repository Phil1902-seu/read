package com.read.app

import com.read.core.db.ReadingSession

/**
 * Accumulates active reading time and pauses after [idleTimeoutMillis] without
 * interaction, so a book left open does not inflate reading statistics.
 *
 * The caller drives [tick] periodically and reports any touch/scroll through
 * [onInteraction]; all time sources go through [clock] for testability.
 */
class ReadingSessionTimer(
    private val clock: () -> Long = System::currentTimeMillis,
    private val idleTimeoutMillis: Long = DEFAULT_IDLE_TIMEOUT_MILLIS,
) {
    private var fingerprint: String? = null
    private var startedAt: Long = 0
    private var streakStart: Long = 0
    private var lastActiveAt: Long = 0
    private var accumulatedMillis: Long = 0
    private var paused: Boolean = false

    val isTracking: Boolean get() = fingerprint != null
    val isPaused: Boolean get() = paused

    fun start(bookFingerprint: String, now: Long = clock()) {
        fingerprint = bookFingerprint
        startedAt = now
        streakStart = now
        lastActiveAt = now
        accumulatedMillis = 0
        paused = false
    }

    fun onInteraction(now: Long = clock()) {
        if (fingerprint == null) return
        if (paused) {
            paused = false
            streakStart = now
        }
        lastActiveAt = now
    }

    fun tick(now: Long = clock()) {
        if (fingerprint == null || paused) return
        val idleSince = lastActiveAt + idleTimeoutMillis
        if (now >= idleSince) {
            accumulatedMillis += (idleSince - streakStart).coerceAtLeast(0)
            paused = true
        }
    }

    fun finish(now: Long = clock()): ReadingSession? {
        val book = fingerprint ?: return null
        tick(now)
        if (!paused) {
            accumulatedMillis += (now - streakStart).coerceAtLeast(0)
        }
        val durationSeconds = accumulatedMillis / 1000
        val endedAt = now
        reset()
        if (durationSeconds <= 0) return null
        return ReadingSession(
            fingerprint = book,
            startedAt = startedAt,
            endedAt = endedAt,
            durationSeconds = durationSeconds,
        )
    }

    private fun reset() {
        fingerprint = null
        startedAt = 0
        streakStart = 0
        lastActiveAt = 0
        accumulatedMillis = 0
        paused = false
    }

    companion object {
        const val DEFAULT_IDLE_TIMEOUT_MILLIS: Long = 60_000
    }
}
