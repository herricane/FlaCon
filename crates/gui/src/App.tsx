import { Settings2Icon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { ConsoleSetup } from "@/components/console-setup"
import { Details } from "@/components/details"
import { AllPlatformsIcon, PlayStationIcon, SwitchIcon } from "@/components/platform-icons"
import { PowerRing, type RingState } from "@/components/power-ring"
import { Segmented } from "@/components/segmented"
import { SettingsSheet } from "@/components/settings-sheet"
import { Button } from "@/components/ui/button"
import { api, isCmdError, type Platform, type Settings, type Status } from "@/lib/api"
import { toMBps } from "@/lib/format"

/** How often the UI refreshes while accelerating. */
const POLL_MS = 500

export function App() {
  const { t } = useTranslation()
  const [settings, setSettings] = React.useState<Settings | null>(null)
  const [status, setStatus] = React.useState<Status | null>(null)
  const [idleHost, setIdleHost] = React.useState<string | null>(null)
  const [starting, setStarting] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const [hint, setHint] = React.useState<string | null>(null)
  const [settingsOpen, setSettingsOpen] = React.useState(false)
  const hintTimer = React.useRef<number>(undefined)

  const running = status?.running ?? false
  const locked = running || starting

  React.useEffect(() => {
    void api.settings().then(setSettings).catch(showError)
    void api.status().then(setStatus).catch(showError)
    void api.consoleHost().then(setIdleHost).catch(() => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  React.useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => {
      void api.status().then(setStatus).catch(() => {})
    }, POLL_MS)
    return () => window.clearInterval(id)
  }, [running])

  function showError(e: unknown) {
    const port = settings?.port ?? status?.port ?? 0
    if (isCmdError(e)) {
      setError(
        e.code === "port_in_use" || e.code === "listen_failed"
          ? t(`errors.${e.code}`, { port })
          : t("errors.other", { detail: e.detail }),
      )
    } else {
      setError(t("errors.other", { detail: String(e) }))
    }
  }

  const toggle = async () => {
    setError(null)
    if (running) {
      // Stats reset as soon as acceleration stops
      setStatus((s) => s && { ...s, running: false, snapshot: null, tunDetected: false, bypassInterface: null })
      await api.stop().catch(showError)
      void api.consoleHost().then(setIdleHost).catch(() => {})
      return
    }
    if (starting) return
    setStarting(true)
    try {
      setStatus(await api.start())
    } catch (e) {
      showError(e)
    } finally {
      setStarting(false)
    }
  }

  const changePlatform = async (platform: Platform) => {
    if (!settings || locked) return
    try {
      await api.setPlatform(platform)
      setSettings({ ...settings, platform })
      // A different platform starts from zero
      setStatus((s) => s && { ...s, snapshot: null })
    } catch (e) {
      showError(e)
    }
  }

  const blockedPlatformClick = () => {
    setHint(t("lockHint"))
    window.clearTimeout(hintTimer.current)
    hintTimer.current = window.setTimeout(() => setHint(null), 2400)
  }

  const snapshot = status?.snapshot ?? null
  const ringState: RingState = !running ? (starting ? "probing" : "off") : snapshot?.probing ? "probing" : "on"
  const mbps = toMBps(snapshot?.down_rate ?? 0)
  const statusLine = error
    ? null
    : ringState === "off"
      ? t("status.off")
      : ringState === "on"
        ? mbps > 0.05
          ? t("status.active")
          : t("status.idle")
        : ""
  const host = running ? (status?.host ?? idleHost) : idleHost
  const port = running ? (status?.port ?? settings?.port ?? 8080) : (settings?.port ?? 8080)

  return (
    <div className="relative flex h-svh flex-col overflow-hidden">
      {/* Faint grid behind the ring */}
      <div
        aria-hidden
        className="pointer-events-none absolute inset-0"
        style={{
          backgroundImage:
            "linear-gradient(var(--grid) 1px, transparent 1px), linear-gradient(90deg, var(--grid) 1px, transparent 1px)",
          backgroundSize: "24px 24px",
          maskImage: "radial-gradient(420px 360px at 50% 30%, #000 0%, transparent 75%)",
        }}
      />

      <header data-tauri-drag-region className="relative z-10 flex h-12 shrink-0 items-center justify-end px-3">
        <span
          data-tauri-drag-region
          className="absolute left-1/2 -translate-x-1/2 text-[13px] font-semibold tracking-wide text-foreground"
        >
          FlaCon
        </span>
        <Button variant="ghost" size="icon-sm" aria-label={t("settings.open")} onClick={() => setSettingsOpen(true)}>
          <Settings2Icon />
        </Button>
      </header>

      <main className="relative z-10 flex flex-1 flex-col overflow-y-auto px-5 pb-5">
        <Segmented
          id="platform"
          aria-label="Platform"
          value={settings?.platform ?? "switch"}
          onChange={changePlatform}
          disabled={locked}
          onBlockedClick={blockedPlatformClick}
          options={[
            { value: "switch", label: t("platform.switch"), icon: <SwitchIcon /> },
            { value: "ps", label: t("platform.ps"), icon: <PlayStationIcon /> },
            { value: "all", label: t("platform.all"), icon: <AllPlatformsIcon /> },
          ]}
        />
        <p className="mt-1.5 min-h-4 text-center text-[11.5px] text-faint" aria-live="polite">
          {locked ? (hint ?? t("lockHint")) : ""}
        </p>

        <div className="grid place-items-center pt-6 pb-4">
          <PowerRing state={ringState} mbps={mbps} onToggle={toggle} />
        </div>
        <p className="min-h-5 text-center text-[12.5px] text-muted-foreground" aria-live="polite">
          {error ? <span className="text-destructive">{error}</span> : statusLine}
        </p>

        <div className="mt-4">
          <ConsoleSetup host={host} port={port} platform={settings?.platform ?? "switch"} />
          <Details
            snapshot={snapshot}
            tunDetected={status?.tunDetected ?? false}
            bypassInterface={status?.bypassInterface ?? null}
          />
        </div>
      </main>

      {settings && (
        <SettingsSheet
          open={settingsOpen}
          onOpenChange={setSettingsOpen}
          locked={locked}
          port={settings.port}
          bypassTun={settings.bypassTun}
          onPortChange={async (p) => {
            try {
              await api.setPort(p)
              setSettings((s) => s && { ...s, port: p })
            } catch (e) {
              throw isCmdError(e) ? e.detail : e
            }
          }}
          onBypassChange={async (on) => {
            try {
              await api.setBypassTun(on)
              setSettings((s) => s && { ...s, bypassTun: on })
            } catch (e) {
              showError(e)
            }
          }}
        />
      )}
    </div>
  )
}

export default App
