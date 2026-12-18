// FlaCon website: language, download links for the visitor's system, and the ring demo.

// ---------- Release ----------
// Set by release.js, which the website workflow regenerates on each deploy (files served from /dl/).
const RELEASE = window.FLACON_RELEASE

// ---------- Strings ----------
// Static Chinese text lives in index.html; English replaces it. Dynamic strings are here in both.
const EN = {
  wechat: "WeChat can't download files. Tap <b>···</b> in the top-right corner and choose <b>Open in browser</b>.",
  "nav.download": "Download",
  "nav.faq": "FAQ",
  "hero.title": "Click once.<br>Download faster.",
  "hero.lede": "FlaCon speeds up game downloads on your Switch, Switch 2, PS5 or PS4 with one click. Finding servers, testing them, picking the fastest and switching when one slows down all happen on their own. There's nothing for you to manage.",
  "cta.download": "Download",
  "cta.other": "Other systems",
  "phone.text": "FlaCon runs on computers and Android phones. Open this address in the browser on your computer or Android phone to download it:",
  "phone.copy": "Copy address",
  "ring.start": "Start",
  "ring.on": "Accelerating",
  "ring.stop": "Click to stop",
  "stage.idle": "This is a demo. Click the ring to try it.",
  "steps.title": "Three steps",
  "steps.1.title": "Open FlaCon and click the ring",
  "steps.1.text": "Pick your console first. Within seconds, FlaCon finds the fastest official servers near you.",
  "steps.2.title": "Set the proxy on your console",
  "steps.2.text": "Enter the server and port shown in the app into your Switch or PlayStation's network settings. The app shows the exact steps for each console.",
  "field.proxy": "Proxy settings",
  "field.on": "On",
  "field.server": "Server",
  "field.port": "Port",
  "steps.3.title": "Download as usual",
  "steps.3.text": "Downloads now come from the fastest server. When you're done, click the ring to stop and turn the console's proxy off, or it can't get online.",
  "simple.title": "No networking know-how, no settings to tune",
  "simple.text": "Tools like this usually have you change DNS, import IP lists and test servers yourself. FlaCon does all of it: it finds servers, tests them and picks the fastest, and switches when one slows down or drops.",
  "simple.n1": "No DNS changes on your console",
  "simple.n2": "No testing or picking IPs yourself",
  "simple.n3": "No need to quit Clash or other proxy apps",
  "simple.n4": "No account",
  "set.title": "Settings",
  "set.appearance": "Appearance",
  "set.system": "System",
  "set.followSystem": "Follow system",
  "setup.title": "Console setup",
  "setup.server": "Server",
  "setup.port": "Port",
  "setup.copy": "Copy",
  "setup.how": "How to set up my console",
  "set.light": "Light",
  "set.dark": "Dark",
  "set.language": "Language",
  "set.port": "Proxy port",
  "set.portHint": "Change it on your console too",
  "set.bypass": "Go around proxy software (TUN)",
  "set.bypassHint": "Recommended",
  "set.launch": "Open at login",
  "set.caption": "That's every setting FlaCon has.",
  "safety.title": "It picks the route, never the content",
  "safety.1.title": "Still the official servers",
  "safety.1.text": "Downloads still come from Nintendo's and Sony's own CDNs; FlaCon only picks the fastest one. Every Switch and Switch 2 server must pass Nintendo's certificate check first.",
  "safety.2.title": "Delivered untouched",
  "safety.2.text": "Encrypted connections pass through as they are; FlaCon can't read or change them. Your console still verifies every game it downloads.",
  "safety.3.title": "Runs only on your own device",
  "safety.3.text": "No servers, no account, nothing uploaded.",
  "safety.4.title": "Free and open source",
  "safety.4.text": "All the code is on GitHub under the MIT License.",
  "dl.title": "Download FlaCon",
  "dl.version": "Current version",
  "dl.preview": "(preview)",
  "dl.mac.req": "Apple silicon and Intel",
  "dl.mac.btn": "Download .dmg",
  "dl.mac.note": "macOS blocks the first launch: go to System Settings → Privacy & Security and click <b>Open Anyway</b>. Only once.",
  "dl.win.req": "Windows 10 and 11",
  "dl.win.btn": "Download .exe",
  "dl.win.note": "If you see “Windows protected your PC”, click <b>More info</b>, then <b>Run anyway</b>.",
  "dl.linux.req": "x86_64",
  "dl.linux.btn": "Download .deb",
  "dl.linux.note": "Install it with <code>sudo apt install ./file-name.deb</code> in a terminal.",
  "dl.android.req": "Android 7.0 or later; the phone only needs the same Wi-Fi as your console",
  "dl.android.btn": "Download .apk",
  "dl.android.note": "Open the file on your phone and allow <b>installing apps from unknown sources</b> when asked. No computer needed.",
  "dl.more": "The command-line version and older releases are on <a href=\"https://github.com/herricane/FlaCon/releases\" rel=\"noopener\">GitHub Releases</a>.",
  "faq.title": "FAQ",
  "faq.1.q": "What do I need?",
  "faq.1.a": "A computer (macOS, Windows or Linux) or an Android phone on the same router as your console, kept on while you download. A wired computer and a console on Wi-Fi is fine. Guest networks and Wi-Fi with AP isolation don't work.",
  "faq.2.q": "Which consoles work?",
  "faq.2.a": "Nintendo Switch, Switch 2, PS5 and PS4.",
  "faq.3.q": "How much faster is it?",
  "faq.3.a": "It depends on your network. If your ISP hands the console a slow, far-away server, the difference is big; if it already picks a good one, there's less to gain. The guide (<a href=\"/guide/\">in Chinese</a>) explains the causes.",
  "faq.4.q": "Does it modify my console?",
  "faq.4.a": "No. FlaCon doesn't change or hack anything. The console uses its own built-in proxy setting, still connects to Nintendo's and Sony's official servers, and verifies what it downloads itself.",
  "faq.5.q": "Does it work with Clash or other proxy apps on?",
  "faq.5.a": "Yes, TUN mode included. FlaCon goes around the proxy app to reach download servers; the console's other traffic still follows the proxy app's rules.",
  "faq.6.q": "What do I do when I'm finished?",
  "faq.6.a": "Click the ring to stop, then turn off the proxy on your console. Once FlaCon stops, a console with the proxy still on can't get online.",
  "faq.8.q": "How do I use it on an Android phone?",
  "faq.8.a": "Download the APK and install it on the phone, with the phone on the same Wi-Fi as your console. Open the app, click the ring to start, then enter the server and port shown in the app into the console's proxy settings. No computer needed.",
  "faq.7.q": "Is it free?",
  "faq.7.a": "Yes. The code is public on GitHub for anyone to read.",
  "foot.text": "FlaCon is an independent open-source project, not affiliated with Nintendo or Sony. Nintendo Switch and PlayStation are trademarks of their respective owners.",
  "foot.feedback": "Report a problem",
  "foot.guide": "Why downloads are slow",
}

