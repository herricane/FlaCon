// Which desktop OS the app runs on. The window chrome differs: macOS has an overlay title bar
// (traffic lights over our header), Windows and Linux keep their native title bar.

export type OsPlatform = "mac" | "windows" | "linux"

function detect(): OsPlatform {
  // `?platform=windows` previews another OS's layout in the browser during development
  if (import.meta.env.DEV) {
    const forced = new URLSearchParams(window.location.search).get("platform")
    if (forced === "mac" || forced === "windows" || forced === "linux") return forced
  }
  const ua = navigator.userAgent
  if (/Windows/i.test(ua)) return "windows"
  if (/Macintosh|Mac OS X/i.test(ua)) return "mac"
  return "linux"
}

export const platform: OsPlatform = detect()
