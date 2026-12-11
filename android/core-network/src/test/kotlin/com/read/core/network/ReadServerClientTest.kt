package com.read.core.network

import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class ReadServerClientTest {
    private val server = MockWebServer()

    @After
    fun tearDown() {
        server.shutdown()
    }

    @Test
    fun healthRequestsWellKnownEndpointWithoutCredentials() = runTest {
        server.enqueue(
            MockResponse()
                .setResponseCode(200)
                .setHeader("Content-Type", "application/json")
                .setBody("""{"status":"ok","version":"0.2.2","auth_required":true}"""),
        )

        val health = ReadServerClient().check(server.url("/").toString())

        assertEquals(ServerHealth("ok", "0.2.2", true), health)
        val request = server.takeRequest()
        assertEquals("GET", request.method)
        assertEquals("/api/v1/health", request.path)
        assertNull(request.getHeader("Authorization"))
    }

    @Test
    fun healthRejectsHttpErrors() {
        server.enqueue(MockResponse().setResponseCode(502).setBody("Bad Gateway"))

        assertThrows(ServerConnectionException::class.java) {
            kotlinx.coroutines.runBlocking {
                ReadServerClient().check(server.url("/").toString())
            }
        }
    }
}
