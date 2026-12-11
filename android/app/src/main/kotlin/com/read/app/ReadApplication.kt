package com.read.app

import android.app.Application
import androidx.room.Room
import com.read.core.db.ReadDatabase
import com.read.core.db.RoomServerConfigRepository
import com.read.core.db.ServerConfigRepository
import com.read.core.network.HealthChecker
import com.read.core.network.ReadServerClient

class ReadApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
    }
}

class AppContainer(context: android.content.Context) {
    private val database = Room.databaseBuilder(context, ReadDatabase::class.java, "read.db").build()

    val serverConfigRepository: ServerConfigRepository = RoomServerConfigRepository(
        database.serverConfigDao(),
    )
    val healthChecker: HealthChecker = ReadServerClient()
}
