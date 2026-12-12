package com.read.app

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.read.core.db.ServerConfig
import com.read.core.db.ServerConfigRepository
import com.read.core.network.HealthChecker
import com.read.core.network.ServerConnectionException
import com.read.core.network.ServerHealth
import com.read.core.network.normalizeServerAddress
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

sealed interface ConnectionState {
    data object Idle : ConnectionState
    data object Checking : ConnectionState
    data class Success(val health: ServerHealth) : ConnectionState
    data class Failure(val message: String) : ConnectionState
}

data class ServerSetupUiState(
    val serverAddress: String = "",
    val token: String = "",
    val isLoading: Boolean = true,
    val connection: ConnectionState = ConnectionState.Idle,
    val nativeFingerprint: String? = null,
    val nativeError: String? = null,
    val hasSavedServer: Boolean = false,
)

class ServerSetupViewModel(
    private val configRepository: ServerConfigRepository,
    private val healthChecker: HealthChecker,
    nativeFingerprint: () -> String,
) : ViewModel() {
    private val _uiState = MutableStateFlow(ServerSetupUiState())
    val uiState: StateFlow<ServerSetupUiState> = _uiState.asStateFlow()

    init {
        viewModelScope.launch {
            val nativeResult = runCatching(nativeFingerprint)
            val saved = try {
                configRepository.load()
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                null
            }
            _uiState.update {
                it.copy(
                    serverAddress = saved?.baseUrl.orEmpty(),
                    token = saved?.token.orEmpty(),
                    isLoading = false,
                    connection = if (saved == null) {
                        ConnectionState.Failure("读取本机配置失败，请重新输入并保存")
                    } else {
                        ConnectionState.Idle
                    },
                    nativeFingerprint = nativeResult.getOrNull(),
                    nativeError = nativeResult.exceptionOrNull()?.message,
                    hasSavedServer = saved?.baseUrl?.isNotBlank() == true,
                )
            }
        }
    }

    fun onServerAddressChange(value: String) {
        _uiState.update { it.copy(serverAddress = value, connection = ConnectionState.Idle) }
    }

    fun onTokenChange(value: String) {
        _uiState.update { it.copy(token = value, connection = ConnectionState.Idle) }
    }

    fun saveAndCheck() {
        if (_uiState.value.connection is ConnectionState.Checking) return

        viewModelScope.launch {
            _uiState.update { it.copy(connection = ConnectionState.Checking) }
            try {
                val address = normalizeServerAddress(_uiState.value.serverAddress)
                configRepository.save(ServerConfig(address, _uiState.value.token))
                _uiState.update { it.copy(serverAddress = address, hasSavedServer = true) }
                val health = healthChecker.check(address)
                _uiState.update {
                    it.copy(serverAddress = address, connection = ConnectionState.Success(health))
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: IllegalArgumentException) {
                showFailure(error.message ?: "服务器地址无效")
            } catch (error: ServerConnectionException) {
                showFailure(error.message ?: "服务器连接失败")
            } catch (_: IOException) {
                showFailure("无法连接服务器，请检查地址与网络后重试")
            } catch (_: Exception) {
                showFailure("连接失败，请检查服务是否正常运行")
            }
        }
    }

    private fun showFailure(message: String) {
        _uiState.update { it.copy(connection = ConnectionState.Failure(message)) }
    }
}
