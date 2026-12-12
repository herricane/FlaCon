// The Android app: this same React UI in a WebView (Capacitor), talking to flacon-core through a
// native plugin (android/app/src/main/java/io/github/herricane/flacon). Build it with
// `pnpm android:build` (see README).

import type { CapacitorConfig } from "@capacitor/cli"

const config: CapacitorConfig = {
  appId: "io.github.herricane.flacon",
  appName: "FlaCon",
  webDir: "dist",
  android: {
    // The proxy and every CDN connection are native; the WebView only loads the bundled UI
    allowMixedContent: false,
  },
}

export default config
