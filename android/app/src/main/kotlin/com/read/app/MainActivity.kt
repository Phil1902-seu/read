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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.read.app.ui.ReadTheme
import com.read.corerust.fingerprintBytes

class MainActivity : ComponentActivity() {
    private val container get() = (application as ReadApplication).container

    private val setupViewModel by viewModels<ServerSetupViewModel> {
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

    private val libraryViewModel by viewModels<LibraryViewModel> {
        viewModelFactory {
            initializer {
                LibraryViewModel(
                    configRepository = container.serverConfigRepository,
                    libraryClient = container.libraryClient,
                    downloader = container.bookDownloader,
                    bookCache = container.bookCacheRepository,
                    downloadDir = container.downloadDir,
                )
            }
        }
    }

    private val readerViewModel by viewModels<ReaderViewModel> {
        viewModelFactory {
            initializer {
                ReaderViewModel(
                    parser = container.bookParser,
                    progressRepository = container.readingProgressRepository,
                    settingsRepository = container.readerSettingsRepository,
                    sessionRepository = container.readingSessionRepository,
                    rulesRepository = container.replaceRuleRepository,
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
                var showLibrary by rememberSaveable { mutableStateOf(false) }
                var showReader by rememberSaveable { mutableStateOf(false) }
                Surface(modifier = Modifier.fillMaxSize()) {
                    when {
                        showReader -> {
                            val readerState by readerViewModel.uiState.collectAsStateWithLifecycle()
                            ReaderScreen(
                                state = readerState,
                                onBack = {
                                    readerViewModel.finishReading()
                                    showReader = false
                                },
                                onPrevious = readerViewModel::previous,
                                onNext = readerViewModel::next,
                                onOpenChapter = readerViewModel::openChapter,
                                onShowToc = readerViewModel::showToc,
                                onDismissToc = readerViewModel::hideToc,
                                onShowSettings = readerViewModel::showSettings,
                                onHideSettings = readerViewModel::hideSettings,
                                onUpdateSettings = readerViewModel::updateSettings,
                                onToggleChrome = readerViewModel::toggleChrome,
                                onShowSearch = readerViewModel::showSearch,
                                onHideSearch = readerViewModel::hideSearch,
                                onSearchQueryChange = readerViewModel::onSearchQueryChange,
                                onSearch = readerViewModel::runSearch,
                                onOpenSearchHit = readerViewModel::openSearchHit,
                                onAddRule = readerViewModel::addRule,
                                onToggleRule = readerViewModel::setRuleEnabled,
                                onDeleteRule = readerViewModel::deleteRule,
                                onInteraction = readerViewModel::onReaderInteraction,
                                onIdleTick = readerViewModel::tickReading,
                                onStartReading = readerViewModel::startReadingSession,
                                onLeave = readerViewModel::finishReading,
                            )
                        }
                        showLibrary -> {
                            val libraryState by libraryViewModel.uiState.collectAsStateWithLifecycle()
                            LibraryScreen(
                                state = libraryState,
                                onQueryChange = libraryViewModel::onQueryChange,
                                onSearch = libraryViewModel::refresh,
                                onRefresh = libraryViewModel::refresh,
                                onDownload = libraryViewModel::download,
                                onOpenBook = { item ->
                                    val path = item.localPath
                                    if (path != null) {
                                        readerViewModel.open(
                                            fingerprint = item.book.fingerprint,
                                            fallbackTitle = item.book.title,
                                            filePath = path,
                                        )
                                        showReader = true
                                    }
                                },
                                onBack = { showLibrary = false },
                                onDismissError = libraryViewModel::dismissError,
                                onMessageShown = libraryViewModel::consumeMessage,
                            )
                        }
                        else -> {
                            val state by setupViewModel.uiState.collectAsStateWithLifecycle()
                            ServerSetupScreen(
                                state = state,
                                onServerAddressChange = setupViewModel::onServerAddressChange,
                                onTokenChange = setupViewModel::onTokenChange,
                                onSaveAndCheck = setupViewModel::saveAndCheck,
                                onOpenLibrary = {
                                    showLibrary = true
                                    libraryViewModel.refresh()
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}
