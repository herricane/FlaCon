import { Settings2Icon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { ConsoleSetup } from "@/components/console-setup"
import { Details } from "@/components/details"
import { AllPlatformsIcon, PlayStationIcon, SwitchIcon } from "@/components/platform-icons"
import { PowerRing, type RingState } from "@/components/power-ring"
import { Segmented } from "@/components/segmented"
import { SettingsSheet } from "@/components/settings-sheet"
import { UpdateButton } from "@/components/update-button"
import { Button } from "@/components/ui/button"
import { api, isCmdError, onBackend, type Platform, type Settings, type Status } from "@/lib/api"
import { errorMessage } from "@/lib/errors"
import { toMBps } from "@/lib/format"
import { useFitWindowHeight } from "@/lib/fit-window"
import { platform } from "@/lib/platform"
import { getPrefs } from "@/lib/prefs"
import { cn } from "@/lib/utils"
import { useWindowClose } from "@/lib/window-close"

const mac = platform === "mac"

/** How often the UI refreshes while accelerating. */
const POLL_MS = 500

export function App() {
  const { t, i18n } = useTranslation()
  const [settings, setSettings] = React.useState<Settings | null>(null)
  const [status, setStatus] = React.useState<Status | null>(null)
  const [idleHost, setIdleHost] = React.useState<string | null>(null)
  const [starting, setStarting] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const [hint, setHint] = React.useState<string | null>(null)
  const [settingsOpen, setSettingsOpen] = React.useState(false)
  const [version, setVersion] = React.useState<string | null>(null)
  const [scrolled, setScrolled] = React.useState(false)
  const hintTimer = React.useRef<number>(undefined)
  const rootRef = React.useRef<HTMLDivElement>(null)
  const mainRef = React.useRef<HTMLElement>(null)
  const contentRef = React.useRef<HTMLDivElement>(null)
  useFitWindowHeight(rootRef, mainRef, contentRef)

  const running = status?.running ?? false
  const locked = running || starting
  useWindowClose(locked)

  React.useEffect(() => {
    void api.settings().then(setSettings).catch(showError)
    void api
      .status()
      .then((st) => {
        setStatus(st)
        // "Start accelerating when opened"
        if (getPrefs().autoStart && !st.running) void toggle()
      })
      .catch(showError)
    void api.consoleHost().then(setIdleHost).catch(() => {})
    void api.version().then(setVersion).catch(() => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // Started or stopped elsewhere (tray menu or panel), or a start from the tray menu failed
  React.useEffect(() => {
    const unStatus = onBackend("status-changed", () => {
      void api
        .status()
        .then((st) => {
          setStatus(st)
          if (st.running) setError(null)
          else void api.consoleHost().then(setIdleHost).catch(() => {})
        })
        .catch(() => {})
    })
    const unFailed = onBackend("start-failed", (e) => showErrorRef.current(e))
    return () => {
      unStatus()
      unFailed()
    }
  }, [])

  // The tray menu speaks the UI language
  React.useEffect(() => {
    void api
      .setTrayLabels({
        open: t("tray.open"),
        start: t("tray.start"),
        stop: t("tray.stop"),
        quit: t("tray.quit"),
        on: t("tray.on"),
      })
      .catch(() => {})
  }, [t, i18n.language])

  React.useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => {
      void api.status().then(setStatus).catch(() => {})
    }, POLL_MS)
    return () => window.clearInterval(id)
  }, [running])

  function showError(e: unknown) {
    setError(errorMessage(t, e, settings?.port ?? status?.port ?? 0))
  }
  // For listeners registered once
  const showErrorRef = React.useRef(showError)
  React.useEffect(() => {
    showErrorRef.current = showError
  })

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
    <div
      ref={rootRef}
      // Safe areas: zero except on Android (index.css)
      className="relative flex h-svh flex-col overflow-hidden pt-(--safe-top,0px) pr-(--safe-right,0px) pb-(--safe-bottom,0px) pl-(--safe-left,0px)"
    >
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

      {/* macOS only: the title bar overlays this row (traffic lights on the left), so it shows the
          name and drags the window. Windows/Linux keep their native title bar, which does both. */}
      {mac && (
        <header data-tauri-drag-region className="relative z-10 grid h-12 shrink-0 place-items-center">
          <span data-tauri-drag-region className="text-[13px] font-semibold tracking-wide text-foreground">
            FlaCon
          </span>
        </header>
      )}

      <main
        ref={mainRef}
        className="relative z-10 flex-1 overflow-y-auto px-5 pb-5"
        onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 0)}
      >
        {/* Measured to size the window (see fit-window.ts) */}
        <div ref={contentRef} className="flex flex-col">
          {/* The platform bar stays put; the rest scrolls up under it through frosted glass */}
          <div className={cn("sticky top-0 z-20 -mx-5 px-5", !mac && "pt-4")}>
            <FrostedGlass visible={scrolled} />
            <Segmented
              id="platform"
              aria-label="Platform"
              className="relative"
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
            <p className="relative mt-1.5 min-h-4 text-center text-[11.5px] text-faint" aria-live="polite">
              {locked ? (hint ?? t("lockHint")) : ""}
            </p>
          </div>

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
        </div>
      </main>

      {/* Settings live in a footer on every platform: the top stays free for the title bar */}
      <footer className="relative z-10 flex h-11 shrink-0 items-center justify-between border-t border-border/70 pr-2 pl-5">
        <div className="flex min-w-0 items-center gap-2">
          <span className="font-mono text-[11px] text-faint">{version && `v${version}`}</span>
          <UpdateButton
            current={version}
            running={running}
            stop={async () => {
              setStatus((s) => s && { ...s, running: false, snapshot: null, tunDetected: false, bypassInterface: null })
              await api.stop()
            }}
          />
        </div>
        <Button variant="ghost" size="sm" className="gap-1.5 text-muted-foreground" onClick={() => setSettingsOpen(true)}>
          <Settings2Icon />
          {t("settings.title")}
        </Button>
      </footer>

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

/**
 * Backdrop behind the pinned platform bar: blurs and tints what scrolls underneath. It reaches a
 * little below the bar and fades out there, so content blurs gradually instead of being cut off.
 * Shown only once the page has scrolled, so the bar looks the same as before at rest.
 */
function FrostedGlass({ visible }: { visible: boolean }) {
  return (
    <div
      aria-hidden
      className={cn(
        "pointer-events-none absolute inset-x-0 top-0 -bottom-8 backdrop-blur-md transition-opacity duration-200",
        visible ? "opacity-100" : "opacity-0",
      )}
      style={{
        background: "linear-gradient(to bottom, color-mix(in oklab, var(--background) 82%, transparent) 55%, transparent)",
        maskImage: "linear-gradient(to bottom, #000 50%, transparent)",
      }}
    />
  )
}

export default App
