import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import "./i18n"
import App from "./App.tsx"
import { MiniPanel } from "./mini-panel.tsx"
import { ThemeProvider } from "@/components/theme-provider.tsx"
import { view } from "@/lib/api"

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider>
      {view === "mini" ? <MiniPanel /> : <App />}
    </ThemeProvider>
  </StrictMode>,
)
