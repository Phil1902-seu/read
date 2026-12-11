package com.read.app

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.read.app.ui.ReadTheme
import com.read.corerust.fingerprintBytes

class MainActivity : ComponentActivity() {
    private val viewModel by viewModels<ServerSetupViewModel> {
        val container = (application as ReadApplication).container
        viewModelFactory {
            initializer {
                ServerSetupViewModel(
                    configRepository = container.serverConfigRepository,
                    healthChecker = container.healthChecker,
                    nativeFingerprint = { fingerprintBytes("Read M0".encodeToByteArray()) },
                )
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.rgb(14, 25, 43)),
            navigationBarStyle = SystemBarStyle.dark(Color.rgb(14, 25, 43)),
        )
        setContent {
            ReadTheme {
                val state by viewModel.uiState.collectAsStateWithLifecycle()
                Surface(modifier = Modifier.fillMaxSize()) {
                    ServerSetupScreen(
                        state = state,
                        onServerAddressChange = viewModel::onServerAddressChange,
                        onTokenChange = viewModel::onTokenChange,
                        onSaveAndCheck = viewModel::saveAndCheck,
                    )
                }
            }
        }
    }
}
