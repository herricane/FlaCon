// The small panel the menu bar / tray icon opens: start/stop with the live speed, and the address
// to enter on the console (no copy button: it is typed on the console by hand). Everything else is
// in the main window ("Open FlaCon").
//
// It is a second window running this same frontend (see view in lib/api.ts). The backend hides it
// when it loses focus and says "panel-shown" when it opens, so it refreshes then and only polls
// while open.

import { getCurrentWindow } from "@tauri-apps/api/window"
import { AppWindowIcon, LogOutIcon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { PowerRing, type RingState } from "@/components/power-ring"
import { useTheme } from "@/components/theme-provider"
import { Button } from "@/components/ui/button"
import { applyStoredLanguage } from "@/i18n"
import { api, inTauri, onBackend, view, type Settings, type Status } from "@/lib/api"
import { errorMessage } from "@/lib/errors"
import { toMBps } from "@/lib/format"
import { platform } from "@/lib/platform"

/** The speed is sampled once a second. */
const POLL_MS = 1000

// macOS gives the panel a translucent material (tray.rs); the page must not paint over it. Only in
// the panel window: main.tsx imports this module in the main window too, which is opaque.
if (view === "mini" && platform === "mac" && inTauri) document.documentElement.classList.add("translucent")

export function MiniPanel() {
  const { t } = useTranslation()
  const { setTheme } = useTheme()
  const [settings, setSettings] = React.useState<Settings | null>(null)
  const [status, setStatus] = React.useState<Status | null>(null)
  const [idleHost, setIdleHost] = React.useState<string | null>(null)
  const [starting, setStarting] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const [open, setOpen] = React.useState(!inTauri)

  const refresh = React.useCallback(() => {
    void api.settings().then(setSettings).catch(() => {})
    void api.status().then(setStatus).catch(() => {})
    void api.consoleHost().then(setIdleHost).catch(() => {})
  }, [])

  React.useEffect(() => {
    refresh()
    const unShown = onBackend("panel-shown", () => {
      setOpen(true)
      setError(null)
      // Nothing should look selected when the panel opens
      ;(document.activeElement as HTMLElement | null)?.blur()
      refresh()
      // The main window may have changed these since the panel last opened
      applyStoredLanguage()
      try {
        const theme = localStorage.getItem("flacon-theme")
        if (theme === "light" || theme === "dark" || theme === "system") setTheme(theme)
      } catch {
        // Storage unavailable: keep the current theme
      }
    })
    const unStatus = onBackend("status-changed", refresh)
    let unFocus = () => {}
    if (inTauri) {
      const un = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (!focused) setOpen(false)
      })
      unFocus = () => void un.then((f) => f())
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && inTauri) void getCurrentWindow().hide()
    }
    window.addEventListener("keydown", onKey)
    return () => {
      unShown()
      unStatus()
      unFocus()
      window.removeEventListener("keydown", onKey)
    }
  }, [refresh, setTheme])

  const running = status?.running ?? false
  React.useEffect(() => {
    if (!running || !open) return
    const id = window.setInterval(() => {
      void api.status().then(setStatus).catch(() => {})
    }, POLL_MS)
    return () => window.clearInterval(id)
  }, [running, open])

  const port = running ? (status?.port ?? settings?.port ?? 8080) : (settings?.port ?? 8080)
  const host = running ? (status?.host ?? idleHost) : idleHost

  const toggle = async () => {
    setError(null)
    if (running) {
      setStatus((s) => s && { ...s, running: false, snapshot: null })
      await api.stop().catch(() => {})
      return
    }
    if (starting) return
    setStarting(true)
    try {
      setStatus(await api.start())
    } catch (e) {
      setError(errorMessage(t, e, port))
    } finally {
      setStarting(false)
    }
  }

  const snapshot = status?.snapshot ?? null
  const ringState: RingState = !running ? (starting ? "probing" : "off") : snapshot?.probing ? "probing" : "on"
  const mbps = toMBps(snapshot?.down_rate ?? 0)
  const statusLine =
    ringState === "off" ? t("status.off") : ringState === "on" ? (mbps > 0.05 ? t("status.active") : t("status.idle")) : ""

  return (
    <div className="flex h-svh flex-col px-4 pt-3 pb-2.5">
      <header className="flex h-5 items-center justify-between">
        <span className="text-[13px] font-semibold tracking-wide">FlaCon</span>
        {settings && <span className="text-[11.5px] text-faint">{t(`platform.${settings.platform}`)}</span>}
      </header>

      <div className="grid place-items-center pt-2">
        <PowerRing compact state={ringState} mbps={mbps} onToggle={toggle} />
      </div>
      <p className="mt-1.5 min-h-8 px-2 text-center text-xs leading-4 text-muted-foreground" aria-live="polite">
        {error ? <span className="text-destructive">{error}</span> : statusLine}
      </p>

      {/* What to type on the console */}
      <section className="mt-1 grid grid-cols-[1fr_auto] gap-x-4 rounded-xl border bg-card/70 px-3.5 py-2">
        <span className="text-[11px] text-faint">{t("setup.server")}</span>
        <span className="text-[11px] text-faint">{t("setup.port")}</span>
        <strong className="truncate font-mono text-[15px] font-semibold" data-selectable>
          {host ?? "—"}
        </strong>
        <strong className="font-mono text-[15px] font-semibold" data-selectable>
          {port}
        </strong>
      </section>

      <footer className="mt-auto flex items-center justify-between pt-2">
        <Button variant="ghost" size="sm" className="-ml-2 gap-1.5 text-muted-foreground" onClick={() => void api.openMain()}>
          <AppWindowIcon />
          {t("tray.open")}
        </Button>
        <Button variant="ghost" size="sm" className="-mr-2 gap-1.5 text-muted-foreground" onClick={() => void api.quitApp()}>
          {/* Not the power symbol: that one starts acceleration in the ring above */}
          <LogOutIcon />
          {t("tray.quitShort")}
        </Button>
      </footer>
    </div>
  )
}
