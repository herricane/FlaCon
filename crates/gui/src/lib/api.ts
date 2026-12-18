// Calls into the Rust side: src-tauri/src/lib.rs on the desktop, and on Android the Capacitor
// plugin in android/app (over crates/ffi), which offers the same commands. Elsewhere (plain
// browser, Playwright checks) a simulated backend stands in, so the UI can be developed and tested
// without the app.

import { Capacitor, registerPlugin } from "@capacitor/core"
import { getVersion } from "@tauri-apps/api/app"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import { getCurrentWindow } from "@tauri-apps/api/window"

export type Platform = "switch" | "ps" | "all"

export interface Settings {
  platform: Platform
  port: number
  bypassTun: boolean
}

export interface GroupSnapshot {
  id: string
  primary: string | null
  latency_ms: number | null
}

export interface Snapshot {
  probing: boolean
  /** Bytes per second, smoothed. */
  down_rate: number
  peak_rate: number
  bytes_down: number
  connections_active: number
  groups: GroupSnapshot[]
}

export interface Status {
  running: boolean
  host: string | null
  port: number
  tunDetected: boolean
  bypassInterface: string | null
  snapshot: Snapshot | null
}

/** Error returned by a command; `code` picks the message shown to the user. */
export interface CmdError {
  code: "port_in_use" | "listen_failed" | "running" | "invalid" | "config" | "other"
  detail: string
}

export function isCmdError(e: unknown): e is CmdError {
  return typeof e === "object" && e !== null && "code" in e
}

export const inTauri = "__TAURI_INTERNALS__" in window
/** The Android app (Capacitor WebView). No tray, windows or autostart; updates go through the system installer. */
export const inAndroid = Capacitor.getPlatform() === "android"

/**
 * Which window this is: the main window, or the small panel opened from the menu bar / tray icon.
 * In a plain browser, `?view=mini` shows the panel.
 */
export const view: "main" | "mini" = (
  inTauri ? getCurrentWindow().label === "mini" : new URLSearchParams(location.search).get("view") === "mini"
)
  ? "mini"
  : "main"

/** Menu texts for the menu bar / tray icon, in the UI language. */
export interface TrayLabels {
  open: string
  start: string
  stop: string
  quit: string
  /** Tooltip while accelerating. */
  on: string
}

/**
 * Backend events: "status-changed" (acceleration started or stopped, from any window or the tray
 * menu), "start-failed" (a start from the tray menu failed; payload is the CmdError),
 * "panel-shown" (the tray panel opened). Returns the unsubscribe function.
 */
export function onBackend<T = unknown>(event: string, handler: (payload: T) => void): () => void {
  if (inAndroid) {
    const sub = native.addListener(event, (payload) => handler(payload as T))
    return () => void sub.then((s) => s.remove())
  }
  if (!inTauri) return () => {}
  const un = listen<T>(event, (e) => handler(e.payload))
  return () => void un.then((f) => f())
}

export interface Api {
  settings(): Promise<Settings>
  setPlatform(platform: Platform): Promise<void>
  setPort(port: number): Promise<void>
  setBypassTun(on: boolean): Promise<void>
  consoleHost(): Promise<string | null>
  /** The app version (from Cargo.toml). */
  version(): Promise<string>
  status(): Promise<Status>
  start(): Promise<Status>
  stop(): Promise<void>
  /** Stops acceleration, then quits the app. */
  quit(): Promise<void>
  /** Whether the window should stay hidden at launch (opened at login). */
  startHidden(): Promise<boolean>
  /** Shows the main window (from the tray panel). */
  openMain(): Promise<void>
  /** Quits; while accelerating the main window asks first. */
  quitApp(): Promise<void>
  setTrayLabels(labels: TrayLabels): Promise<void>
  /** macOS: menu bar icon only, no Dock icon. */
  hideDock(): Promise<boolean>
  setHideDock(on: boolean): Promise<void>
  /**
   * Android: download an update APK and open the system installer. Resolves "permission" when the
   * user first has to allow installing apps in Settings.
   */
  installUpdate(url: string): Promise<"installer" | "permission">
}

const tauriApi: Api = {
  settings: () => invoke("settings"),
  setPlatform: (platform) => invoke("set_platform", { platform }),
  setPort: (port) => invoke("set_port", { port }),
  setBypassTun: (on) => invoke("set_bypass_tun", { on }),
  consoleHost: () => invoke("console_host"),
  version: () => getVersion(),
  status: () => invoke("status"),
  start: () => invoke("start"),
  stop: () => invoke("stop"),
  quit: () => invoke("quit"),
  startHidden: () => invoke("start_hidden"),
  openMain: () => invoke("open_main"),
  quitApp: () => invoke("quit_app"),
  setTrayLabels: (labels) => invoke("set_tray_labels", { labels }),
  hideDock: () => invoke("hide_dock"),
  setHideDock: (on) => invoke("set_hide_dock", { on }),
  // Desktop updates go through the Tauri updater (lib/update.ts)
  installUpdate: async () => "installer",
}

// ---- Android: android/app/src/main/java/io/github/herricane/flacon/FlaConPlugin.kt ----

