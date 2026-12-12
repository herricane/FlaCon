# FlaCon desktop and Android app

Tauri 2 + React + shadcn/ui, with one React UI for both the desktop app and the Android app. On the
desktop the Rust side (`src-tauri`) runs a `flacon_core::session::Session` and shares `flacon.toml`
with the CLI; on Android, `android/` is a Capacitor shell around the same `dist`, and its plugin
talks to `crates/ffi` (uniffi) instead. The design is in
[docs/design/DESIGN.md](../../docs/design/DESIGN.md).

## Develop

Needs Node.js, pnpm and Rust 1.92+.

```sh
pnpm install
pnpm tauri dev                       # the app, with hot reload
pnpm dev                             # UI only, in a browser, with a simulated backend
pnpm tauri build --debug --no-bundle # a debug build of the app without installers
```

`pnpm typecheck` and `pnpm lint` check the frontend. `pnpm dev` takes `?platform=windows` (or `linux`, `mac`) to preview another OS's window layout.

On Linux, building needs WebKitGTK and friends; on Ubuntu / Debian:

```sh
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

## Android

```sh
../../scripts/android.sh            # debug APK: android/app/build/outputs/apk/debug/app-debug.apk
../../scripts/android.sh release    # unsigned release APK
```

The script cross-compiles `crates/ffi` for `arm64-v8a`, `armeabi-v7a` and `x86_64` into
`android/app/src/main/jniLibs`, generates the Kotlin bindings from the host build (the release
profile strips their metadata), builds the UI, and runs Gradle. Install the APK on a phone with
`adb install -r`, or copy it over and allow installing from unknown sources. A debug APK is signed
with the debug key, so no signing key is needed.

Building needs JDK 21, the Android SDK with NDK 28 (`sdkmanager` or Android Studio), `cargo-ndk`
and the Rust targets:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
```

Maven needs the proxy when it isn't reachable: `./gradlew assembleDebug -Dhttp.proxyHost=127.0.0.1 -Dhttp.proxyPort=7897`.

How it fits together (`android/app/src/main/java/io/github/herricane/flacon`):

- `MainActivity` is Capacitor's `BridgeActivity` with `FlaConPlugin` registered.
- `FlaConPlugin` offers the same commands as the Tauri backend, with the same JSON shapes and
  `CmdError` codes, so `src/lib/api.ts` only swaps the transport.
- `Engine` owns the one `FlaCon` (from `crates/ffi`) and installs `VpnBypass`.
- `ProxyService` is a foreground service: it holds a partial wake lock and a high-performance Wi-Fi
  lock so a long download survives the screen turning off, and its notification stops acceleration.
  Closing the app does not stop it.
- `VpnBypass` implements `netenv::install_socket_hook`: while a VPN is the default network, each
  CDN connection is bound to the Wi-Fi/ Ethernet network under it. The desktop's interface binding
  (`SO_BINDTODEVICE`) needs root on Android, so the hook replaces it there. If the proxy app
  forbids bypassing, connections go through the VPN as they would on the desktop.

The UI knows it is on Android (`inAndroid` in `src/lib/api.ts`): no tray, window sizing, autostart,
Dock or in-place updates; the status bar and gesture bar are padded with the safe-area variables
Capacitor's SystemBars writes.

## Installers

```sh
pnpm tauri build --bundles dmg                                    # macOS (this machine's architecture)
pnpm tauri build --target universal-apple-darwin --bundles dmg    # macOS universal, as released
pnpm tauri build --bundles nsis                                   # Windows .exe installer
pnpm tauri build --bundles deb                                    # Ubuntu / Debian
```

The release workflow (`.github/workflows/release.yml`) builds all three on a `v*` tag. There is no `.msi`: WiX needs a purely numeric version, and pre-release versions end in `-alpha.N`.

Bundling also produces the in-app updater's packages, signed with the project's updater key, so it needs that key:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/flacon.key)" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
```

Without the key, turn the updater packages off for that build: `pnpm tauri build --bundles dmg -c '{"bundle":{"createUpdaterArtifacts":false}}'`.

## Updates

The macOS and Windows apps update themselves (`tauri-plugin-updater`). They read `https://flacon.top/update/latest.json`, which the website workflow writes from the latest release, and verify each package against the public key in `tauri.conf.json`. The private key is the `TAURI_SIGNING_PRIVATE_KEY` repository secret; if it is lost, installed apps can no longer verify new versions. The Ubuntu `.deb` can't update itself, so on Linux the app reads the same manifest and opens the website. `pnpm dev` with `?update=1` previews the footer's update button.

## Icons

`src-tauri/icons` is generated from `app-icon.png` (1024×1024) with `pnpm tauri icon`; delete the `android` and `ios` folders it also creates. The icon was drawn in a local mockup (aurora ring + lightning bolt on a dark tile, macOS icon grid).
