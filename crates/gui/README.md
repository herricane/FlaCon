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

`pnpm typecheck` and `pnpm lint` check the frontend.

The icons in `src-tauri/icons` are Tauri's placeholders until FlaCon has its own.
