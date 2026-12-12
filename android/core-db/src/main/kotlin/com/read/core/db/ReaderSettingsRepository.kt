package com.read.core.db

enum class ReaderTheme {
    Day,
    Parchment,
    EyeCare,
    Night,
}

enum class PageMode {
    Scroll,
    Page,
}

data class ReaderSettings(
    val fontSize: Int = 17,
    val lineHeight: Float = 1.9f,
    val paragraphSpacing: Int = 8,
    val horizontalMargin: Int = 24,
    val theme: ReaderTheme = ReaderTheme.Parchment,
    val pageMode: PageMode = PageMode.Scroll,
)

interface ReaderSettingsRepository {
    suspend fun load(): ReaderSettings
    suspend fun save(settings: ReaderSettings)
}

class RoomReaderSettingsRepository(
    private val dao: ReaderSettingsDao,
) : ReaderSettingsRepository {
    override suspend fun load(): ReaderSettings {
        val entity = dao.find() ?: return ReaderSettings()
        return ReaderSettings(
            fontSize = entity.fontSize,
            lineHeight = entity.lineHeight,
            paragraphSpacing = entity.paragraphSpacing,
            horizontalMargin = entity.horizontalMargin,
            theme = ReaderTheme.entries.firstOrNull { it.name == entity.theme }
                ?: ReaderTheme.Parchment,
            pageMode = PageMode.entries.firstOrNull { it.name == entity.pageMode }
                ?: PageMode.Scroll,
        )
    }

    override suspend fun save(settings: ReaderSettings) {
        dao.upsert(
            ReaderSettingsEntity(
                fontSize = settings.fontSize,
                lineHeight = settings.lineHeight,
                paragraphSpacing = settings.paragraphSpacing,
                horizontalMargin = settings.horizontalMargin,
                theme = settings.theme.name,
                pageMode = settings.pageMode.name,
            ),
        )
    }
}
