package com.read.app

import com.read.core.db.ServerConfig
import com.read.core.db.ServerConfigRepository
import com.read.core.network.HealthChecker
import com.read.core.network.ServerHealth
import com.read.core.network.ServerConnectionException
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ServerSetupViewModelTest {
    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun restoresSavedConfigAndRunsNativeDemo() = runTest {
        val repository = FakeServerConfigRepository(
            ServerConfig("http://nas.local:8080", "saved-token"),
        )

        val viewModel = ServerSetupViewModel(repository, healthyServer()) { "native-ok" }

        assertEquals("http://nas.local:8080", viewModel.uiState.value.serverAddress)
        assertEquals("saved-token", viewModel.uiState.value.token)
        assertEquals("native-ok", viewModel.uiState.value.nativeFingerprint)
        assertFalse(viewModel.uiState.value.isLoading)
    }

    @Test
    fun saveAndCheckNormalizesAddressAndReportsHealth() = runTest {
        val repository = FakeServerConfigRepository()
        var checkedAddress = ""
        val checker = HealthChecker { address ->
            checkedAddress = address
            ServerHealth("ok", "0.2.2", true)
        }
        val viewModel = ServerSetupViewModel(repository, checker) { "native-ok" }
        viewModel.onServerAddressChange(" nas.local:8080/ ")
        viewModel.onTokenChange("new-token")

        viewModel.saveAndCheck()

        assertEquals(
            ServerConfig("http://nas.local:8080", "new-token"),
            repository.saved,
        )
        assertEquals("http://nas.local:8080", checkedAddress)
        assertEquals(
            ConnectionState.Success(ServerHealth("ok", "0.2.2", true)),
            viewModel.uiState.value.connection,
        )
    }

    @Test
    fun invalidAddressDoesNotSaveOrCallServer() = runTest {
        val repository = FakeServerConfigRepository()
        var called = false
        val checker = HealthChecker {
            called = true
            ServerHealth("ok", "0.2.2", false)
        }
        val viewModel = ServerSetupViewModel(repository, checker) { "native-ok" }
        viewModel.onServerAddressChange("   ")

        viewModel.saveAndCheck()

        assertNull(repository.saved)
        assertFalse(called)
        assertTrue(viewModel.uiState.value.connection is ConnectionState.Failure)
    }

    @Test
    fun validConfigIsSavedEvenWhenHealthCheckFails() = runTest {
        val repository = FakeServerConfigRepository()
        val checker = HealthChecker {
            throw ServerConnectionException("服务器返回 HTTP 502")
        }
        val viewModel = ServerSetupViewModel(repository, checker) { "native-ok" }
        viewModel.onServerAddressChange("nas.local:8080")
        viewModel.onTokenChange("token")

        viewModel.saveAndCheck()

        assertEquals(ServerConfig("http://nas.local:8080", "token"), repository.saved)
        assertEquals(
            ConnectionState.Failure("服务器返回 HTTP 502"),
            viewModel.uiState.value.connection,
        )
    }

    @Test
    fun loadFailureLeavesFormEditableAndStillRunsNativeDemo() = runTest {
        val repository = object : ServerConfigRepository {
            override suspend fun load(): ServerConfig {
                throw IOException("database unavailable")
            }

            override suspend fun save(config: ServerConfig) = Unit
        }

        val viewModel = ServerSetupViewModel(repository, healthyServer()) { "native-ok" }

        assertFalse(viewModel.uiState.value.isLoading)
        assertEquals("native-ok", viewModel.uiState.value.nativeFingerprint)
        assertEquals(
            ConnectionState.Failure("读取本机配置失败，请重新输入并保存"),
            viewModel.uiState.value.connection,
        )
    }

    @Test
    fun editingAfterSuccessfulCheckClearsStaleHealth() = runTest {
        val viewModel = ServerSetupViewModel(FakeServerConfigRepository(), healthyServer()) {
            "native-ok"
        }
        viewModel.onServerAddressChange("nas.local:8080")
        viewModel.saveAndCheck()
        assertTrue(viewModel.uiState.value.connection is ConnectionState.Success)

        viewModel.onServerAddressChange("another-nas.local:8080")

        assertEquals(ConnectionState.Idle, viewModel.uiState.value.connection)
    }

    private fun healthyServer() = HealthChecker {
        ServerHealth("ok", "0.2.2", false)
    }

    private class FakeServerConfigRepository(
        initial: ServerConfig = ServerConfig(),
    ) : ServerConfigRepository {
        private var stored = initial
        var saved: ServerConfig? = null

        override suspend fun load(): ServerConfig = stored

        override suspend fun save(config: ServerConfig) {
            saved = config
            stored = config
        }
    }
}
