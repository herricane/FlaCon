import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

// The app version lives in the workspace Cargo.toml. The Tauri build reads it from there; the
// browser preview (simulated backend) gets it here.
const cargoVersion = /^version = "(.+)"/m.exec(
  readFileSync(resolve(import.meta.dirname, "../../Cargo.toml"), "utf8"),
)?.[1]

// https://vite.dev/config/
export default defineConfig({
  plugins: [react(), tailwindcss()],
  define: { __APP_VERSION__: JSON.stringify(cargoVersion ?? "0.0.0") },
  // A local desktop app loads its bundle from disk, so one ~600KB chunk is fine
  build: { chunkSizeWarningLimit: 800 },
  // Tauri expects a fixed dev port
  server: { port: 5173, strictPort: true },
  clearScreen: false,
  resolve: {
    alias: {
      "@": resolve(import.meta.dirname, "./src"),
    },
  },
})