interface NativeFlaCon {
  settings(): Promise<Settings>
  setPlatform(o: { platform: Platform }): Promise<void>
  setPort(o: { port: number }): Promise<void>
  setBypassTun(o: { on: boolean }): Promise<void>
  consoleHost(): Promise<{ host: string | null }>
  version(): Promise<{ version: string }>
  status(): Promise<Status>
  start(): Promise<Status>
  stop(): Promise<void>
  quit(): Promise<void>
  addListener(event: string, handler: (payload: unknown) => void): Promise<{ remove: () => Promise<void> }>
  installUpdate(o: { url: string }): Promise<{ status: "installer" | "permission" }>
}

const native = registerPlugin<NativeFlaCon>("FlaCon")

/** The plugin rejects with the desktop's error code and the detail as the message. */
async function cmd<T>(p: Promise<T>): Promise<T> {
  try {
    return await p
  } catch (e) {
    const { code, message } = e as { code?: string; message?: string }
    const known = ["port_in_use", "listen_failed", "running", "invalid", "config"]
    throw {
      code: (code && known.includes(code) ? code : "other") as CmdError["code"],
      detail: message ?? String(e),
    } satisfies CmdError
  }
}

const androidApi: Api = {
  settings: () => cmd(native.settings()),
  setPlatform: (platform) => cmd(native.setPlatform({ platform })),
  setPort: (port) => cmd(native.setPort({ port })),
  setBypassTun: (on) => cmd(native.setBypassTun({ on })),
  consoleHost: async () => (await cmd(native.consoleHost())).host,
  version: async () => (await cmd(native.version())).version,
  status: () => cmd(native.status()),
  start: () => cmd(native.start()),
  stop: () => cmd(native.stop()),
  quit: () => cmd(native.quit()),
  // Desktop-only: the window, tray and Dock
  startHidden: async () => false,
  openMain: async () => {},
  quitApp: () => cmd(native.quit()),
  setTrayLabels: async () => {},
  hideDock: async () => false,
  setHideDock: async () => {},
  installUpdate: async (url) => (await cmd(native.installUpdate({ url }))).status,
}

// ---- Simulated backend (browser only) ----

const MOCK_GROUPS: Record<Platform, GroupSnapshot[]> = {
  switch: [
    { id: "switch-atum", primary: "23.200.230.186", latency_ms: 48 },
    { id: "switch-sun", primary: "23.49.104.53", latency_ms: 50 },
  ],
  ps: [
    { id: "ps-gst", primary: "39.135.60.107", latency_ms: 12 },
    { id: "ps-gs2", primary: "39.135.60.106", latency_ms: 12 },
  ],
  all: [],
}
MOCK_GROUPS.all = [...MOCK_GROUPS.switch, ...MOCK_GROUPS.ps]

function mockApi(): Api {
  const settings: Settings = { platform: "switch", port: 8080, bypassTun: true }
  let startedAt = 0
  let bytes = 0
  let rate = 0
  let peak = 0
  let last = 0
  let hideDock = false

  const snapshot = (): Snapshot => {
    const now = performance.now()
    const t = (now - startedAt) / 1000
    const dt = last ? (now - last) / 1000 : 0
    last = now
    // Idle for a few seconds after nodes are found, then a download ramps up
    const target = t < 5 ? 0 : (58 + 14 * Math.sin(t / 1.5) + 6 * Math.random()) * 1048576
    rate = t < 5 ? 0 : rate + (target - rate) * 0.35
    bytes += rate * dt
    peak = Math.max(peak, rate)
    return {
      probing: t < 2.4,
      down_rate: rate,
      peak_rate: peak,
      bytes_down: Math.round(bytes),
      connections_active: t < 5 ? 0 : 6,
      groups: t < 2.4 ? [] : MOCK_GROUPS[settings.platform],
    }
  }
  const status = (): Status =>
    startedAt
      ? {
          running: true,
          host: "192.168.1.23",
          port: settings.port,
          tunDetected: true,
          bypassInterface: "en0",
          snapshot: snapshot(),
        }
      : { running: false, host: null, port: settings.port, tunDetected: false, bypassInterface: null, snapshot: null }
  const guard = () => {
    if (startedAt) throw { code: "running", detail: "stop acceleration first" } satisfies CmdError
  }

  return {
    settings: async () => ({ ...settings }),
    setPlatform: async (p) => (guard(), void (settings.platform = p)),
    setPort: async (p) => (guard(), void (settings.port = p)),
    setBypassTun: async (on) => (guard(), void (settings.bypassTun = on)),
    consoleHost: async () => "192.168.1.23",
    version: async () => __APP_VERSION__,
    status: async () => status(),
    start: async () => {
      if (!startedAt) {
        startedAt = performance.now()
        bytes = rate = peak = last = 0
      }
      return status()
    },
    stop: async () => void (startedAt = 0),
    quit: async () => void (startedAt = 0),
    startHidden: async () => false,
    openMain: async () => {},
    quitApp: async () => {},
    setTrayLabels: async () => {},
    hideDock: async () => hideDock,
    setHideDock: async (on) => void (hideDock = on),
    installUpdate: async () => "installer",
  }
}

export const api: Api = inTauri ? tauriApi : inAndroid ? androidApi : mockApi()
