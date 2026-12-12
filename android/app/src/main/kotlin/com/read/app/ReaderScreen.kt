package com.read.app

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.DeleteOutline
import androidx.compose.material.icons.filled.Remove
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.read.app.ui.ReadingPalette
import com.read.app.ui.readingPalette
import com.read.core.db.PageMode
import com.read.core.db.ReaderSettings
import com.read.core.db.ReaderTheme
import com.read.core.db.ReplaceRule
import com.read.corerust.ChapterSummary
import com.read.corerust.ReaderBlock
import com.read.corerust.ReaderSpan
import java.util.Locale
import kotlinx.coroutines.delay

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReaderScreen(
    state: ReaderUiState,
    onBack: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onOpenChapter: (Int) -> Unit,
    onShowToc: () -> Unit,
    onDismissToc: () -> Unit,
    onShowSettings: () -> Unit,
    onHideSettings: () -> Unit,
    onUpdateSettings: ((ReaderSettings) -> ReaderSettings) -> Unit,
    onToggleChrome: () -> Unit,
    onShowSearch: () -> Unit,
    onHideSearch: () -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onSearch: () -> Unit,
    onOpenSearchHit: (SearchHitItem) -> Unit,
    onAddRule: (RuleDraft) -> Unit,
    onToggleRule: (ReplaceRule, Boolean) -> Unit,
    onDeleteRule: (String) -> Unit,
    onInteraction: () -> Unit,
    onIdleTick: () -> Unit,
    onStartReading: () -> Unit,
    onLeave: () -> Unit,
) {
    val palette = readingPalette(state.settings.theme)

    LaunchedEffect(Unit) {
        onStartReading()
        while (true) {
            delay(5_000)
            onIdleTick()
        }
    }
    DisposableEffect(Unit) {
        onDispose { onLeave() }
    }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            AnimatedVisibility(visible = state.chromeVisible) {
                ReaderTopBar(
                    state = state,
                    onBack = onBack,
                    onShowToc = onShowToc,
                    onShowSearch = onShowSearch,
                    onShowSettings = onShowSettings,
                )
            }
        },
        bottomBar = {
            AnimatedVisibility(visible = state.chromeVisible) {
                ReaderBottomBar(state = state, onPrevious = onPrevious, onNext = onNext)
            }
        },
    ) { contentPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(contentPadding)
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            val event = awaitPointerEvent()
                            if (event.changes.any { it.pressed && !it.previousPressed }) {
                                onInteraction()
                            }
                        }
                    }
                }
                .pointerInput(Unit) {
                    detectTapGestures { onToggleChrome() }
                },
        ) {
            when {
                state.error != null -> ReaderMessage(
                    title = "无法打开这本书",
                    detail = state.error,
                )
                state.blocks.isEmpty() && !state.isLoading -> ReaderMessage(
                    title = "这一章是空白的",
                    detail = "试试切换到其他章节",
                )
                state.isPageMode && state.chapters.size > 1 -> ChapterPager(
                    state = state,
                    palette = palette,
                    onOpenChapter = onOpenChapter,
                )
                else -> ReadingPaperPage(state = state, palette = palette)
            }
            if (state.isLoading) {
                LinearProgressIndicator(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.TopCenter),
                    color = MaterialTheme.colorScheme.primary,
                )
                if (state.blocks.isEmpty()) {
                    CircularProgressIndicator(
                        modifier = Modifier
                            .align(Alignment.Center)
                            .size(28.dp),
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        }
    }

    if (state.tocVisible) {
        ModalBottomSheet(
            onDismissRequest = onDismissToc,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = MaterialTheme.colorScheme.surface,
        ) {
            TocContent(
                chapters = state.chapters,
                currentIndex = state.chapterIndex,
                onOpenChapter = onOpenChapter,
            )
        }
    }

    if (state.settingsVisible) {
        ModalBottomSheet(
            onDismissRequest = onHideSettings,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = MaterialTheme.colorScheme.surface,
        ) {
            ReaderSettingsSheet(
                state = state,
                onUpdateSettings = onUpdateSettings,
                onAddRule = onAddRule,
                onToggleRule = onToggleRule,
                onDeleteRule = onDeleteRule,
            )
        }
    }

    if (state.searchVisible) {
        ModalBottomSheet(
            onDismissRequest = onHideSearch,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = MaterialTheme.colorScheme.surface,
        ) {
            ReaderSearchSheet(
                state = state,
                onQueryChange = onSearchQueryChange,
                onSearch = onSearch,
                onOpenHit = onOpenSearchHit,
            )
        }
    }
}

