package com.read.app

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.MenuBook
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Memory
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.read.app.ui.ReadingPaper
import com.read.app.ui.ReadingPaperMuted
import com.read.app.ui.ReadingPaperText

@Composable
fun ServerSetupScreen(
    state: ServerSetupUiState,
    onServerAddressChange: (String) -> Unit,
    onTokenChange: (String) -> Unit,
    onSaveAndCheck: () -> Unit,
    onOpenLibrary: () -> Unit,
) {
    Scaffold(containerColor = MaterialTheme.colorScheme.background) { contentPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(contentPadding),
        ) {
            Column(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .verticalScroll(rememberScrollState())
                    .widthIn(max = 600.dp)
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp, vertical = 20.dp),
            ) {
                BrandHeader()
                Spacer(Modifier.height(28.dp))
                ServerConfigCard(
                    state = state,
                    onServerAddressChange = onServerAddressChange,
                    onTokenChange = onTokenChange,
                    onSaveAndCheck = onSaveAndCheck,
                    onOpenLibrary = onOpenLibrary,
                )
                Spacer(Modifier.height(24.dp))
                NativeCoreCard(state)
                Spacer(Modifier.height(20.dp))
                Text(
                    text = "M2 · 远程书库与离线阅读",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.align(Alignment.CenterHorizontally),
                )
                Spacer(Modifier.height(12.dp))
            }
        }
    }
}

@Composable
private fun BrandHeader() {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Surface(
            modifier = Modifier.size(48.dp),
            shape = RoundedCornerShape(12.dp),
            color = MaterialTheme.colorScheme.surfaceVariant,
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = Icons.AutoMirrored.Filled.MenuBook,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.secondary,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Text(
            text = "R E A D",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.secondary,
        )
    }
    Spacer(Modifier.height(24.dp))
    Text(
        text = "连接你的书房",
        style = MaterialTheme.typography.headlineMedium,
        color = MaterialTheme.colorScheme.onBackground,
    )
    Spacer(Modifier.height(8.dp))
    Text(
        text = "书籍留在 NAS，阅读体验随身携带。",
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun ServerConfigCard(
    state: ServerSetupUiState,
    onServerAddressChange: (String) -> Unit,
    onTokenChange: (String) -> Unit,
    onSaveAndCheck: () -> Unit,
    onOpenLibrary: () -> Unit,
) {
    var tokenVisible by rememberSaveable { mutableStateOf(false) }
    val focusManager = LocalFocusManager.current
    val busy = state.isLoading || state.connection is ConnectionState.Checking

    Card(
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(modifier = Modifier.padding(20.dp)) {
            Text("服务器配置", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(4.dp))
            Text(
                text = "连接已部署在飞牛 NAS 上的 Read Server",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(20.dp))
            OutlinedTextField(
                value = state.serverAddress,
                onValueChange = onServerAddressChange,
                modifier = Modifier.fillMaxWidth(),
                enabled = !busy,
                singleLine = true,
                label = { Text("NAS 服务器地址") },
                placeholder = { Text("192.168.1.10:8080") },
                supportingText = { Text("支持 http/https；未填写协议时默认 http") },
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Uri,
                    imeAction = ImeAction.Next,
                ),
                shape = RoundedCornerShape(12.dp),
                colors = readTextFieldColors(),
            )
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = state.token,
                onValueChange = onTokenChange,
                modifier = Modifier.fillMaxWidth(),
                enabled = !busy,
                singleLine = true,
                label = { Text("访问令牌（可选）") },
                placeholder = { Text("对应 READ_AUTH_TOKEN") },
                supportingText = { Text("令牌仅保存在本机；健康检查不会发送令牌") },
                visualTransformation = if (tokenVisible) {
                    VisualTransformation.None
                } else {
                    PasswordVisualTransformation()
                },
                trailingIcon = {
                    IconButton(onClick = { tokenVisible = !tokenVisible }) {
                        Icon(
                            imageVector = if (tokenVisible) {
                                Icons.Filled.VisibilityOff
                            } else {
                                Icons.Filled.Visibility
                            },
                            contentDescription = if (tokenVisible) "隐藏令牌" else "显示令牌",
                        )
                    }
                },
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Password,
                    imeAction = ImeAction.Done,
                ),
                keyboardActions = KeyboardActions(
                    onDone = {
                        focusManager.clearFocus()
                        if (!busy) onSaveAndCheck()
                    },
                ),
                shape = RoundedCornerShape(12.dp),
                colors = readTextFieldColors(),
            )
            Spacer(Modifier.height(20.dp))
            Button(
                onClick = onSaveAndCheck,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(52.dp),
                enabled = !busy,
                shape = RoundedCornerShape(7.dp),
            ) {
                if (state.connection is ConnectionState.Checking) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(20.dp),
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.onPrimary,
                    )
                    Spacer(Modifier.width(10.dp))
                }
                Text(if (state.connection is ConnectionState.Checking) "正在连接" else "保存并测试连接")
            }
            ConnectionFeedback(state.connection)
            if (state.hasSavedServer || state.connection is ConnectionState.Success) {
                Spacer(Modifier.height(12.dp))
                OutlinedButton(
                    onClick = onOpenLibrary,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(50.dp),
                    shape = RoundedCornerShape(7.dp),
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Filled.MenuBook,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text("进入书库")
                }
            }
        }
    }
}

