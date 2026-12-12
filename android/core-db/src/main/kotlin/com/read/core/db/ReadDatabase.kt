package com.read.core.db

import androidx.room.Database
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase

@Database(
    entities = [ServerConfigEntity::class, CachedBookEntity::class],
    version = 2,
    exportSchema = false,
)
abstract class ReadDatabase : RoomDatabase() {
    abstract fun serverConfigDao(): ServerConfigDao
    abstract fun cachedBookDao(): CachedBookDao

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
    }
}
