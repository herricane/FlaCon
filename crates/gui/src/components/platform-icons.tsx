// Platform marks for the tabs.
// - Switch: Tabler Icons "device-nintendo" (MIT). The console's shape, not Nintendo's logo
//   (Simple Icons no longer ships the Nintendo Switch logo).
// - PlayStation: Simple Icons "playstation" (CC0). The logo is a Sony trademark, used only to
//   name the console this works with.
// - Both: Lucide "layout-grid" (ISC).

import { IconDeviceNintendo } from "@tabler/icons-react"
import { LayoutGridIcon } from "lucide-react"
import { siPlaystation } from "simple-icons"

export function SwitchIcon(props: { className?: string }) {
  return <IconDeviceNintendo stroke={2} aria-hidden {...props} />
}

export function PlayStationIcon(props: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden {...props}>
      <path d={siPlaystation.path} />
    </svg>
  )
}

export function AllPlatformsIcon(props: { className?: string }) {
  return <LayoutGridIcon aria-hidden {...props} />
}