@Composable
private fun ReaderTopBar(
    state: ReaderUiState,
    onBack: () -> Unit,
    onShowToc: () -> Unit,
    onShowSearch: () -> Unit,
    onShowSettings: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 4.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack) {
            Icon(
                imageVector = Icons.AutoMirrored.Filled.ArrowBack,
                contentDescription = "返回书库",
                tint = MaterialTheme.colorScheme.onBackground,
            )
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = state.title,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onBackground,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val author = state.author
            if (!author.isNullOrBlank()) {
                Text(
                    text = author,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        IconButton(onClick = onShowToc) {
            Icon(
                imageVector = Icons.AutoMirrored.Filled.List,
                contentDescription = "目录",
                tint = MaterialTheme.colorScheme.secondary,
            )
        }
        IconButton(onClick = onShowSearch) {
            Icon(
                imageVector = Icons.Filled.Search,
                contentDescription = "全文搜索",
                tint = MaterialTheme.colorScheme.secondary,
            )
        }
        IconButton(onClick = onShowSettings) {
            Icon(
                imageVector = Icons.Filled.Tune,
                contentDescription = "阅读设置",
                tint = MaterialTheme.colorScheme.secondary,
            )
        }
    }
}

@Composable
private fun ReadingPaperPage(state: ReaderUiState, palette: ReadingPalette) {
    val settings = state.settings
    Surface(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 8.dp),
        shape = RoundedCornerShape(topStart = 9.dp, topEnd = 9.dp),
        color = palette.paper,
        shadowElevation = 8.dp,
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                horizontal = settings.horizontalMargin.dp,
                vertical = 26.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (state.chapterTitle.isNotBlank()) {
                item {
                    Text(
                        text = state.chapterTitle,
                        fontFamily = FontFamily.Serif,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = (settings.fontSize + 5).sp,
                        lineHeight = ((settings.fontSize + 5) * 1.4f).sp,
                        color = palette.text,
                        modifier = Modifier.padding(bottom = 14.dp),
                    )
                }
            }
            items(state.blocks.size) { position ->
                BlockView(
                    block = state.blocks[position],
                    settings = settings,
                    palette = palette,
                )
            }
            item {
                Text(
                    text = "本章完",
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 26.dp, bottom = 10.dp),
                    textAlign = TextAlign.Center,
                    fontSize = 12.sp,
                    color = palette.muted,
                )
            }
        }
    }
}

@Composable
private fun ChapterPager(
    state: ReaderUiState,
    palette: ReadingPalette,
    onOpenChapter: (Int) -> Unit,
) {
    val pagerState = rememberPagerState(
        initialPage = state.chapterIndex,
        pageCount = { state.chapters.size },
    )

    LaunchedEffect(state.chapterIndex) {
        if (!pagerState.isScrollInProgress && pagerState.currentPage != state.chapterIndex) {
            pagerState.scrollToPage(state.chapterIndex)
        }
    }
    LaunchedEffect(pagerState.currentPage) {
        if (pagerState.currentPage != state.chapterIndex) {
            onOpenChapter(pagerState.currentPage)
        }
    }

    HorizontalPager(state = pagerState, modifier = Modifier.fillMaxSize()) { page ->
        if (page == state.chapterIndex) {
            ReadingPaperPage(state = state, palette = palette)
        } else {
            PendingChapterPage(
                title = state.chapters.getOrNull(page)?.title.orEmpty(),
                palette = palette,
            )
        }
    }
}

@Composable
private fun PendingChapterPage(title: String, palette: ReadingPalette) {
    Surface(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 8.dp),
        shape = RoundedCornerShape(topStart = 9.dp, topEnd = 9.dp),
        color = palette.paper,
        shadowElevation = 8.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier.height(60.dp))
            if (title.isNotBlank()) {
                Text(
                    text = title,
                    fontFamily = FontFamily.Serif,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 20.sp,
                    color = palette.text,
                    textAlign = TextAlign.Center,
                )
            }
            Spacer(Modifier.height(12.dp))
            Text(text = "正在翻开这一章…", fontSize = 13.sp, color = palette.muted)
        }
    }
}

