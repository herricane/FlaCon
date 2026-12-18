import { ArrowUpCircleIcon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/components/ui/button"
import { findUpdate, openSite, type Available } from "@/lib/update"

/** How often to look for a new version while the app stays open. */
const CHECK_MS = 6 * 60 * 60 * 1000

type Phase =
  | { kind: "ready" }
  | { kind: "confirm" }
  | { kind: "downloading"; pct: number | null }
  | { kind: "permission" }
  | { kind: "failed" }

/**
 * Footer control that appears when a newer version is out. Installing stops acceleration first
 * (the app restarts), so while it runs the first click only asks for confirmation.
 */
export function UpdateButton({ current, running, stop }: { current: string | null; running: boolean; stop: () => Promise<void> }) {
  const { t } = useTranslation()
  const [update, setUpdate] = React.useState<Available | null>(null)
  const [phase, setPhase] = React.useState<Phase>({ kind: "ready" })
  const confirmTimer = React.useRef<number>(undefined)

  React.useEffect(() => {
    if (!current) return
    const look = () => void findUpdate(current).then((u) => u && setUpdate(u)).catch(() => {})
    look()
    const id = window.setInterval(look, CHECK_MS)
    return () => window.clearInterval(id)
  }, [current])

  React.useEffect(() => () => window.clearTimeout(confirmTimer.current), [])

  if (!update) return null

  async function go() {
    if (!update) return
    if (!update.install) return void openSite().catch(() => {})
    if (phase.kind === "downloading") return
    if (running && phase.kind !== "confirm") {
      setPhase({ kind: "confirm" })
      window.clearTimeout(confirmTimer.current)
      confirmTimer.current = window.setTimeout(() => setPhase({ kind: "ready" }), 5000)
      return
    }
    window.clearTimeout(confirmTimer.current)
    setPhase({ kind: "downloading", pct: null })
    try {
      if (running) await stop()
      const result = await update.install((f) => setPhase({ kind: "downloading", pct: f === null ? null : Math.round(f * 100) }))
      setPhase(result === "permission" ? { kind: "permission" } : { kind: "ready" })
    } catch {
      setPhase({ kind: "failed" })
    }
  }

  const label =
    phase.kind === "confirm"
      ? t("update.confirm")
      : phase.kind === "downloading"
        ? phase.pct === null
          ? t("update.downloading")
          : t("update.progress", { pct: phase.pct })
        : phase.kind === "permission"
          ? t("update.permission")
          : phase.kind === "failed"
            ? t("update.failed")
            : t("update.available", { version: update.version })

  return (
    <Button
      variant="ghost"
      size="sm"
      className="-ml-2 gap-1.5 text-brand tabular-nums hover:text-brand"
      disabled={phase.kind === "downloading"}
      title={update.install ? undefined : t("update.openSite")}
      onClick={() => void go()}
    >
      <ArrowUpCircleIcon />
      {label}
    </Button>
  )
}