const DYNAMIC = {
  zh: {
    title: "FlaCon 主机下载加速 · Switch、Switch 2、PS5 下载慢怎么办",
    description: "Switch 下载慢、PS5 下载龟速怎么办？FlaCon 一键加速 Switch、Switch 2、PS5、PS4 的游戏下载：自动找到最快的官方节点，改好主机代理就行。免费开源，Windows / macOS / Linux / Android。",
    os: { mac: "macOS 版", windows: "Windows 版", linux: "Linux 版", android: "Android 版" },
    free: "免费开源",
    finding: "正在寻找最快节点…",
    probing: "演示中。真实的 App 会在几秒内测完所有节点。",
    on: "演示中的速度是模拟的，实际速度取决于你的网络。",
    copied: "已复制",
    startLabel: "开始加速",
    stopLabel: "停止加速",
    switchTo: "EN",
    switchLabel: "Switch to English",
    theme: "颜色模式",
    themes: { auto: "跟随系统", light: "浅色", dark: "深色" },
  },
  en: {
    title: "FlaCon · Faster Switch and PlayStation downloads",
    description: "Slow Switch or PS5 downloads? FlaCon speeds up Switch, Switch 2, PS5 and PS4 game downloads with one click: it finds the fastest official CDN server on its own. Free and open source, for Windows, macOS, Linux and Android.",
    os: { mac: "for macOS", windows: "for Windows", linux: "for Linux", android: "for Android" },
    free: "Free and open source",
    finding: "Finding the fastest servers…",
    probing: "Demo. The real app tests every server within seconds.",
    on: "The speed in this demo is simulated; yours depends on your network.",
    copied: "Copied",
    startLabel: "Start acceleration",
    stopLabel: "Stop acceleration",
    switchTo: "中文",
    switchLabel: "切换到中文",
    theme: "Color mode",
    themes: { auto: "Match system", light: "Light", dark: "Dark" },
  },
}

