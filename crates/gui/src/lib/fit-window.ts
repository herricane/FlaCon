// Sizes the window to its content: compact by default, taller while "details" or the setup steps
// are open. The window follows the expand/collapse animation frame by frame because every content
// size change is observed. When there is no room below, the window moves up; if the content still
// doesn't fit on screen, it scrolls. The window starts hidden (tauri.conf.json) and is shown once
// it has its first size.

import { currentMonitor, getCurrentWindow, LogicalPosition, LogicalSize } from "@tauri-apps/api/window"
import * as React from "react"

import { api, inTauri } from "@/lib/api"
import { platform } from "@/lib/platform"

/** Never shorter than this, so the settings sheet always fits (about 651 px tall on macOS, which
 *  has the extra "Hide Dock icon" row, and 593 px elsewhere). */
const MIN_HEIGHT = platform === "mac" ? 660 : 600
/** Gap kept between the window and the screen edges (Dock, taskbar, menu bar). */
const MARGIN = 8
/** The window is not resizable, so its width is fixed (keep in sync with tauri.conf.json). */
const WIDTH = 420

export function useFitWindowHeight(
  root: React.RefObject<HTMLElement | null>,
  scroller: React.RefObject<HTMLElement | null>,
  content: React.RefObject<HTMLElement | null>,
) {
  React.useEffect(() => {
    if (!inTauri) return
    const win = getCurrentWindow()
    let shown = false
    let timer = 0
    // Opened at login: size the window but leave it hidden until it's opened from the tray / Dock
    const hidden = api.startHidden().catch(() => false)

    const fit = async () => {
      const r = root.current
      const s = scroller.current
      const c = content.current
      // A hidden window may not have laid out yet; wait for a real size
      if (!r || !s || !c || c.offsetHeight === 0) return
      // Header + footer (the root's other in-flow children; measured directly, because a hidden
      // window may report a zero viewport), plus the scroller's padding, plus the content itself
      const chrome = Array.from(r.children)
        .filter((el) => el !== s && getComputedStyle(el).position !== "absolute")
        .reduce((sum, el) => sum + (el as HTMLElement).offsetHeight, 0)
      const css = getComputedStyle(s)
      const padding = parseFloat(css.paddingTop) + parseFloat(css.paddingBottom)
      const wanted = Math.ceil(chrome + padding + c.offsetHeight)
      // Room between the window's top edge and the bottom of the screen's work area (above the
      // Dock / taskbar), minus the native title bar. Asked from Tauri: the webview's own
      // window.screenY / outerHeight are not reliable here.
      const [monitor, pos, outer, inner] = await Promise.all([
        currentMonitor(),
        win.outerPosition(),
        win.outerSize(),
        win.innerSize(),
      ])
      const scale = monitor?.scaleFactor ?? window.devicePixelRatio
      const titleBar = (outer.height - inner.height) / scale
      let top = pos.y / scale
      let room = Infinity
      if (monitor) {
        const area = monitor.workArea
        const areaTop = area.position.y / scale + MARGIN
        room = (area.position.y + area.size.height) / scale - MARGIN - top - titleBar
        // Not enough room below: move the window up (as far as the top of the screen) first
        const shift = Math.min(wanted - room, top - areaTop)
        if (shown && shift >= 1) {
          top -= shift
          room += shift
          await win.setPosition(new LogicalPosition(pos.x / scale, top)).catch(() => {})
        }
      }
      const height = Math.max(MIN_HEIGHT, Math.min(wanted, room))

      if (Math.abs(height - inner.height / scale) >= 1) {
        await win.setSize(new LogicalSize(WIDTH, height)).catch(() => {})
      }
      if (!shown) {
        shown = true
        if (await hidden) return
        await win.center().catch(() => {})
        await win.show().catch(() => {})
        await win.setFocus().catch(() => {})
      }
    }
    // One fit at a time, so sizes are applied in order; changes during a fit trigger one more
    let busy = false
    let again = false
    const run = async () => {
      if (busy) {
        again = true
        return
      }
      busy = true
      try {
        do {
          again = false
          await fit()
        } while (again)
      } finally {
        busy = false
      }
    }
    // Not requestAnimationFrame: a hidden window gets no frames, so the first fit would never run
    const schedule = () => {
      window.clearTimeout(timer)
      timer = window.setTimeout(() => void run(), 0)
    }

    const observer = new ResizeObserver(schedule)
    if (content.current) observer.observe(content.current)
    // Also re-fit when the viewport changes (e.g. the first layout after the window is shown)
    window.addEventListener("resize", schedule)
    schedule()
    return () => {
      window.clearTimeout(timer)
      observer.disconnect()
      window.removeEventListener("resize", schedule)
    }
  }, [root, scroller, content])
}
