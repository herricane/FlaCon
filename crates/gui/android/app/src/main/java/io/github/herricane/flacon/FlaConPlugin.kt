package io.github.herricane.flacon

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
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
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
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

    /**
     * Downloads an APK and hands it to the system installer (the user still confirms the install).
     * Resolves with "permission" when the phone first has to allow FlaCon to install apps.
     */
    @PluginMethod
    fun installUpdate(call: PluginCall) {
        val url = call.getString("url") ?: return call.reject("url is required", "invalid")
        if (!url.startsWith("https://")) return call.reject("only https URLs are allowed", "invalid")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
            return call.resolve(JSObject().put("status", "permission"))
        }
        scope.launch {
            try {
                val file = withContext(Dispatchers.IO) { downloadApk(url) }
                val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
                val intent = Intent(Intent.ACTION_VIEW)
                intent.setDataAndType(uri, "application/vnd.android.package-archive")
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                withContext(Dispatchers.Main) { context.startActivity(intent) }
                call.resolve(JSObject().put("status", "installer"))
            } catch (e: Exception) {
                call.reject(e.message ?: "download failed", "download")
            }
        }
    }

    private fun downloadApk(url: String): File {
        val dir = File(context.cacheDir, "update").apply { mkdirs() }
        val out = File(dir, "flacon-update.apk")
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
        }
        try {
            if (conn.responseCode != HttpURLConnection.HTTP_OK) throw IOException("HTTP ${conn.responseCode}")
            conn.inputStream.use { input -> out.outputStream().use { input.copyTo(it) } }
        } finally {
            conn.disconnect()
        }
        return out
    }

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
