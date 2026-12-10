# FlaCon desktop GUI — design plan (v4)

**Reference:** the app itself (`crates/gui/src`). The HTML mockups this plan started from were local drafts and have been deleted.

**History:**
- v2, a skeuomorphic instrument look, was rejected: too instrument-like, not futuristic.
- v3, a fully flat native look, was rejected: too flat, with no depth.
- Both remain in git history.

## Brief

**Subject:** a local accelerator for console game downloads (Nintendo Switch, PlayStation 4/5).

**Audience:** non-technical console players waiting on a large download.

**Primary job:**
1. Turn acceleration on with one click.
2. See that it's working.
3. Copy the proxy address into the console once.

## Requirements (user-confirmed)

**Theme and language**
- Themes: light, dark and system; system by default.
- Languages: English and Simplified Chinese only. The default follows the system: any `zh-*` → Simplified Chinese, everything else → English.

**Main screen**
- A big central ring button with the live speed inside, in **MB/s only** (no Mbps).
- When on, the ring shows a status chip and a "Click to stop" hint.
- **Platform selector:** Switch / PlayStation / Both.
  - Each tab shows **icon + label**.
  - The thumb **slides** between options.
  - It is locked, with a hint, while acceleration runs or nodes are being found.
  - The selected thumb's corner radius is the frame's radius minus the gap (1px border + 3px padding), so the corners are concentric.

**Window and layout**
- **Title bar:**
  - macOS uses an overlay title bar: a slim top row shows the centered name and drags the window, with the traffic lights on its left.
  - Windows and Linux keep the native title bar (name, drag, minimize / maximize / close, Snap Layouts). The app has no top row of its own there, so content starts with the platform selector.
- **Footer (all platforms):** the version on the left (faint, monospace) and a "⚙ Settings" button on the right. A settings button in the top-right would crowd the native window buttons on Windows; Windows apps usually keep settings at the bottom.
- **Auto height:**
  - The window is fixed-width (420) and not user-resizable. Its height follows the content: compact by default, taller while "Details" or the setup steps are open.
  - The height tracks the expand/collapse animation frame by frame.
  - If there is no room below, the window first moves up. If the content still doesn't fit on screen, it scrolls.
  - The window starts hidden and is shown once it has its first size, so it doesn't jump on launch.
- **Pinned platform bar:** the title row (macOS) and the platform selector never scroll. Content scrolls up under the selector through a frosted backdrop: blur plus a tint that fades out over the bar's last ~32px, so content blurs gradually instead of being cut off. The glass only fades in once the page has scrolled.
- **Collapsibles** hold their collapsed height until removed (`fill-mode-forwards`). Otherwise WebKit draws one full-height frame at the end of the collapse, and the auto-height window would flash back to the expanded size.

**App icon**
- A lightning bolt (the "Flash" in the name) inside the aurora ring, on a dark navy rounded tile that follows the macOS icon grid (824 px tile on a 1024 canvas).
- The source is `crates/gui/app-icon.png`; `pnpm tauri icon` generates every size from it. It was chosen over a download arrow and a power symbol.

**Details and stats**
- Node, latency and stats details are de-emphasised in a collapsed "Details" section.
- Stats (downloaded, peak, connections) reset on stop and on platform change.

**Visual style**
- Keep v1's look: soft depth (subtle shadows, a glowing ring when on), rounded surfaces, the console-setup card with a bold address and port, and the details layout.
- The app name is plain text in the primary text color, with **no gradient**.
- The proxy-software (TUN) notice is plain, faint text with no box and no icon.

## Tokens

The design tokens, as named in the original mockup (light in `:root`, dark under `prefers-color-scheme` and `[data-theme]`):

- **Surfaces:** `--window`, `--surface`, `--surface-2`.
- **Text:** `--text`, `--text-2`, `--text-3`.
- **Accent:** `--accent` (light `#0891b2`, dark `#22d3ee`).
- **Speed arc ("aurora flow"):** no purple and no blue-to-violet gradient. The arc loops through four neighbouring cool hues (`--flow-1..4`: sky → cyan → teal → emerald), and the colours flow along the arc, faster as the download rate rises. While finding nodes, a comet (fading tail, bright head) circles the track. Drawn on a canvas (SVG has no conic gradients); the loop stops when the ring is off, and the flow freezes under reduced motion.
- **Status:** `--ok`.

They map onto shadcn semantic CSS variables in the app (`crates/gui/src/index.css`).

## Icons

| Tab | Icon | Source and license |
|---|---|---|
| Switch | `device-nintendo` (console outline with two Joy-Con) | Tabler Icons, MIT |
| PlayStation | PlayStation logo | Simple Icons, CC0 |
| Both | 2×2 grid | Lucide `layout-grid`, ISC |

Other icons come from Lucide.

**Trademark note:**
- Simple Icons no longer ships the Nintendo Switch logo, so the Switch tab uses Tabler's console-shape icon rather than Nintendo's logo.
- The PlayStation logo is a Sony trademark. It is used only to identify the console the feature works with (nominative use), with no implied endorsement. If that ever becomes a problem, swap it for a generic glyph.

## Stats block

**Chosen: style B.** Downloaded, peak and connections sit in one shared inset strip (`--surface-2`, radius 10) with hairline dividers between them. There are no separate boxes.

## Locked while accelerating

Some settings take effect only when acceleration starts, so they are locked from "Finding nodes" until acceleration stops:

| Setting | Why it locks |
|---|---|
| Platform selector | The engine probes only the selected platforms. |
| Proxy port | It is the listening socket, and the console is configured with it. |
| Go around proxy software (TUN bypass) | Network detection and interface binding happen at start. |

- **How it looks:**
  - Locked controls are disabled and dimmed.
  - The settings sheet shows a faint line: "Stop acceleration to change the port or the proxy-software setting".
- **Unaffected:** theme, language and the General switches (open at login, auto-accelerate, run in background, hide Dock icon) can change at any time.
- **Engine note:** `netenv::install` currently uses a `OnceLock`, so the bypass decision can be set only once per process. The GUI needs it to be re-installable on each start.

## Menu bar / tray panel

A second, smaller window (300 × 380) opened from the menu bar / tray icon (`src/mini-panel.tsx`, window label `mini`).

- **Contents, top to bottom:** "FlaCon" and the selected platform; the ring in its compact size (184 px: same drawing, smaller speed digits, no "click to stop" hint); the status line; the server and port (no copy button: they are typed on the console by hand); "Open FlaCon" and "Quit".
- **Quit uses an exit icon**, not the power symbol, which already means "start" in the ring above.
- **macOS:** borderless, translucent popover material with 12 px corners, just below the icon. **Windows:** borderless with the system shadow, above the taskbar icon. Linux trays only show menus, so there is no panel.
- **Hides** when it loses focus, on Esc, and when the icon is right-clicked (the menu opens instead).
- **Icon:** a ring with the bolt inside, as a template image on macOS. Off: a dashed ring with clear gaps. On: a solid ring. Windows / Linux: grey when off, teal when on.

## Components (shadcn/ui unless noted)

| Element | Component |
|---|---|
| Platform / theme selector | `ToggleGroup` + Motion `layoutId` sliding thumb |
| Settings | `Sheet` with `FieldGroup` / `Field`; at most three quarters of the window tall, the title pinned and the rest scrolling |
| Language | `Select` (chevron inset ~16px from the right edge) |
| Toggles | `Switch` |
| Port | `Input` |
| Details | `Collapsible` |
| Copy confirmation | inline label swap / `sonner` |
| Speed digits | `@number-flow/react` |
| Ring + power button | **custom** SVG |