@Composable
private fun readTextFieldColors() = OutlinedTextFieldDefaults.colors(
    focusedBorderColor = MaterialTheme.colorScheme.primary,
    focusedLabelColor = MaterialTheme.colorScheme.primary,
    unfocusedBorderColor = MaterialTheme.colorScheme.outline,
    cursorColor = MaterialTheme.colorScheme.primary,
)

@Composable
private fun ConnectionFeedback(connection: ConnectionState) {
    when (connection) {
        is ConnectionState.Idle -> Unit
        is ConnectionState.Checking -> {
            Text(
                text = "正在请求 /api/v1/health",
                modifier = Modifier
                    .padding(top = 16.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        is ConnectionState.Success -> {
            Row(
                modifier = Modifier
                    .padding(top = 16.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Filled.CheckCircle,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                )
                Spacer(Modifier.width(10.dp))
                Column {
                    Text("连接成功", fontWeight = FontWeight.SemiBold)
                    Text(
                        text = "Read Server ${connection.health.version} · " +
                            if (connection.health.authRequired) "已启用访问鉴权" else "局域网开放模式",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        is ConnectionState.Failure -> {
            Row(
                modifier = Modifier
                    .padding(top = 16.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
                verticalAlignment = Alignment.Top,
            ) {
                Icon(
                    imageVector = Icons.Filled.ErrorOutline,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.error,
                )
                Spacer(Modifier.width(10.dp))
                Text(
                    text = connection.message,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun NativeCoreCard(state: ServerSetupUiState) {
    Card(
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(modifier = Modifier.padding(20.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = Icons.Filled.Memory,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.secondary,
                )
                Spacer(Modifier.width(10.dp))
                Column {
                    Text("共享核心", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "UniFFI · read-core",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Spacer(Modifier.height(20.dp))
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(topStart = 9.dp, topEnd = 9.dp),
                color = ReadingPaper,
                shadowElevation = 12.dp,
            ) {
                Column(modifier = Modifier.padding(horizontal = 35.dp, vertical = 25.dp)) {
                    Text(
                        text = "第一章  启程",
                        fontFamily = FontFamily.Serif,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 25.sp,
                        lineHeight = 34.sp,
                        color = ReadingPaperText,
                    )
                    Spacer(Modifier.height(20.dp))
                    Text(
                        text = "当我们在不同设备上打开同一本书，阅读的位置、书签与时光，都应被温柔地接续。",
                        fontFamily = FontFamily.Serif,
                        fontSize = 16.sp,
                        lineHeight = 36.sp,
                        color = ReadingPaperText,
                    )
                    Spacer(Modifier.height(13.dp))
                    Text(
                        text = "这一刻，从同一套 Rust 核心开始。",
                        fontFamily = FontFamily.Serif,
                        fontSize = 16.sp,
                        lineHeight = 36.sp,
                        color = ReadingPaperText,
                    )
                    Spacer(Modifier.height(20.dp))
                    Text(
                        text = "第 1 章 · 1%",
                        fontSize = 12.sp,
                        color = ReadingPaperMuted,
                    )
                }
            }
            Spacer(Modifier.height(16.dp))
            when {
                state.nativeFingerprint != null -> {
                    Text(
                        text = "rf1 指纹验证 · 输入 “Read M0”",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.secondary,
                    )
                    Spacer(Modifier.height(6.dp))
                    SelectionContainer {
                        Text(
                            text = state.nativeFingerprint,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp,
                            lineHeight = 19.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                state.nativeError != null -> Text(
                    text = "原生核心加载失败：${state.nativeError}",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                )
                else -> Text(
                    text = "正在验证原生核心…",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}