const params = new URLSearchParams(location.search)
const store = {
  get(k) { try { return localStorage.getItem(k) } catch { return null } },
  set(k, v) { try { localStorage.setItem(k, v) } catch { /* private mode */ } },
}

// Chinese by default; English only when the visitor picks it
let lang = params.get("lang") || store.get("lang") || "zh"
if (lang !== "zh" && lang !== "en") lang = "zh"
const t = (k) => DYNAMIC[lang][k]

function applyLanguage() {
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en"
  for (const el of document.querySelectorAll("[data-i18n]")) {
    if (el.dataset.zh === undefined) el.dataset.zh = el.innerHTML
    el.innerHTML = lang === "en" ? EN[el.dataset.i18n] ?? el.dataset.zh : el.dataset.zh
  }
  document.title = t("title")
  document.querySelector('meta[name="description"]').content = t("description")
  const btn = document.getElementById("lang")
  btn.textContent = t("switchTo")
  btn.setAttribute("aria-label", t("switchLabel"))
  const picker = document.getElementById("theme")
  picker.setAttribute("aria-label", t("theme"))
  for (const b of picker.querySelectorAll("button")) {
    b.title = t("themes")[b.dataset.themeValue]
    b.setAttribute("aria-label", b.title)
  }
  renderDownloads()
  ring.relabel()
}

// ---------- Theme: auto (follows the system), light or dark ----------
function applyTheme(theme) {
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme
  else delete document.documentElement.dataset.theme
  for (const b of document.querySelectorAll("#theme button")) {
    b.setAttribute("aria-pressed", String(b.dataset.themeValue === (theme || "auto")))
  }
}
applyTheme(store.get("theme"))
document.getElementById("theme").addEventListener("click", (e) => {
  const b = e.target.closest("button")
  if (!b) return
  const theme = b.dataset.themeValue
  store.set("theme", theme)
  applyTheme(theme)
})

document.getElementById("lang").addEventListener("click", () => {
  lang = lang === "zh" ? "en" : "zh"
  store.set("lang", lang)
  applyLanguage()
})

// ---------- Visitor's system ----------
function detectOs() {
  const forced = params.get("os")
  if (forced) return forced
  const ua = navigator.userAgent
  const iPadOS = navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1
  if (/Android/i.test(ua)) return "android"
  if (iPadOS || /iPhone|iPad|iPod|HarmonyOS|Mobile/i.test(ua)) return "phone"
  if (/Mac/i.test(ua)) return "mac"
  if (/Win/i.test(ua)) return "windows"
  if (/Linux|X11|CrOS/i.test(ua)) return "linux"
  return "unknown"
}
const os = detectOs()
const inWeChat = /MicroMessenger/i.test(navigator.userAgent) || params.has("wechat")
document.getElementById("wechat").hidden = !inWeChat

const fileUrl = (key) => RELEASE.base + RELEASE.files[key].name
const sizeText = (key) => `${RELEASE.files[key].mb} MB`

function renderDownloads() {
  document.getElementById("version").textContent = RELEASE.version
  for (const a of document.querySelectorAll("[data-file]")) {
    const key = a.dataset.file
    a.href = fileUrl(key)
    a.querySelector(".size").textContent = sizeText(key)
  }
  for (const row of document.querySelectorAll(".platform")) row.classList.toggle("current", row.dataset.os === os)

  const desktop = document.getElementById("cta-desktop")
  const meta = document.getElementById("cta-meta")
  const phone = document.getElementById("cta-phone")
  const known = os in RELEASE.files
  desktop.hidden = os === "phone"
  meta.hidden = os === "phone"
  phone.hidden = os !== "phone"
  const main = document.getElementById("cta-main")
  main.href = known ? fileUrl(os) : "#download"
  document.getElementById("cta-os").textContent = known ? t("os")[os] : ""
  meta.innerHTML = [RELEASE.version, known ? sizeText(os) : null, t("free")]
    .filter(Boolean)
    .map((s) => `<span>${s}</span>`)
    .join("")

  const local = /^(localhost|127\.|0\.0\.0\.0|$)/.test(location.hostname)
  document.getElementById("site-url").textContent = local ? "github.com/herricane/FlaCon" : location.host
}

