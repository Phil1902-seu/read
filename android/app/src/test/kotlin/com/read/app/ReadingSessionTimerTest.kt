package com.read.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadingSessionTimerTest {
    @Test
    fun pausesAfterSixtySecondsWithoutInteraction() {
        val timer = ReadingSessionTimer(clock = { 0L })

        timer.start("rf1:1:a", now = 0)
        timer.onInteraction(now = 20_000)
        timer.tick(now = 100_000)

        assertTrue(timer.isPaused)

        val session = timer.finish(now = 300_000)

        assertEquals("rf1:1:a", session?.fingerprint)
        assertEquals(80L, session?.durationSeconds)
        assertEquals(0L, session?.startedAt)
        assertEquals(300_000L, session?.endedAt)
    }

    @Test
    fun interactionAfterIdleResumesTheSession() {
        val timer = ReadingSessionTimer(clock = { 0L })

        timer.start("rf1:1:a", now = 0)
        timer.tick(now = 61_000)
        timer.onInteraction(now = 100_000)
        timer.tick(now = 120_000)

        assertTrue(!timer.isPaused)

        val session = timer.finish(now = 130_000)

        assertEquals(90L, session?.durationSeconds)
    }

    @Test
    fun veryShortSessionsAreDiscarded() {
        val timer = ReadingSessionTimer(clock = { 0L })

        timer.start("rf1:1:a", now = 0)
        val session = timer.finish(now = 400)

        assertNull(session)
        assertTrue(!timer.isTracking)
    }

    @Test
    fun finishingWithoutStartingReturnsNull() {
        val timer = ReadingSessionTimer(clock = { 0L })

        assertNull(timer.finish(now = 10_000))
    }
}
