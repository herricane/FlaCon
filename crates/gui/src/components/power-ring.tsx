// The big power ring: off → finding nodes → on (live speed inside, arc shows the rate).

import NumberFlow from "@number-flow/react"
import { PowerIcon } from "lucide-react"
import { useTranslation } from "react-i18next"

import { cn } from "@/lib/utils"

export type RingState = "off" | "probing" | "on"

const SIZE = 248
const R = 112
const C = 2 * Math.PI * R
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
}: {
  state: RingState
  /** Download rate in MB/s (only shown when on). */
  mbps: number
  onToggle: () => void
}) {
  const { t } = useTranslation()
  const moving = mbps > 0.05
  const frac = state === "on" ? Math.max(0.02, Math.min(1, Math.sqrt(mbps / FULL_MBPS))) : 0
  const offset = state === "probing" ? C * 0.75 : C * (1 - frac)

  return (
    <button
      type="button"
      onClick={onToggle}
      aria-pressed={state !== "off"}
      aria-label={state === "off" ? t("ring.startLabel") : t("ring.stopLabel")}
      className="group relative rounded-full outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
      style={{ width: SIZE, height: SIZE }}
    >
      <svg
        viewBox="0 0 248 248"
        aria-hidden
        className={cn(
          "absolute inset-0 -rotate-90",
          state === "probing" && "animate-[ring-spin_1.1s_linear_infinite]",
        )}
      >
        <defs>
          <linearGradient id="ring-grad" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" style={{ stopColor: "var(--brand)" }} />
            <stop offset="1" style={{ stopColor: "var(--brand-2)" }} />
          </linearGradient>
        </defs>
        <g style={{ stroke: "var(--ring-track)" }}>
          {TICKS.map((k, i) => (
            <line key={i} x1={k.x1} y1={k.y1} x2={k.x2} y2={k.y2} strokeWidth={k.w} />
          ))}
        </g>
        <circle cx="124" cy="124" r={R} fill="none" strokeWidth="6" style={{ stroke: "var(--ring-track)" }} />
        <circle
          cx="124"
          cy="124"
          r={R}
          fill="none"
          strokeWidth="6"
          strokeLinecap="round"
          stroke="url(#ring-grad)"
          strokeDasharray={C}
          strokeDashoffset={offset}
          className="transition-[stroke-dashoffset] duration-600 ease-[cubic-bezier(.2,.8,.2,1)]"
        />
      </svg>

      <span
        className={cn(
          "absolute inset-[18px] grid place-items-center rounded-full transition-[box-shadow,transform] duration-500",
          "group-hover:scale-[1.01] group-active:scale-[0.985]",
        )}
        style={{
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
                className="font-mono text-[46px] leading-none font-semibold tracking-tight tabular-nums"
              />
              <span className="text-sm text-muted-foreground">MB/s</span>
            </span>
            <span className="inline-flex items-center gap-1.5 rounded-full bg-ok/12 px-2.5 py-0.5 text-xs text-ok">
              <i className="size-1.5 animate-pulse rounded-full bg-current shadow-[0_0_8px_currentColor]" />
              {moving ? t("ring.accelerating") : t("ring.idle")}
            </span>
            <span className="mt-0.5 text-[11px] text-faint">{t("ring.stop")}</span>
          </span>
        ) : (
          <span className="grid justify-items-center gap-1">
            <PowerIcon
              strokeWidth={1.7}
              className={cn(
                "size-[54px] transition-colors",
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
