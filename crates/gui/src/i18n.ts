// UI strings. Two languages only (English and Simplified Chinese); the default follows the
// system: any zh-* locale gets Simplified Chinese, everything else English.

import i18n from "i18next"
import { initReactI18next } from "react-i18next"

export type LangChoice = "auto" | "en" | "zh-Hans"

const STORAGE_KEY = "flacon-lang"

const en = {
  platform: { switch: "Switch", ps: "PlayStation", all: "Both" },
  lockHint: "Stop acceleration to switch platforms",
  ring: {
    start: "Start",
    finding: "Finding the fastest nodes…",
    accelerating: "Accelerating",
    idle: "Waiting for downloads",
    stop: "Click to stop",
    startLabel: "Start acceleration",
    stopLabel: "Stop acceleration",
  },
  status: {
    off: "Acceleration is off",
    idle: "Ready. Start the download on your console.",
    active: "Console downloads are going through the fastest nodes",
  },
  setup: {
    title: "Console setup",
    server: "Server",
    port: "Port",
    copy: "Copy",
    copied: "Copied",
    howTo: "How to set up my console",
    hideHow: "Hide steps",
    noHost: "Connect this computer to the same network as your console",
    steps: {
      switch:
        "<b>Switch / Switch 2</b>: System Settings → Internet → Internet Settings → your network → Change Settings → Proxy Settings: <b>On</b>, then enter the server and port above.",
      ps5: "<b>PS5</b>: Settings → Network → Settings → Set Up Internet Connection → your network → Options → Advanced Settings → Proxy Server: <b>Use</b>.",
      ps4: "<b>PS4</b>: Settings → Network → Set Up Internet Connection → Custom → Proxy Server: <b>Use</b>.",
    },
  },
  details: {
    title: "Details",
    nodes: "Selected nodes",
    systemDns: "System DNS",
    downloaded: "Downloaded",
    peak: "Peak",
    connections: "Connections",
    tun: "Proxy software (TUN mode) detected. Downloads go around it through {{iface}}; other traffic follows its rules.",
    tunNoBypass:
      "Proxy software (TUN mode) detected. Downloads go through it because “Go around proxy software” is off.",
  },
  groups: {
    "switch-atum": "Switch · Games",
    "switch-atumn": "Switch · Content",
    "switch-sun": "Switch · System updates",
    "switch-aqua": "Switch · Metadata",
    "switch2-atum": "Switch 2 · Games",
    "switch2-atumn": "Switch 2 · Content",
    "switch2-sni": "Switch 2 · Updates and metadata",
    "switch2-fastly": "Switch 2 · Games (Fastly)",
    "switch2-cloudfront": "Switch 2 · Games (CloudFront)",
    "ps-gs2": "PS4 · Games",
    "ps-gst": "PS5 · Games",
    "ps4-update": "PS4 · System updates",
    "ps5-update": "PS5 · System updates",
  },
  settings: {
    title: "Settings",
    open: "Settings",
    appearance: "Appearance",
    system: "System",
    light: "Light",
    dark: "Dark",
    language: "Language",
    followSystem: "Follow system",
    port: "Proxy port",
    portHint: "Change it on your console too",
    bypass: "Go around proxy software (TUN)",
    bypassHint: "Recommended",
    network: "Network",
    general: "General",
    launch: "Open at login",
    launchHintMac: "Opens in the menu bar, without a window",
    launchHint: "Opens in the notification area, without a window",
    autoStart: "Auto-accelerate",
    autoStartHint: "Starts accelerating when FlaCon opens",
    keepRunning: "Run in background",
    keepRunningHintMac: "Keeps accelerating; reopen it from the menu bar",
    keepRunningHint: "Keeps accelerating; reopen it from the tray icon",
    hideDock: "Hide Dock icon",
    hideDockHint: "Show FlaCon in the menu bar only",
    locked: "Stop acceleration to change the port or the proxy-software setting",
  },
  tray: {
    open: "Open FlaCon",
    start: "Start accelerating",
    stop: "Stop accelerating",
    quit: "Quit FlaCon",
    quitShort: "Quit",
    on: "FlaCon: accelerating",
  },
  quit: {
    title: "Quit FlaCon?",
    message:
      "Acceleration will stop. Consoles using FlaCon as their proxy can't go online until you open FlaCon again or turn the proxy off on the console.",
    ok: "Quit",
    cancel: "Cancel",
  },
  update: {
    available: "New version {{version}}",
    confirm: "Updating stops acceleration. Click again",
    downloading: "Downloading…",
    progress: "Downloading {{pct}}%",
    failed: "Update failed. Try again",
    permission: "Allow installs in Settings, then tap again",
    openSite: "Download it from flacon.top",
  },
  errors: {
    port_in_use: "Port {{port}} is used by another program. Pick another proxy port in Settings.",
    listen_failed: "Couldn't listen on port {{port}}. Pick another proxy port in Settings.",
    invalid_port: "Enter a port from 1 to 65535.",
    other: "Something went wrong: {{detail}}",
  },
}

