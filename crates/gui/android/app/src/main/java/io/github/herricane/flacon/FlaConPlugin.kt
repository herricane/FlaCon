package io.github.herricane.flacon

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import com.getcapacitor.JSArray
import com.getcapacitor.JSObject
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin
import com.getcapacitor.annotation.Permission
import com.getcapacitor.annotation.PermissionCallback
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.flacon_ffi.FfiException
import uniffi.flacon_ffi.FfiSettings
import uniffi.flacon_ffi.FfiStatus
import uniffi.flacon_ffi.FlaCon
import uniffi.flacon_ffi.SessionSnapshot

/**
 * The bridge the React UI uses on Android: the same commands the desktop app's Tauri backend
 * offers, so `src/lib/api.ts` only needs a different transport.
 *
 * Results have the JSON shape the desktop commands return (src/lib/api.ts); failures reject with
 * the desktop's `CmdError` code, and the detail as the error data.
 */
@CapacitorPlugin(
    name = "FlaCon",
    permissions = [
        // Android 13+: the foreground-service notification cannot appear without it
        Permission(alias = "notifications", strings = [Manifest.permission.POST_NOTIFICATIONS]),
    ],
)
class FlaConPlugin : Plugin() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Acceleration started or stopped (also from the notification): the UI's onBackend hears it. */
    private val onSessionChanged = { notifyListeners("status-changed", JSObject()) }

    override fun load() {
        Engine.addListener(onSessionChanged)
    }

    override fun handleOnDestroy() {
        Engine.removeListener(onSessionChanged)
        scope.cancel()
    }

    private val core: FlaCon get() = Engine.get(context)

    /** Runs [block] off the main thread; resolves with its result (none for null) or rejects. */
    private fun PluginCall.answer(block: suspend () -> JSObject?) {
        scope.launch {
            try {
                block()?.let { resolve(it) } ?: resolve()
            } catch (e: Exception) {
                reject(e.detail(), e.code())
            }
        }
    }

    @PluginMethod
    fun settings(call: PluginCall) = call.answer { core.settings().toJs() }

    @PluginMethod
    fun setPlatform(call: PluginCall) {
        val platform = call.getString("platform") ?: return call.reject("platform is required", "invalid")
        call.answer { core.setPlatform(platform); null }
    }

    @PluginMethod
    fun setPort(call: PluginCall) {
        val port = call.getInt("port") ?: return call.reject("port is required", "invalid")
        if (port !in 1..65535) return call.reject("invalid port: $port", "invalid")
        call.answer { core.setPort(port.toUShort()); null }
    }

    @PluginMethod
    fun setBypassTun(call: PluginCall) {
        val on = call.getBoolean("on") ?: return call.reject("on is required", "invalid")
        call.answer { core.setBypassTun(on); null }
    }

    @PluginMethod
    fun consoleHost(call: PluginCall) = call.answer {
        JSObject().put("host", orNull(core.consoleHost() ?: Engine.bypass.lanAddress()))
    }

    @PluginMethod
    fun version(call: PluginCall) = call.resolve(JSObject().put("version", core.version()))

    @PluginMethod
    fun status(call: PluginCall) = call.answer { core.status().toJs() }

    @PluginMethod
    fun start(call: PluginCall) {
        val granted = Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
        if (granted) {
            call.answer { Engine.start(context).toJs() }
        } else {
            requestPermissionForAlias("notifications", call, "startAfterPermission")
        }
    }

    /** Refused is not fatal: the proxy still runs, its service just shows no notification. */
    @PermissionCallback
    private fun startAfterPermission(call: PluginCall) = call.answer { Engine.start(context).toJs() }

    @PluginMethod
    fun stop(call: PluginCall) = call.answer { Engine.stop(context); null }

    /** Stops acceleration and closes the app (the desktop's "Quit"). */
    @PluginMethod
    fun quit(call: PluginCall) = call.answer {
        Engine.stop(context)
        activity?.runOnUiThread { activity?.finishAndRemoveTask() }
        null
    }
}

/** JSONObject drops null values; the UI expects `null`, as from the desktop. */
private fun orNull(value: Any?): Any = value ?: JSONObject.NULL

private fun FfiSettings.toJs() = JSObject()
    .put("platform", platform)
    .put("port", port.toInt())
    .put("bypassTun", bypassTun)

private fun FfiStatus.toJs() = JSObject()
    .put("running", running)
    .put("host", orNull(host ?: Engine.bypass.lanAddress().takeIf { running }))
    .put("port", port.toInt())
    .put("tunDetected", vpnDetected || (running && Engine.bypass.vpnActive()))
    .put("bypassInterface", orNull(Engine.bypass.bypassInterface().takeIf { running }))
    .put("snapshot", orNull(snapshot?.toJs()))

private fun SessionSnapshot.toJs() = JSObject()
    .put("probing", probing)
    .put("down_rate", downRate)
    .put("peak_rate", peakRate)
    .put("bytes_down", bytesDown.toLong())
    .put("connections_active", connectionsActive.toLong())
    .put(
        "groups",
        JSArray(
            groups.map { g ->
                JSObject().put("id", g.id).put("primary", orNull(g.primary)).put("latency_ms", orNull(g.latencyMs))
            },
        ),
    )

/** The desktop's `CmdError.code`, so the UI's existing messages work unchanged. */
private fun Throwable.code(): String = when (this) {
    is FfiException.PortInUse -> "port_in_use"
    is FfiException.ListenFailed -> "listen_failed"
    is FfiException.Running -> "running"
    is FfiException.Invalid -> "invalid"
    is FfiException.Config -> "config"
    else -> "other"
}

private fun Throwable.detail(): String = when (this) {
    is FfiException.PortInUse -> port.toString()
    is FfiException.ListenFailed -> detail
    is FfiException.Invalid -> detail
    is FfiException.Config -> detail
    is FfiException.Other -> detail
    else -> message ?: javaClass.simpleName
}
