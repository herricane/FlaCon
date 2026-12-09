import { resolve } from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

// https://vite.dev/config/
export default defineConfig({
  plugins: [react(), tailwindcss()],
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
