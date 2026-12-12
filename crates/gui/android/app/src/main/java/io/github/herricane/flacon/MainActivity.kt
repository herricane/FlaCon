package io.github.herricane.flacon

import android.os.Bundle
import com.getcapacitor.BridgeActivity

/**
 * The shared React UI in a WebView. Acceleration lives in [ProxyService], so closing this
 * (or the system reclaiming it) does not stop it.
 */
class MainActivity : BridgeActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        registerPlugin(FlaConPlugin::class.java)
        super.onCreate(savedInstanceState)
    }
}
