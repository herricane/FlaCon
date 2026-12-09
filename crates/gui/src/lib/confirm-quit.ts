// Asks before quitting while acceleration is on, with the system's own alert, and stops
// acceleration before the app exits. Covers closing the window (handled here) and Quit / Cmd+Q
// in the macOS menu (the backend sends "quit-requested").

import { listen } from "@tauri-apps/api/event"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { ask } from "@tauri-apps/plugin-dialog"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { api, inTauri } from "@/lib/api"

export function useConfirmQuit(accelerating: boolean) {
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
    let asking = false
    const confirmQuit = async () => {
      if (asking) return
      asking = true
      try {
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
    const unClose = getCurrentWindow().onCloseRequested(async (e) => {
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
