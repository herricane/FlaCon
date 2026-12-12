import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import "./i18n"
import App from "./App.tsx"
import { MiniPanel } from "./mini-panel.tsx"
import { ThemeProvider } from "@/components/theme-provider.tsx"
import { inAndroid, view } from "@/lib/api"

// CSS keys the Android layout (safe areas, index.css) off this class
if (inAndroid) document.documentElement.classList.add("android")

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider>
      {view === "mini" ? <MiniPanel /> : <App />}
    </ThemeProvider>
  </StrictMode>,
)
