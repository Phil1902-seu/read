package com.read.core.network

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class ServerAddressTest {
    @Test
    fun addsHttpSchemeAndRemovesTrailingSlash() {
        assertEquals(
            "http://192.168.1.20:8080",
            normalizeServerAddress("  192.168.1.20:8080/  "),
        )
    }

    @Test
    fun preservesReverseProxyBasePath() {
        assertEquals(
            "https://example.com/read",
            normalizeServerAddress("https://example.com/read/"),
        )
    }

    @Test
    fun rejectsBlankAddress() {
        assertThrows(IllegalArgumentException::class.java) {
            normalizeServerAddress("   ")
        }
    }

    @Test
    fun rejectsNonHttpScheme() {
        assertThrows(IllegalArgumentException::class.java) {
            normalizeServerAddress("ftp://example.com")
        }
    }
}