@Composable
private fun BlockView(
    block: ReaderBlock,
    settings: ReaderSettings,
    palette: ReadingPalette,
) {
    val bodySize = settings.fontSize
    val bodyLineHeight = (bodySize * settings.lineHeight).sp
    val paragraphPadding = (settings.paragraphSpacing / 2).dp
    when (block) {
        is ReaderBlock.Heading -> Text(
            text = block.text,
            fontFamily = FontFamily.Serif,
            fontWeight = FontWeight.SemiBold,
            fontSize = (bodySize + if (block.level <= 1) 4 else 2).sp,
            lineHeight = ((bodySize + 4) * 1.5f).sp,
            color = palette.text,
            modifier = Modifier.padding(top = 12.dp, bottom = 6.dp),
        )
        is ReaderBlock.Paragraph -> Text(
            text = block.spans.toAnnotatedString(),
            fontFamily = FontFamily.Serif,
            fontSize = bodySize.sp,
            lineHeight = bodyLineHeight,
            color = palette.text,
            modifier = Modifier.padding(vertical = paragraphPadding),
        )
        is ReaderBlock.Image -> Surface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 10.dp),
            shape = RoundedCornerShape(6.dp),
            color = MaterialTheme.colorScheme.surfaceVariant,
        ) {
            Text(
                text = "插图 · ${block.alt ?: "未命名"}",
                modifier = Modifier.padding(20.dp),
                fontSize = 12.sp,
                color = palette.muted,
            )
        }
        ReaderBlock.Separator -> Text(
            text = "＊ ＊ ＊",
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 14.dp),
            textAlign = TextAlign.Center,
            fontSize = 14.sp,
            color = palette.muted,
        )
    }
}

private fun List<ReaderSpan>.toAnnotatedString(): AnnotatedString = buildAnnotatedString {
    forEach { span ->
        when (span) {
            is ReaderSpan.Text -> append(span.text)
            is ReaderSpan.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) {
                append(span.text)
            }
            is ReaderSpan.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                append(span.text)
            }
            is ReaderSpan.Link -> withStyle(
                SpanStyle(textDecoration = TextDecoration.Underline),
            ) {
                append(span.text)
            }
        }
    }
}

@Composable
private fun ReaderBottomBar(
    state: ReaderUiState,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
) {
    Surface(color = MaterialTheme.colorScheme.background) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onPrevious, enabled = state.canGoPrevious) {
                Icon(
                    imageVector = Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                    contentDescription = "上一章",
                    tint = if (state.canGoPrevious) {
                        MaterialTheme.colorScheme.secondary
                    } else {
                        MaterialTheme.colorScheme.outline
                    },
                )
            }
            Text(
                text = state.chapterTitle.ifBlank { "阅读中" },
                modifier = Modifier.weight(1f),
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = state.progressLabel,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            IconButton(onClick = onNext, enabled = state.canGoNext) {
                Icon(
                    imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    contentDescription = "下一章",
                    tint = if (state.canGoNext) {
                        MaterialTheme.colorScheme.secondary
                    } else {
                        MaterialTheme.colorScheme.outline
                    },
                )
            }
        }
    }
}

@Composable
private fun ReaderMessage(title: String, detail: String?) {
    Column(
        modifier = Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(96.dp))
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onBackground,
        )
        if (!detail.isNullOrBlank()) {
            Spacer(Modifier.height(8.dp))
            Text(
                text = detail,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 32.dp),
            )
        }
    }
}

