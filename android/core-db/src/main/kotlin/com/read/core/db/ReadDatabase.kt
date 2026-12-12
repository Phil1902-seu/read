package com.read.core.db

import androidx.room.Database
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase

@Database(
    entities = [
        ServerConfigEntity::class,
        CachedBookEntity::class,
        ReadingProgressEntity::class,
        ReaderSettingsEntity::class,
        ReadingSessionEntity::class,
        ReplaceRuleEntity::class,
    ],
    version = 4,
    exportSchema = false,
)
abstract class ReadDatabase : RoomDatabase() {
    abstract fun serverConfigDao(): ServerConfigDao
    abstract fun cachedBookDao(): CachedBookDao
    abstract fun readingProgressDao(): ReadingProgressDao
    abstract fun readerSettingsDao(): ReaderSettingsDao
    abstract fun readingSessionDao(): ReadingSessionDao
    abstract fun replaceRuleDao(): ReplaceRuleDao

    companion object {
        val MIGRATION_1_2 = object : Migration(1, 2) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL(
                    """
                    CREATE TABLE IF NOT EXISTS `cached_books` (
                        `fingerprint` TEXT NOT NULL,
                        `title` TEXT NOT NULL,
                        `author` TEXT,
                        `format` TEXT NOT NULL,
                        `fileSize` INTEGER NOT NULL,
                        `localPath` TEXT NOT NULL,
                        `cachedAt` INTEGER NOT NULL,
                        PRIMARY KEY(`fingerprint`)
                    )
                    """.trimIndent(),
                )
            }
        }

        val MIGRATION_2_3 = object : Migration(2, 3) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL(
                    """
                    CREATE TABLE IF NOT EXISTS `reading_progress` (
                        `fingerprint` TEXT NOT NULL,
                        `chapterIndex` INTEGER NOT NULL,
                        `updatedAt` INTEGER NOT NULL,
                        PRIMARY KEY(`fingerprint`)
                    )
                    """.trimIndent(),
                )
            }
        }

        val MIGRATION_3_4 = object : Migration(3, 4) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL(
                    """
                    CREATE TABLE IF NOT EXISTS `reader_settings` (
                        `id` INTEGER NOT NULL,
                        `fontSize` INTEGER NOT NULL,
                        `lineHeight` REAL NOT NULL,
                        `paragraphSpacing` INTEGER NOT NULL,
                        `horizontalMargin` INTEGER NOT NULL,
                        `theme` TEXT NOT NULL,
                        `pageMode` TEXT NOT NULL,
                        PRIMARY KEY(`id`)
                    )
                    """.trimIndent(),
                )
                db.execSQL(
                    """
                    CREATE TABLE IF NOT EXISTS `reading_sessions` (
                        `id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL,
                        `fingerprint` TEXT NOT NULL,
                        `startedAt` INTEGER NOT NULL,
                        `endedAt` INTEGER NOT NULL,
                        `durationSeconds` INTEGER NOT NULL
                    )
                    """.trimIndent(),
                )
                db.execSQL(
                    """
                    CREATE TABLE IF NOT EXISTS `replace_rules` (
                        `id` TEXT NOT NULL,
                        `name` TEXT NOT NULL,
                        `pattern` TEXT NOT NULL,
                        `replacement` TEXT NOT NULL,
                        `isRegex` INTEGER NOT NULL,
                        `scopeFingerprint` TEXT,
                        `enabled` INTEGER NOT NULL,
                        `sortOrder` INTEGER NOT NULL,
                        `updatedAt` INTEGER NOT NULL,
                        `deletedAt` INTEGER,
                        PRIMARY KEY(`id`)
                    )
                    """.trimIndent(),
                )
            }
        }
    }
}
