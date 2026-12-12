package dev.sarvasva.browseragent

import android.app.Application
import dev.sarvasva.browseragent.data.LocalStore
import dev.sarvasva.browseragent.data.SecureSettings

class App : Application() {
    val store by lazy { LocalStore(this) }
    val settings by lazy { SecureSettings(this) }

    override fun onCreate() {
        super.onCreate()
        AgentService.channels(this)
    }
}
