# FlaCon desktop app

Tauri 2 + React + shadcn/ui. The Rust side (`src-tauri`) runs a `flacon_core::session::Session` and shares `flacon.toml` with the CLI. The design is in [docs/design/DESIGN.md](../../docs/design/DESIGN.md).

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