@Composable
private fun TocContent(
    chapters: List<ChapterSummary>,
    currentIndex: Int,
    onOpenChapter: (Int) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            text = "目录 · ${chapters.size} 章",
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 12.dp),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        LazyColumn(
            modifier = Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(bottom = 28.dp),
        ) {
            itemsIndexed(chapters) { index, chapter ->
                val active = index == currentIndex
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onOpenChapter(index) }
                        .padding(horizontal = 24.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "${index + 1}",
                        modifier = Modifier.width(34.dp),
                        fontSize = 12.sp,
                        color = if (active) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                    )
                    Text(
                        text = chapter.title,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (active) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurface
                        },
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
private fun ReaderSettingsSheet(
    state: ReaderUiState,
    onUpdateSettings: ((ReaderSettings) -> ReaderSettings) -> Unit,
    onAddRule: (RuleDraft) -> Unit,
    onToggleRule: (ReplaceRule, Boolean) -> Unit,
    onDeleteRule: (String) -> Unit,
) {
    val settings = state.settings
    var addingRule by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding()
            .padding(horizontal = 24.dp),
    ) {
        Text(
            text = "阅读设置",
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Spacer(Modifier.height(8.dp))
        StepperRow(
            label = "字号",
            value = "${settings.fontSize}",
            onMinus = {
                onUpdateSettings { it.copy(fontSize = (it.fontSize - 1).coerceIn(13, 28)) }
            },
            onPlus = {
                onUpdateSettings { it.copy(fontSize = (it.fontSize + 1).coerceIn(13, 28)) }
            },
        )
        StepperRow(
            label = "行距",
            value = String.format(Locale.US, "%.1f", settings.lineHeight),
            onMinus = {
                onUpdateSettings {
                    it.copy(lineHeight = (it.lineHeight - 0.1f).coerceIn(1.2f, 2.6f))
                }
            },
            onPlus = {
                onUpdateSettings {
                    it.copy(lineHeight = (it.lineHeight + 0.1f).coerceIn(1.2f, 2.6f))
                }
            },
        )
        StepperRow(
            label = "段距",
            value = "${settings.paragraphSpacing}",
            onMinus = {
                onUpdateSettings {
                    it.copy(paragraphSpacing = (it.paragraphSpacing - 2).coerceIn(0, 24))
                }
            },
            onPlus = {
                onUpdateSettings {
                    it.copy(paragraphSpacing = (it.paragraphSpacing + 2).coerceIn(0, 24))
                }
            },
        )
        StepperRow(
            label = "页边距",
            value = "${settings.horizontalMargin}",
            onMinus = {
                onUpdateSettings {
                    it.copy(horizontalMargin = (it.horizontalMargin - 2).coerceIn(12, 48))
                }
            },
            onPlus = {
                onUpdateSettings {
                    it.copy(horizontalMargin = (it.horizontalMargin + 2).coerceIn(12, 48))
                }
            },
        )

        Spacer(Modifier.height(10.dp))
        Text(
            text = "纸张主题",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ReaderTheme.entries.forEach { theme ->
                FilterChip(
                    selected = settings.theme == theme,
                    onClick = { onUpdateSettings { it.copy(theme = theme) } },
                    label = { Text(theme.label()) },
                )
            }
        }

        Spacer(Modifier.height(10.dp))
        Text(
            text = "翻页方式",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PageMode.entries.forEach { mode ->
                FilterChip(
                    selected = settings.pageMode == mode,
                    onClick = { onUpdateSettings { it.copy(pageMode = mode) } },
                    label = { Text(mode.label()) },
                )
            }
        }

        HorizontalDivider(modifier = Modifier.padding(vertical = 14.dp))

        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "正文净化",
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = "清理广告、网址等正文杂讯",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            TextButton(onClick = { addingRule = true }) {
                Icon(
                    imageVector = Icons.Filled.Add,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(4.dp))
                Text("新增规则")
            }
        }

        if (state.rules.isEmpty()) {
            Text(
                text = "暂无规则。新增后会立即应用到当前章节。",
                modifier = Modifier.padding(vertical = 8.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            state.rules.forEach { rule ->
                RuleRow(
                    rule = rule,
                    onToggle = { enabled -> onToggleRule(rule, enabled) },
                    onDelete = { onDeleteRule(rule.id) },
                )
            }
        }

        Spacer(Modifier.height(14.dp))
        Text(
            text = "累计阅读：${state.readTimeLabel}",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(28.dp))
    }

    if (addingRule) {
        AddRuleDialog(
            onDismiss = { addingRule = false },
            onConfirm = { draft ->
                addingRule = false
                onAddRule(draft)
            },
        )
    }
}

@Composable
private fun StepperRow(
    label: String,
    value: String,
    onMinus: () -> Unit,
    onPlus: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
        )
        IconButton(onClick = onMinus) {
            Icon(
                imageVector = Icons.Filled.Remove,
                contentDescription = "减小$label",
                tint = MaterialTheme.colorScheme.secondary,
            )
        }
        Text(
            text = value,
            modifier = Modifier.widthIn(min = 44.dp),
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
        )
        IconButton(onClick = onPlus) {
            Icon(
                imageVector = Icons.Filled.Add,
                contentDescription = "增大$label",
                tint = MaterialTheme.colorScheme.secondary,
            )
        }
    }
}

