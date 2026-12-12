package io.github.herricane.flacon

import android.content.Context
import java.util.concurrent.CopyOnWriteArraySet
import uniffi.flacon_ffi.FfiStatus
import uniffi.flacon_ffi.FlaCon
import uniffi.flacon_ffi.initLogging
import uniffi.flacon_ffi.installSocketHook

/**
 * The one [FlaCon] the process uses: the WebView's plugin and the foreground service reach the
 * same session through it. Starting and stopping also starts and stops [ProxyService], which
 * keeps the process (and Wi-Fi) awake while consoles download through it.
 */
object Engine {
    private lateinit var core: FlaCon
    lateinit var bypass: VpnBypass
        private set

    /** Called when acceleration starts or stops, from the UI or the notification. */
    private val listeners = CopyOnWriteArraySet<() -> Unit>()

    @Synchronized
    fun get(context: Context): FlaCon {
        if (!::core.isInitialized) {
            val app = context.applicationContext
            // Everything the session writes (flacon.toml, the domain log, flacon.log) lives
            // here; Config::default_path() is meaningless on Android.
            val dir = app.filesDir.absolutePath
            initLogging(dir)
            bypass = VpnBypass(app)
            // First call wins: the hook then sees every CDN connection, VPN or not
            installSocketHook(bypass)
            core = FlaCon(dir)
        }
        return core
    }

    suspend fun start(context: Context): FfiStatus {
        val core = get(context)
        bypass.enabled = core.settings().bypassTun
        val status = core.start()
        ProxyService.start(context, status.host, status.port.toInt())
        changed()
        return status
    }

    suspend fun stop(context: Context) {
        get(context).stop()
        ProxyService.stop(context)
        changed()
    }

    fun addListener(listener: () -> Unit) = listeners.add(listener)

    fun removeListener(listener: () -> Unit) = listeners.remove(listener)

    private fun changed() = listeners.forEach { it() }
}
