// The speed arc of the power ring, drawn on a canvas because SVG has no conic gradients.
//
// - on: an arc from 12 o'clock whose length shows the rate; the aurora colours (--flow-1..4) flow
//   along it, faster as the rate goes up.
// - probing: a comet (fading tail, bright head) circling the track.
// - off: the arc drains away, then the animation loop stops.

import * as React from "react"

import type { RingState } from "@/components/power-ring"

const TAU = Math.PI * 2
const START = -Math.PI / 2
/** The arc is drawn in this coordinate space and scaled to the canvas size. */
const BOX = 248
const CENTER = 124
const RADIUS = 112
const WIDTH = 6
/** One comet lap, in seconds. */
const LAP_S = 1.1
const COMET_LEN = 0.3
/** The colour loop repeats this many times around the ring, so short arcs still show a blend. */
const LOOPS = 2

type Palette = { colors: string[]; glow: string }

function readPalette(el: Element): Palette {
  const css = getComputedStyle(el)
  const v = (name: string) => css.getPropertyValue(name).trim()
  return { colors: [v("--flow-1"), v("--flow-2"), v("--flow-3"), v("--flow-4")], glow: v("--flow-glow") }
}

/** `#rrggbb` with an alpha; other colour syntaxes are returned unchanged. */
function alpha(color: string, a: number): string {
  if (!/^#[0-9a-f]{6}$/i.test(color)) return color
  const n = parseInt(color.slice(1), 16)
  return `rgb(${n >> 16} ${(n >> 8) & 255} ${n & 255} / ${a})`
}

/** Mixes two `#rrggbb` colours; anything else falls back to `a`. */
function mix(a: string, b: string, t: number): string {
  const hex = /^#[0-9a-f]{6}$/i
  if (!hex.test(a) || !hex.test(b)) return a
  const p = parseInt(a.slice(1), 16)
  const q = parseInt(b.slice(1), 16)
  const ch = (shift: number) => Math.round(((p >> shift) & 255) * (1 - t) + ((q >> shift) & 255) * t)
  return `rgb(${ch(16)} ${ch(8)} ${ch(0)})`
}

/** The colour of the flowing loop at `angle`, matching the conic gradient in drawFlow. */
function flowColorAt(angle: number, flow: number, p: Palette): string {
  const u = ((((angle - START - flow * TAU) / TAU) % 1) + 1) % 1
  const x = ((u * LOOPS) % 1) * p.colors.length
  const i = Math.floor(x) % p.colors.length
  return mix(p.colors[i], p.colors[(i + 1) % p.colors.length], x - Math.floor(x))
}

/** A round end cap. WebKit drops `lineCap: "round"` on gradient strokes, so ends are drawn as dots. */
function cap(ctx: CanvasRenderingContext2D, angle: number, color: string) {
  ctx.beginPath()
  ctx.arc(CENTER + RADIUS * Math.cos(angle), CENTER + RADIUS * Math.sin(angle), WIDTH / 2, 0, TAU)
  ctx.fillStyle = color
  ctx.fill()
}

function stroke(ctx: CanvasRenderingContext2D, a0: number, a1: number, style: string | CanvasGradient, glow: string) {
  ctx.beginPath()
  ctx.arc(CENTER, CENTER, RADIUS, a0, a1)
  ctx.strokeStyle = style
  ctx.lineWidth = WIDTH
  ctx.lineCap = "round"
  ctx.shadowBlur = 14
  ctx.shadowColor = glow
  ctx.stroke()
}

function drawFlow(ctx: CanvasRenderingContext2D, frac: number, flow: number, p: Palette) {
  const end = START + frac * TAU
  if (!ctx.createConicGradient) return stroke(ctx, START, end, p.colors[1], p.glow)
  const g = ctx.createConicGradient(START + flow * TAU, CENTER, CENTER)
  const seq = [...p.colors, p.colors[0]]
  for (let r = 0; r < LOOPS; r++) {
    seq.forEach((c, i) => g.addColorStop((r + i / (seq.length - 1)) / LOOPS, c))
  }
  stroke(ctx, START, end, g, p.glow)
  cap(ctx, START, flowColorAt(START, flow, p))
  cap(ctx, end, flowColorAt(end, flow, p))
}

function drawComet(ctx: CanvasRenderingContext2D, spin: number, p: Palette) {
  const head = START + spin * TAU
  const tail = head - COMET_LEN * TAU
  const [headColor, , , tailColor] = p.colors
  if (!ctx.createConicGradient) return stroke(ctx, tail, head, headColor, p.glow)
  // Start a little before the tail so the round caps at both ends get the right colour
  const pad = 0.03
  const g = ctx.createConicGradient(tail - pad * TAU, CENTER, CENTER)
  g.addColorStop(0, alpha(tailColor, 0))
  g.addColorStop(pad, alpha(tailColor, 0))
  g.addColorStop(pad + COMET_LEN * 0.7, alpha(tailColor, 0.75))
  g.addColorStop(pad + COMET_LEN, headColor)
  g.addColorStop(pad + COMET_LEN + 0.02, headColor)
  g.addColorStop(pad + COMET_LEN + 0.021, alpha(headColor, 0))
  stroke(ctx, tail, head, g, p.glow)
  cap(ctx, head, headColor)
}

export function FlowArc({
  state,
  fraction,
  size,
}: {
  state: RingState
  /** Arc length when on, 0–1. */
  fraction: number
  size: number
}) {
  const canvasRef = React.useRef<HTMLCanvasElement>(null)
  // Animation state outlives the effect below, which restarts on every state change
  const anim = React.useRef({ frac: 0, spin: 0, flow: 0 })
  const target = React.useRef(fraction)

  React.useEffect(() => {
    target.current = fraction
  }, [fraction])

  React.useEffect(() => {
    const canvas = canvasRef.current
    const ctx = canvas?.getContext("2d")
    if (!canvas || !ctx) return
    const dpr = window.devicePixelRatio || 1
    if (canvas.width !== size * dpr) canvas.width = canvas.height = size * dpr

    let palette = readPalette(canvas)
    const themeWatch = new MutationObserver(() => (palette = readPalette(canvas)))
    themeWatch.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] })
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)")

    const a = anim.current
    let raf = 0
    let last = performance.now()
    const frame = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000)
      last = now
      const goal = state === "on" ? target.current : 0
      a.frac += (goal - a.frac) * Math.min(1, dt * 6)
      a.spin = (a.spin + dt / LAP_S) % 1
      // Colours flow faster as the rate (and so the arc) grows
      if (!reducedMotion.matches) a.flow = (a.flow + dt * (0.06 + 0.5 * target.current)) % 1

      const k = (dpr * size) / BOX
      ctx.setTransform(k, 0, 0, k, 0, 0)
      ctx.clearRect(0, 0, BOX, BOX)
      if (state === "probing") drawComet(ctx, a.spin, palette)
      else if (a.frac > 0.002) drawFlow(ctx, a.frac, a.flow, palette)
      else if (state === "off") {
        a.frac = 0
        return // Fully drained: stop until the state changes
      }
      raf = requestAnimationFrame(frame)
    }
    raf = requestAnimationFrame(frame)
    return () => {
      cancelAnimationFrame(raf)
      themeWatch.disconnect()
    }
  }, [state, size])

  return <canvas ref={canvasRef} aria-hidden className="absolute inset-0" style={{ width: size, height: size }} />
}
