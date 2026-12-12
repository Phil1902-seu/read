package com.read.core.db

import androidx.room.Database
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase

@Database(
    entities = [ServerConfigEntity::class, CachedBookEntity::class, ReadingProgressEntity::class],
    version = 3,
    exportSchema = false,
)
abstract class ReadDatabase : RoomDatabase() {
    abstract fun serverConfigDao(): ServerConfigDao
    abstract fun cachedBookDao(): CachedBookDao
    abstract fun readingProgressDao(): ReadingProgressDao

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
    }
}
