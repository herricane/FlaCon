const MB = 1024 * 1024

/** Bytes per second → MB/s. */
export function toMBps(bytesPerSec: number): number {
  return bytesPerSec / MB
}

export function formatRate(bytesPerSec: number): string {
  const v = toMBps(bytesPerSec)
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} MB/s`
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ["KB", "MB", "GB", "TB"]
  let v = bytes
  let i = -1
  do {
    v /= 1024
    i++
  } while (v >= 1024 && i < units.length - 1)
  return `${v.toFixed(1)} ${units[i]}`
}
