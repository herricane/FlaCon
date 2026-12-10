// The big power ring: off → finding nodes → on (live speed inside, the flowing arc shows the rate).

import NumberFlow from "@number-flow/react"
import { PowerIcon } from "lucide-react"
import { useTranslation } from "react-i18next"

import { FlowArc } from "@/components/flow-arc"
import { cn } from "@/lib/utils"

export type RingState = "off" | "probing" | "on"

const SIZE = 248
/** The menu bar / tray panel's smaller ring. */
const COMPACT_SIZE = 184
const R = 112
/** Full ring = 125 MB/s (1 Gbps), square-root scale so everyday speeds still move it. */
const FULL_MBPS = 125

const TICKS = Array.from({ length: 60 }, (_, i) => {
  const a = (i / 60) * 2 * Math.PI
  const major = i % 5 === 0
  const r1 = 121
  const r2 = major ? 116 : 118.5
  return {
    x1: 124 + r1 * Math.cos(a),
    y1: 124 + r1 * Math.sin(a),
    x2: 124 + r2 * Math.cos(a),
    y2: 124 + r2 * Math.sin(a),
    w: major ? 1.4 : 0.8,
  }
})

export function PowerRing({
  state,
  mbps,
  onToggle,
  compact = false,
}: {
  state: RingState
  /** Download rate in MB/s (only shown when on). */
  mbps: number
  onToggle: () => void
  /** Smaller, for the menu bar / tray panel: same drawing, tighter type, no "click to stop". */
  compact?: boolean
}) {
  const { t } = useTranslation()
  const size = compact ? COMPACT_SIZE : SIZE
  const moving = mbps > 0.05
  const frac = state === "on" ? Math.max(0.02, Math.min(1, Math.sqrt(mbps / FULL_MBPS))) : 0

  return (
    <button
      type="button"
      onClick={onToggle}
      aria-pressed={state !== "off"}
      aria-label={state === "off" ? t("ring.startLabel") : t("ring.stopLabel")}
      className="group relative rounded-full outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
      style={{ width: size, height: size }}
    >
      <svg
        viewBox="0 0 248 248"
        aria-hidden
        className="absolute inset-0 -rotate-90"
      >
        <g style={{ stroke: "var(--ring-track)" }}>
          {TICKS.map((k, i) => (
            <line key={i} x1={k.x1} y1={k.y1} x2={k.x2} y2={k.y2} strokeWidth={k.w} />
          ))}
        </g>
        <circle cx="124" cy="124" r={R} fill="none" strokeWidth="6" style={{ stroke: "var(--ring-track)" }} />
      </svg>
      <FlowArc state={state} fraction={frac} size={size} />

      <span
        className={cn(
          "absolute grid place-items-center rounded-full transition-[box-shadow,transform] duration-500",
          "group-hover:scale-[1.01] group-active:scale-[0.985]",
        )}
        style={{
          inset: (18 * size) / SIZE,
          background: state === "on" ? "var(--ring-face-on)" : "var(--ring-face)",
          boxShadow:
            state === "on"
              ? "var(--ring-glow-on)"
              : "inset 0 1px 0 rgb(255 255 255 / 0.06)",
        }}
      >
        {state === "on" ? (
          <span className="grid justify-items-center gap-1 text-center">
            <span className="flex items-baseline gap-1.5">
              <span className="text-xl text-brand" aria-hidden>
                ↓
              </span>
              <NumberFlow
                value={mbps}
                // The rate refreshes every 500ms, so each roll must finish well before the next
                transformTiming={{ duration: 320, easing: "cubic-bezier(.2,.8,.2,1)" }}
                spinTiming={{ duration: 320, easing: "cubic-bezier(.2,.8,.2,1)" }}
                opacityTiming={{ duration: 200, easing: "ease-out" }}
                format={{
                  minimumFractionDigits: mbps >= 100 ? 0 : 1,
                  maximumFractionDigits: mbps >= 100 ? 0 : 1,
                }}
                className={cn(
                  "font-mono leading-none font-semibold tracking-tight tabular-nums",
                  compact ? "text-[34px]" : "text-[46px]",
                )}
              />
              <span className="text-sm text-muted-foreground">MB/s</span>
            </span>
            <span className="inline-flex items-center gap-1.5 rounded-full bg-ok/12 px-2.5 py-0.5 text-xs text-ok">
              <i className="size-1.5 animate-pulse rounded-full bg-current shadow-[0_0_8px_currentColor]" />
              {moving ? t("ring.accelerating") : t("ring.idle")}
            </span>
            {!compact && <span className="mt-0.5 text-[11px] text-faint">{t("ring.stop")}</span>}
          </span>
        ) : (
          <span className="grid justify-items-center gap-1">
            <PowerIcon
              strokeWidth={1.7}
              className={cn(
                "transition-colors",
                compact ? "size-10" : "size-[54px]",
                state === "probing" ? "text-brand" : "text-faint group-hover:text-brand",
              )}
            />
            <span className="text-[13px] font-medium text-muted-foreground">
              {state === "probing" ? t("ring.finding") : t("ring.start")}
            </span>
          </span>
        )}
      </span>
    </button>
  )
}
