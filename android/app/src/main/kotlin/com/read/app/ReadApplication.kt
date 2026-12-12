package com.read.app

import android.app.Application
import androidx.room.Room
import com.read.core.db.BookCacheRepository
import com.read.core.db.ReadDatabase
import com.read.core.db.RoomBookCacheRepository
import com.read.core.db.RoomReadingProgressRepository
import com.read.core.db.ReadingProgressRepository
import com.read.core.db.RoomServerConfigRepository
import com.read.core.db.ServerConfigRepository
import com.read.core.network.BookDownloader
import com.read.core.network.HealthChecker
import com.read.core.network.LibraryClient
import com.read.core.network.ReadServerClient
import java.io.File

class ReadApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
    }
}

class AppContainer(context: android.content.Context) {
    private val serverClient = ReadServerClient()

    private val database = Room.databaseBuilder(context, ReadDatabase::class.java, "read.db")
        .addMigrations(ReadDatabase.MIGRATION_1_2, ReadDatabase.MIGRATION_2_3)
        .build()

    val serverConfigRepository: ServerConfigRepository = RoomServerConfigRepository(
        database.serverConfigDao(),
    )
    val bookCacheRepository: BookCacheRepository = RoomBookCacheRepository(
        database.cachedBookDao(),
    )
    val readingProgressRepository: ReadingProgressRepository = RoomReadingProgressRepository(
        database.readingProgressDao(),
    )
    val bookParser: BookParser = RustBookParser()
    val healthChecker: HealthChecker = serverClient
    val libraryClient: LibraryClient = serverClient
    val bookDownloader: BookDownloader = serverClient
    val downloadDir: File = File(context.filesDir, "books")
}
