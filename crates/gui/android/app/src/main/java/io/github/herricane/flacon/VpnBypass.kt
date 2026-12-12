package io.github.herricane.flacon

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.ParcelFileDescriptor
import android.util.Log
import java.net.Inet4Address
import uniffi.flacon_ffi.SocketHookListener

/**
 * Sends CDN connections around a VPN app (Clash, a game accelerator...): while a VPN is the
 * default network, each socket is bound to the network underneath it, Wi-Fi first. This is the
 * Android form of the desktop's "bind to the LAN interface", which apps cannot do here.
 *
 * Binding fails when the VPN does not allow bypassing (or in "block connections without VPN"
 * mode); the connection then goes through the VPN, as if the setting were off.
 */
class VpnBypass(context: Context) : SocketHookListener {
    private val cm = context.getSystemService(ConnectivityManager::class.java)

    /** The "Route around proxy software" setting, read when acceleration starts. */
    @Volatile
    var enabled = true

    @Volatile
    private var warned = false

    override fun bindSocket(socketFd: Int): Boolean {
        if (!enabled) return false
        val network = underlying() ?: return false
        return try {
            // The dup shares the socket, so binding it binds ours
            ParcelFileDescriptor.fromFd(socketFd).use { network.bindSocket(it.fileDescriptor) }
            true
        } catch (e: Exception) {
            if (!warned) {
                warned = true
                Log.w(TAG, "cannot route around the VPN, connecting through it: $e")
            }
            false
        }
    }

    fun vpnActive(): Boolean = capabilities(cm.activeNetwork)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true

    /** The interface connections are bound to (e.g. wlan0), or null when not bypassing. */
    fun bypassInterface(): String? =
        if (enabled) underlying()?.let { cm.getLinkProperties(it)?.interfaceName } else null

    /**
     * This phone's IPv4 address on the local network (Wi-Fi or Ethernet), for when flacon-core
     * cannot tell which interface faces the console.
     */
    fun lanAddress(): String? =
        localNetworks(WIFI_FIRST.take(2))
            .firstNotNullOfOrNull { n ->
                cm.getLinkProperties(n)?.linkAddresses?.map { it.address }?.firstOrNull { it is Inet4Address }
            }
            ?.hostAddress

    /** The network under the VPN, or null when there is no VPN. */
    private fun underlying(): Network? = if (vpnActive()) localNetworks(WIFI_FIRST).firstOrNull() else null

    /** Connected non-VPN networks of the given transports, in that order. */
    @Suppress("DEPRECATION") // allNetworks: a callback would be overkill for a per-connection lookup
    private fun localNetworks(transports: List<Int>): List<Network> {
        val nets = cm.allNetworks.mapNotNull { n -> capabilities(n)?.let { n to it } }
            .filter { (_, c) ->
                !c.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                    c.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            }
        return transports.flatMap { t -> nets.filter { (_, c) -> c.hasTransport(t) }.map { it.first } }
    }

    private fun capabilities(network: Network?): NetworkCapabilities? = network?.let { cm.getNetworkCapabilities(it) }

    private companion object {
        const val TAG = "FlaCon"
        val WIFI_FIRST = listOf(
            NetworkCapabilities.TRANSPORT_WIFI,
            NetworkCapabilities.TRANSPORT_ETHERNET,
            NetworkCapabilities.TRANSPORT_CELLULAR,
        )
    }
}