type Strings = typeof en

const zhHans: Strings = {
  platform: { switch: "Switch", ps: "PlayStation", all: "全部" },
  lockHint: "停止加速后可切换平台",
  ring: {
    start: "开始加速",
    finding: "正在寻找最快节点…",
    accelerating: "加速中",
    idle: "等待下载",
    stop: "点击停止",
    startLabel: "开始加速",
    stopLabel: "停止加速",
  },
  status: {
    off: "加速已关闭",
    idle: "已就绪，现在可以在主机上开始下载",
    active: "主机下载正在走最快的节点",
  },
  setup: {
    title: "主机设置",
    server: "服务器",
    port: "端口",
    copy: "复制",
    copied: "已复制",
    howTo: "如何设置我的主机",
    hideHow: "收起步骤",
    noHost: "请把这台电脑连到和主机相同的网络",
    steps: {
      switch:
        "<b>Switch / Switch 2</b>：设置 → 互联网 → 互联网设置 → 当前网络 → 更改设置 → 代理服务器设置：<b>启用</b>，填入上面的服务器和端口。",
      ps5: "<b>PS5</b>：设定 → 网络 → 设定 → 设定互联网连接 → 选中当前网络按 OPTIONS → 高级设定 → 代理服务器：<b>使用</b>。",
      ps4: "<b>PS4</b>：设定 → 网络 → 设定互联网连接 → 定制 → 代理服务器：<b>使用</b>。",
    },
  },
  details: {
    title: "详细信息",
    nodes: "已选节点",
    systemDns: "系统 DNS",
    downloaded: "已下载",
    peak: "峰值",
    connections: "连接数",
    tun: "检测到代理软件（TUN 模式）。下载会经 {{iface}} 绕开它，其它流量仍按代理规则走。",
    tunNoBypass: "检测到代理软件（TUN 模式）。由于“绕开代理软件”已关闭，下载会经过它。",
  },
  groups: {
    "switch-atum": "Switch · 游戏下载",
    "switch-atumn": "Switch · 内容下载",
    "switch-sun": "Switch · 系统更新",
    "switch-aqua": "Switch · 元数据",
    "switch2-atum": "Switch 2 · 游戏下载",
    "switch2-atumn": "Switch 2 · 内容下载",
    "switch2-sni": "Switch 2 · 系统更新和元数据",
    "switch2-fastly": "Switch 2 · 游戏下载（Fastly）",
    "switch2-cloudfront": "Switch 2 · 游戏下载（CloudFront）",
    "ps-gs2": "PS4 · 游戏下载",
    "ps-gst": "PS5 · 游戏下载",
    "ps4-update": "PS4 · 系统更新",
    "ps5-update": "PS5 · 系统更新",
  },
  settings: {
    title: "设置",
    open: "设置",
    appearance: "外观",
    system: "跟随系统",
    light: "浅色",
    dark: "深色",
    language: "语言",
    followSystem: "跟随系统",
    port: "代理端口",
    portHint: "主机上也要改成同样的端口",
    bypass: "绕开代理软件（TUN）",
    bypassHint: "建议开启",
    network: "网络",
    general: "通用",
    launch: "开机启动",
    launchHintMac: "登录后在菜单栏打开，不弹出窗口",
    launchHint: "登录后在通知区域打开，不弹出窗口",
    autoStart: "自动加速",
    autoStartHint: "打开后自动开始加速",
    keepRunning: "后台运行",
    keepRunningHintMac: "关闭窗口后继续加速，可从菜单栏图标重新打开",
    keepRunningHint: "关闭窗口后继续加速，可从托盘图标重新打开",
    hideDock: "隐藏程序坞图标",
    hideDockHint: "只在菜单栏显示 FlaCon",
    locked: "停止加速后才能修改端口和绕开代理软件的设置",
  },
  tray: {
    open: "打开 FlaCon",
    start: "开始加速",
    stop: "停止加速",
    quit: "退出 FlaCon",
    quitShort: "退出",
    on: "FlaCon：加速中",
  },
  quit: {
    title: "要退出 FlaCon 吗？",
    message: "加速会停止。在重新打开 FlaCon 或在主机上关闭代理之前，设置了代理的主机将无法联网。",
    ok: "退出",
    cancel: "取消",
  },
  update: {
    available: "新版本 {{version}}",
    confirm: "更新会停止加速，再点一次",
    downloading: "正在下载…",
    progress: "正在下载 {{pct}}%",
    failed: "更新失败，点击重试",
    permission: "请在设置里允许安装应用，再点一次",
    openSite: "前往 flacon.top 下载",
  },
  errors: {
    port_in_use: "端口 {{port}} 被其它程序占用，请在设置里换一个代理端口。",
    listen_failed: "无法监听端口 {{port}}，请在设置里换一个代理端口。",
    invalid_port: "请输入 1 到 65535 之间的端口。",
    other: "出错了：{{detail}}",
  },
}