@Composable
private fun RuleRow(
    rule: ReplaceRule,
    onToggle: (Boolean) -> Unit,
    onDelete: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = rule.name,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = (if (rule.isRegex) "正则 · " else "") + rule.pattern,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Switch(checked = rule.enabled, onCheckedChange = onToggle)
        IconButton(onClick = onDelete) {
            Icon(
                imageVector = Icons.Filled.DeleteOutline,
                contentDescription = "删除规则",
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun AddRuleDialog(
    onDismiss: () -> Unit,
    onConfirm: (RuleDraft) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    var pattern by remember { mutableStateOf("") }
    var replacement by remember { mutableStateOf("") }
    var isRegex by remember { mutableStateOf(false) }
    var bookOnly by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = MaterialTheme.colorScheme.surface,
        title = { Text("新增净化规则") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("名称（可选）") },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = pattern,
                    onValueChange = { pattern = it },
                    label = { Text("查找内容") },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = replacement,
                    onValueChange = { replacement = it },
                    label = { Text("替换为（可留空）") },
                    singleLine = true,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(checked = isRegex, onCheckedChange = { isRegex = it })
                    Spacer(Modifier.width(8.dp))
                    Text("使用正则表达式")
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(checked = bookOnly, onCheckedChange = { bookOnly = it })
                    Spacer(Modifier.width(8.dp))
                    Text("仅当前书籍")
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onConfirm(
                        RuleDraft(
                            name = name,
                            pattern = pattern,
                            replacement = replacement,
                            isRegex = isRegex,
                            bookOnly = bookOnly,
                        ),
                    )
                },
                enabled = pattern.isNotBlank(),
            ) {
                Text("保存")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("取消") }
        },
    )
}

@Composable
private fun ReaderSearchSheet(
    state: ReaderUiState,
    onQueryChange: (String) -> Unit,
    onSearch: () -> Unit,
    onOpenHit: (SearchHitItem) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 24.dp),
    ) {
        Text(
            text = "全文搜索",
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        OutlinedTextField(
            value = state.searchQuery,
            onValueChange = onQueryChange,
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 10.dp),
            singleLine = true,
            placeholder = { Text("搜索整本书") },
            leadingIcon = {
                Icon(
                    imageVector = Icons.Filled.Search,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { onSearch() }),
            shape = RoundedCornerShape(12.dp),
        )
        when {
            state.isSearching -> Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(84.dp),
                contentAlignment = Alignment.Center,
            ) {
                CircularProgressIndicator(
                    modifier = Modifier.size(24.dp),
                    strokeWidth = 2.dp,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            state.searchError != null -> Text(
                text = state.searchError.orEmpty(),
                modifier = Modifier.padding(vertical = 16.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
            )
            state.searchHits.isEmpty() && state.searchQuery.isNotBlank() -> Text(
                text = "没有找到匹配内容",
                modifier = Modifier.padding(vertical = 16.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            else -> LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 420.dp),
                contentPadding = PaddingValues(vertical = 8.dp),
            ) {
                items(state.searchHits) { hit ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onOpenHit(hit) }
                            .padding(vertical = 10.dp),
                    ) {
                        Text(
                            text = hit.title.ifBlank { "第 ${hit.chapterIndex + 1} 章" },
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = hit.snippet,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.4f))
                }
            }
        }
        Spacer(Modifier.height(24.dp))
    }
}

private fun ReaderTheme.label(): String = when (this) {
    ReaderTheme.Day -> "日间"
    ReaderTheme.Parchment -> "羊皮纸"
    ReaderTheme.EyeCare -> "护眼"
    ReaderTheme.Night -> "夜间"
}

private fun PageMode.label(): String = when (this) {
    PageMode.Scroll -> "上下滚动"
    PageMode.Page -> "左右翻页"
}
