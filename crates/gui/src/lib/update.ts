// App updates. Builds for macOS and Windows install updates in place (Tauri updater, signed with the
// project's own key; the manifest and packages are on flacon.top). On Android the app downloads the
// new APK and hands it to the system installer, which needs the user's confirmation. The Ubuntu
// .deb can't self-update, so there we only tell the user and open the website.

import { openUrl } from "@tauri-apps/plugin-opener"
import { relaunch } from "@tauri-apps/plugin-process"
import { check, type Update } from "@tauri-apps/plugin-updater"

import { api, inAndroid, inTauri } from "@/lib/api"
import { platform } from "@/lib/platform"

export const SITE = "https://flacon.top"
const MANIFEST = `${SITE}/update/latest.json`

/** What happened after an in-app install: the installer opened, or Android still needs a permission. */
export type InstallResult = "installer" | "permission"

export interface Available {
  version: string
  /** Missing where the app can't update itself (Linux): send the user to the website. */
  install?: (onProgress: (fraction: number | null) => void) => Promise<InstallResult | void>
}

/** Looks for a newer version; null if there is none or the check fails. */
export async function findUpdate(current: string): Promise<Available | null> {
  // Dev preview of the footer control: ?update=1
  if (!inTauri && !inAndroid) {
    return import.meta.env.DEV && new URLSearchParams(location.search).has("update")
      ? { version: "9.9.9", install: fakeInstall }
      : null
  }
  if (platform === "linux" || inAndroid) {
    const res = await fetch(MANIFEST, { cache: "no-store" })
    if (!res.ok) return null
    const { version } = (await res.json()) as { version: string }
    if (!newer(version, current)) return null
    if (inAndroid) return { version, install: () => installAndroid(version) }
    return { version }
  }
  const update = await check()
  return update ? { version: update.version, install: (p) => install(update, p) } : null
}

async function install(update: Update, onProgress: (fraction: number | null) => void) {
  let total = 0
  let done = 0
  await update.downloadAndInstall((e) => {
    if (e.event === "Started") total = e.data.contentLength ?? 0
    else if (e.event === "Progress") {
      done += e.data.chunkLength
      onProgress(total ? Math.min(1, done / total) : null)
    } else onProgress(1)
  })
  // Windows' installer closes the app itself; on macOS start the new version
  await relaunch()
}

/** Downloads the APK named in the manifest and opens Android's installer for it. */
async function installAndroid(version: string): Promise<InstallResult> {
  return api.installUpdate(`${SITE}/dl/FlaCon-v${version}-android.apk`)
}

async function fakeInstall(onProgress: (fraction: number | null) => void) {
  for (let i = 1; i <= 10; i++) {
    await new Promise((r) => setTimeout(r, 150))
    onProgress(i / 10)
  }
}

export function openSite() {
  if (inTauri) return openUrl(SITE)
  // Capacitor hands navigation to another site over to the browser
  if (inAndroid) return Promise.resolve(void (location.href = SITE))
  return Promise.resolve(void window.open(SITE, "_blank"))
}

/** Semver comparison, pre-releases included: is `a` newer than `b`? */
export function newer(a: string, b: string): boolean {
  const parse = (v: string) => {
    const [core, pre] = v.replace(/^v/, "").split("-", 2)
    return { core: core.split(".").map(Number), pre: pre ? pre.split(".") : [] }
  }
  const x = parse(a)
  const y = parse(b)
  for (let i = 0; i < 3; i++) {
    if ((x.core[i] ?? 0) !== (y.core[i] ?? 0)) return (x.core[i] ?? 0) > (y.core[i] ?? 0)
  }
  // A release is newer than its pre-releases
  if (!x.pre.length || !y.pre.length) return !x.pre.length && y.pre.length > 0
  for (let i = 0; i < Math.max(x.pre.length, y.pre.length); i++) {
    const p = x.pre[i]
    const q = y.pre[i]
    if (p === undefined || q === undefined) return q === undefined
    if (p === q) continue
    const pn = /^\d+$/.test(p)
    const qn = /^\d+$/.test(q)
    if (pn && qn) return Number(p) > Number(q)
    if (pn !== qn) return !pn // numbers sort before words
    return p > q
  }
  return false
}