export function systemLanguage(): "en" | "zh-Hans" {
  const langs = navigator.languages?.length ? navigator.languages : [navigator.language]
  return langs.some((l) => /^zh/i.test(l)) ? "zh-Hans" : "en"
}

export function storedLangChoice(): LangChoice {
  try {
    const v = localStorage.getItem(STORAGE_KEY)
    if (v === "en" || v === "zh-Hans" || v === "auto") return v
  } catch {
    // Storage unavailable: fall back to the system language
  }
  return "auto"
}

/** Re-applies the saved choice (another window may have changed it). */
export function applyStoredLanguage() {
  applyLanguage(storedLangChoice())
}

export function setLangChoice(choice: LangChoice) {
  try {
    localStorage.setItem(STORAGE_KEY, choice)
  } catch {
    // Not persisted; still applied for this run
  }
  applyLanguage(choice)
}

function applyLanguage(choice: LangChoice) {
  const lang = choice === "auto" ? systemLanguage() : choice
  document.documentElement.lang = lang === "zh-Hans" ? "zh-CN" : "en"
  void i18n.changeLanguage(lang)
}

void i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, "zh-Hans": { translation: zhHans } },
  lng: (() => {
    const c = storedLangChoice()
    return c === "auto" ? systemLanguage() : c
  })(),
  fallbackLng: "en",
  interpolation: { escapeValue: false },
  returnNull: false,
})
document.documentElement.lang = i18n.language === "zh-Hans" ? "zh-CN" : "en"

// Follow system language changes while "Follow system" is chosen
window.addEventListener("languagechange", () => {
  if (storedLangChoice() === "auto") applyLanguage("auto")
})

export default i18n
