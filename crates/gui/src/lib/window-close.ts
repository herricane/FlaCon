// What closing the window does. By default the app keeps running: on macOS the window hides and
// the Dock icon brings it back; on Windows and Linux, which have no tray icon yet, it minimizes.
// With "closeQuits" set, closing quits, and while accelerating the system's own alert asks first;
// acceleration stops before the app exits. Quit / Cmd+Q in the macOS menu always asks while
// accelerating (the backend sends "quit-requested").

import { listen } from "@tauri-apps/api/event"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { ask } from "@tauri-apps/plugin-dialog"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { api, inTauri } from "@/lib/api"
import { platform } from "@/lib/platform"
import { getPrefs } from "@/lib/prefs"

export function useWindowClose(accelerating: boolean) {
  const { t } = useTranslation()
  // The listeners are registered once; read the latest values through refs
  const accelRef = React.useRef(accelerating)
  const tRef = React.useRef(t)
  React.useEffect(() => {
    accelRef.current = accelerating
    tRef.current = t
  }, [accelerating, t])

  React.useEffect(() => {
    if (!inTauri) return
    const win = getCurrentWindow()
    let asking = false
    const confirmQuit = async () => {
      if (asking) return
      asking = true
      try {
        // The alert belongs to the window, so bring it back if it was closed
        await win.unminimize().catch(() => {})
        await win.show().catch(() => {})
        await win.setFocus().catch(() => {})
        const t = tRef.current
        const yes = await ask(t("quit.message"), {
          title: t("quit.title"),
          kind: "warning",
          okLabel: t("quit.ok"),
          cancelLabel: t("quit.cancel"),
        })
        if (yes) await api.quit()
      } finally {
        asking = false
      }
    }
    const unClose = win.onCloseRequested(async (e) => {
      if (!getPrefs().closeQuits) {
        e.preventDefault()
        await (platform === "mac" ? win.hide() : win.minimize()).catch(() => {})
        return
      }
      if (!accelRef.current) return
      e.preventDefault()
      await confirmQuit()
    })
    const unQuit = listen("quit-requested", () => void confirmQuit())
    return () => {
      void unClose.then((f) => f())
      void unQuit.then((f) => f())
    }
  }, [])
}
