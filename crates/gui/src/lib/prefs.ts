// App behaviour preferences, kept in this machine's webview storage like the theme and language.

import * as React from "react"

export interface Prefs {
  /** Start accelerating as soon as the app opens. */
  autoStart: boolean
  /** Closing the window quits the app instead of leaving it running. */
  closeQuits: boolean
}

const KEY = "flacon-prefs"
const DEFAULTS: Prefs = { autoStart: false, closeQuits: false }

export function readPrefs(): Prefs {
  try {
    return { ...DEFAULTS, ...(JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Prefs>) }
  } catch {
    return DEFAULTS
  }
}

const listeners = new Set<() => void>()
let current = readPrefs()

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  current = { ...current, [key]: value }
  try {
    localStorage.setItem(KEY, JSON.stringify(current))
  } catch {
    // Storage unavailable: the choice lasts until the app closes
  }
  listeners.forEach((l) => l())
}

export function getPrefs(): Prefs {
  return current
}

export function usePrefs(): Prefs {
  return React.useSyncExternalStore(
    (l) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    () => current,
  )
}