document.getElementById("copy-url").addEventListener("click", async (e) => {
  const text = document.getElementById("site-url").textContent
  const button = e.currentTarget
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Older in-app browsers: select the text so it can be copied by hand
    const range = document.createRange()
    range.selectNodeContents(document.getElementById("site-url"))
    getSelection().removeAllRanges()
    getSelection().addRange(range)
    return
  }
  button.textContent = t("copied")
  setTimeout(() => (button.innerHTML = lang === "en" ? EN["phone.copy"] : button.dataset.zh), 1600)
})

// ---------- Ring demo ----------
// A port of the app's power ring (crates/gui/src/components/power-ring.tsx and flow-arc.tsx).
const ring = (() => {
  const el = document.getElementById("ring")
  const canvas = el.querySelector(".ring-arc")
  const ctx = canvas.getContext("2d")
  const ticks = el.querySelector(".ring-ticks")
  const offView = el.querySelector(".ring-off")
  const onView = el.querySelector(".ring-on")
  const label = document.getElementById("ring-label")
  const speedEl = document.getElementById("speed")
  const note = document.getElementById("stage-note")

  const TAU = Math.PI * 2
  const START = -Math.PI / 2
  const C = 124
  const R = 112
  const W = 6
  const LAP_S = 1.1
  const COMET = 0.3
  const LOOPS = 2
  const FULL_MBPS = 125
  // The aurora colours come from the theme (--flow-1..4, --flow-glow), as in the app
  let COLORS = []
  let GLOW = ""
  const readPalette = () => {
    const css = getComputedStyle(el)
    const v = (name) => css.getPropertyValue(name).trim()
    COLORS = [v("--flow-1"), v("--flow-2"), v("--flow-3"), v("--flow-4")]
    GLOW = v("--flow-glow")
  }
  readPalette()
  new MutationObserver(() => { readPalette(); if (!raf) size() }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] })
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", readPalette)
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")

  // Ticks and track (static SVG)
  let svg = ""
  for (let i = 0; i < 60; i++) {
    const a = (i / 60) * TAU
    const major = i % 5 === 0
    const r2 = major ? 116 : 118.5
    svg += `<line x1="${C + 121 * Math.cos(a)}" y1="${C + 121 * Math.sin(a)}" x2="${C + r2 * Math.cos(a)}" y2="${C + r2 * Math.sin(a)}" stroke-width="${major ? 1.4 : 0.8}"/>`
  }
  ticks.innerHTML = `<g style="stroke: var(--ring-track)">${svg}</g><circle cx="${C}" cy="${C}" r="${R}" fill="none" stroke-width="${W}" style="stroke: var(--ring-track)"/>`

  const hexRgb = (h) => {
    const n = parseInt(h.slice(1), 16)
    return [n >> 16, (n >> 8) & 255, n & 255]
  }
  const alpha = (h, a) => `rgb(${hexRgb(h).join(" ")} / ${a})`
  const mix = (a, b, t) => {
    const p = hexRgb(a)
    const q = hexRgb(b)
    return `rgb(${p.map((v, i) => Math.round(v * (1 - t) + q[i] * t)).join(" ")})`
  }
  const colorAt = (angle, flow) => {
    const u = ((((angle - START - flow * TAU) / TAU) % 1) + 1) % 1
    const x = ((u * LOOPS) % 1) * COLORS.length
    const i = Math.floor(x) % COLORS.length
    return mix(COLORS[i], COLORS[(i + 1) % COLORS.length], x - Math.floor(x))
  }
  const cap = (angle, color) => {
    ctx.beginPath()
    ctx.arc(C + R * Math.cos(angle), C + R * Math.sin(angle), W / 2, 0, TAU)
    ctx.fillStyle = color
    ctx.fill()
  }
  const stroke = (a0, a1, style) => {
    ctx.beginPath()
    ctx.arc(C, C, R, a0, a1)
    ctx.strokeStyle = style
    ctx.lineWidth = W
    ctx.lineCap = "round"
    ctx.shadowBlur = 14
    ctx.shadowColor = GLOW
    ctx.stroke()
  }
  const drawFlow = (frac, flow) => {
    const end = START + frac * TAU
    if (!ctx.createConicGradient) return stroke(START, end, COLORS[1])
    const g = ctx.createConicGradient(START + flow * TAU, C, C)
    const seq = [...COLORS, COLORS[0]]
    for (let r = 0; r < LOOPS; r++) seq.forEach((c, i) => g.addColorStop((r + i / (seq.length - 1)) / LOOPS, c))
    stroke(START, end, g)
    cap(START, colorAt(START, flow))
    cap(end, colorAt(end, flow))
  }
  const drawComet = (spin) => {
    const head = START + spin * TAU
    const tail = head - COMET * TAU
    if (!ctx.createConicGradient) return stroke(tail, head, COLORS[0])
    const pad = 0.03
    const g = ctx.createConicGradient(tail - pad * TAU, C, C)
    g.addColorStop(0, alpha(COLORS[3], 0))
    g.addColorStop(pad, alpha(COLORS[3], 0))
    g.addColorStop(pad + COMET * 0.7, alpha(COLORS[3], 0.75))
    g.addColorStop(pad + COMET, COLORS[0])
    g.addColorStop(pad + COMET + 0.02, COLORS[0])
    g.addColorStop(pad + COMET + 0.021, alpha(COLORS[0], 0))
    stroke(tail, head, g)
    cap(head, COLORS[0])
  }

  let state = "off"
  let raf = 0
  let last = 0
  let probeTimer = 0
  let rateTimer = 0
  const a = { frac: 0, spin: 0, flow: 0, shown: 0 }
  let mbps = 0
  let base = 0

  function size() {
    const css = el.clientWidth
    const dpr = devicePixelRatio || 1
    const px = Math.round(css * dpr)
    // Check both sides: a fresh canvas is 300×150, so the width alone can already match
    if (canvas.width !== px || canvas.height !== px) canvas.width = canvas.height = px
    return { css, dpr }
  }

  function frame(now) {
    const dt = Math.min(0.05, (now - last) / 1000)
    last = now
    const target = state === "on" ? Math.max(0.02, Math.min(1, Math.sqrt(mbps / FULL_MBPS))) : 0
    a.frac += (target - a.frac) * Math.min(1, dt * 6)
    a.spin = (a.spin + dt / LAP_S) % 1
    if (!reduced.matches) a.flow = (a.flow + dt * (0.06 + 0.5 * target)) % 1
    if (state === "on") {
      a.shown += (mbps - a.shown) * Math.min(1, dt * 5)
      speedEl.textContent = a.shown.toFixed(1)
    }

    const { css, dpr } = size()
    const k = (css / 248) * dpr
    ctx.setTransform(k, 0, 0, k, 0, 0)
    ctx.clearRect(0, 0, 248, 248)
    if (state === "probing") drawComet(a.spin)
    else if (a.frac > 0.002) drawFlow(a.frac, a.flow)
    else if (state === "off") {
      a.frac = 0
      raf = 0
      return
    }
    raf = requestAnimationFrame(frame)
  }

  function run() {
    if (raf) return
    last = performance.now()
    raf = requestAnimationFrame(frame)
  }

  function render() {
    el.dataset.state = state
    el.setAttribute("aria-pressed", String(state !== "off"))
    el.setAttribute("aria-label", t(state === "off" ? "startLabel" : "stopLabel"))
    offView.hidden = state === "on"
    onView.hidden = state !== "on"
    label.textContent = state === "probing" ? t("finding") : lang === "en" ? EN["ring.start"] : label.dataset.zh ?? "开始加速"
    note.textContent = state === "off" ? (lang === "en" ? EN["stage.idle"] : note.dataset.zh) : t(state)
  }

  function set(next) {
    state = next
    clearTimeout(probeTimer)
    clearInterval(rateTimer)
    if (state === "probing") probeTimer = setTimeout(() => set("on"), 1200)
    if (state === "on") {
      // Simulated: ramps up to a plausible home-broadband rate and wobbles around it
      base = 28 + Math.random() * 14
      mbps = base * 0.35
      a.shown = 0
      rateTimer = setInterval(() => {
        base += (Math.random() - 0.5) * 1.5
        mbps += (base - mbps) * 0.45 + (Math.random() - 0.5) * 3
      }, 500)
    }
    if (state === "off") mbps = 0
    render()
    run()
  }

  el.addEventListener("click", () => set(state === "off" ? "probing" : "off"))
  addEventListener("resize", () => !raf && size())

  return { relabel: render }
})()

applyLanguage()
