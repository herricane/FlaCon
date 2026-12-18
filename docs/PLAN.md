# FlaCon (Flash Console) 开发计划

## 目标
纯本地运行的主机下载加速工具。在局域网设备上测速选出厂商**官方** CDN 的最优边缘节点，让主机经本地 HTTP 代理连到该节点。只选路：不解密、不篡改、无自有服务器、不上报数据。

## 范围
| 项 | 一期 | 后续 |
|---|---|---|
| 主机 | Switch → PS4/PS5 | Xbox（DNS 模式，暂不做） |
| 接入方式 | HTTP 代理（CONNECT 透传 + 明文 HTTP 转发） | DNS 模式 |
| 终端 | 桌面 CLI（Win/Mac/Linux）、桌面 GUI（Tauri 2，含菜单栏 / 托盘，已完成）、Android（Capacitor 复用 React 界面 + uniffi，已完成，真机待测） | — |
| 不做 | iOS、UDP 联机加速、MITM | — |
| 语言 | 代码、注释、日志/CLI 输出、README 用英文（中文 README 见 `README.zh-CN.md`，两者同步更新）；开发计划用中文 | GUI 中英双语，默认跟随系统语言，可手动切换 |
| 运行环境 | 假定运行 FlaCon 的设备**没有**开启系统代理 / TUN 虚拟网卡类软件 | 高阶功能：与代理软件共存（见下） |

### 后续高阶功能：与代理软件共存
许多用户会在电脑或手机上开启系统代理、TUN 虚拟网卡（Clash/Surge 等），甚至同时开启。此时：
- DNS（系统解析和发往公共 DNS 的 UDP 53）会被劫持成 fake-IP（198.18.0.0/15）；
- FlaCon 的出站连接会被 TUN 接管，TCP 建连由本机协议栈直接应答，测速失真，实际下载路径由代理规则决定。

已实现（`crates/core/src/netenv.rs`，2026-12-09）：

**系统代理**
- FlaCon 不读系统代理设置，自身连接不受影响，无需处理。

**TUN 检测**
- 枚举网卡，排除点对点、198.18.0.0/15、名字像虚拟网卡的（utun/tun/wg/Meta/Clash/sing-box/wintun 等），剩下的作为物理网卡候选。
- 再看发往几个目的地址（223.5.5.5、Akamai、CloudFront、8.8.8.8）时系统选的源地址。只要有一个不属于物理网卡，就判定为 TUN / VPN。分流规则常让国内地址直连、海外走 TUN，所以要多查几个目的地址。

**绕开方式**
- 测速、DoH 节点发现、连优选节点这三类连接，都绑定物理网卡：macOS `IP_BOUND_IF`、Linux `SO_BINDTOIFINDEX`、Windows `IP_UNICAST_IF`。
- 其它域名和系统 DNS 回退照旧走 TUN，因为 TUN 下系统 DNS 返回的是 fake-IP，只有代理软件能路由，用户的代理规则也照样生效。
- 横幅显示物理网卡的局域网 IP（原来按路由取到的是 TUN 地址）。
- 配置项：`network.bypass_tun`（默认开）、`network.interface`（手动指定网卡）。

**实测（macOS + Clash TUN，fake-IP）**
- 不绕开时，建连全部 0ms，各节点握手都约 90ms，没有区分度。
- 绕开后，建连 23ms、总延迟 55ms，各节点区分正常。
- 下载连接的源地址是 en0（192.168.x.x），PS 下载 659～715 Mbps。
- 非加速域名照常走 TUN。

**Windows / Linux**
- 已实现，CI 能编译通过，但还没在真实代理软件下测过。
- Linux 的 `SO_BINDTOIFINDEX` 可能需要 `CAP_NET_RAW`；绑定失败时会提示一次，然后回退为普通连接。

**Android（已实现，见「Android」一节）**
- 代理 App（Clash Meta for Android 等）都基于 `VpnService`，相当于 TUN，没有"系统代理 / TUN"之分。
- 普通 App 不能绑定网卡（`SO_BINDTODEVICE` 需要 `CAP_NET_RAW`）。
- 做法：
  1. 由 App 侧用 `ConnectivityManager` + `NetworkCapabilities.TRANSPORT_VPN` 检测 VPN；
  2. 取底层 Wi-Fi 的 `Network`；
  3. 通过 `netenv::install_socket_hook` 注入回调，对每个出站 socket 调用 `Network.bindSocket`。核心代码不用改。
- 前提是代理 App 允许其它应用绕过它（`allowBypass`）。不允许时，引导用户在代理 App 里把 FlaCon 加入"绕过 / 不代理的应用"。

**以后可选**
- SOCKS5 / HTTP 上游：把非加速流量交给代理软件的端口，供只开系统代理、又希望主机其它流量走代理的用户使用。

## 核心设计
1. **候选 IP 发现**：沿 CNAME 链找到 CDN 权威 DNS，带 EDNS Client Subnet（国内各省/运营商、HK/JP/SG/US）查询，收集边缘节点；内置种子列表兜底（由 GitHub Actions 每周自动更新，见「种子自动更新」）。
   - 实测：带代理工具（Clash/Surge 等 TUN + fake-IP）的机器上，系统 DNS 和发往公共 DNS 的 UDP 53 都会被劫持（返回 198.18.0.0/15）。因此发现走 **DoH**（AliDNS JSON 接口支持 `edns_client_subnet` 参数），并过滤 fake-IP 段。
   - 实现（阶段 2a）：不自己沿 CNAME 找权威 DNS，而是通过公共 DoH（AliDNS、DNSPod，均会把 ECS 转发给权威）带 ECS 查询，效果等同且不受明文 DNS 劫持影响。地区网段见 `data/regions.toml`；`flacon discover --write-seeds` 生成种子。注意 DNSPod 不接受编码成 `%2F` 的网段，且并发高会限流。
   - **Switch 2**（2026-12-09 实测）：下载域名在 `*.p01.lp1.d4c.srv.nintendo.net` 下，证书来自新的私有根证书 Nintendo Root CA G4。游戏下载分布在三家 CDN，主机名带 CDN 代号：`atum-e2e`（及 `atum`）= Akamai、`atum-5a8` = Fastly（公网证书）、`atum-b6f` = CloudFront。由主机选择用哪家；每家只服务自己的主机名，所以只能在同一家 CDN 内优选，不能跨家。广州移动实测：DNS 给的 Fastly 香港节点约 330ms，新加坡节点约 115ms。
   - 同一厂商的不同域名可能落在不同的 CDN 边缘集群（如 Switch 的 atum/sun/aqua 分属 Akamai 不同集群），候选 IP **按组**管理，不跨组混用。
2. **候选校验**：用原域名做 SNI 握手 TLS，证书必须有效；明文 HTTP 域名发带 Host 的 HEAD 请求。
   - 实测：Switch CDN 证书由任天堂私有 CA "Nintendo Class 2 CA - G3" 签发（SAN 含 `*.hac.lp1.d4c.nintendo.net`），需用**内置 CA** 校验证书链，主机名照常校验。
3. **测速打分**：TCP RTT 平滑值 + 丢包惩罚 + Top 5 低频吞吐测试；滞回切换（好 20% 以上才切）；保留主备节点，失败秒切，全部不可用时回退系统解析。
   - 每分钟轻量重测（2026-12-10）：只测当前主备节点和上一轮完整测速的前 10 名，变慢时 1 分钟内换线；完整重测仍每 10 分钟一次，避免每分钟上千次握手。
   - 启动提速：首轮先快速测一次（每个候选 1 次握手、超时 1.2 秒），约 2 秒选出节点、圆环进入加速中；随后立刻完整测一轮（3 次），直接换成最佳节点，不计为切换。
   - 吞吐测试：Switch CDN 下载需要主机的客户端证书（无证书返回 403），无法主动下载测吞吐。改为**被动吞吐**：统计经优选节点的真实大流量连接（≥ 1MB）的下行速率，目前用于展示，后续可纳入打分。对能公开下载测试对象的平台（如 PS）再考虑主动吞吐测试。
   - 实测：TUN 模式下 TCP 建连由本机协议栈直接应答（约 1ms），TCP RTT 失真；同时记录 TCP 建连与 TLS 握手耗时，以**建连 + 握手总耗时**为主要延迟指标。
4. **代理**：HTTP/1.1 绝对 URI 转发（keep-alive / chunked / Range）+ CONNECT 隧道；只有命中的加速域名才走优选 IP，其余正常解析直连。
   - **多平台共存，不需要选模式**：代理按域名分流，Switch 和 PS 的域名互不重叠，同一个 FlaCon 实例可以同时为多台不同主机加速。平台越少，启动测速和节点发现越快，所以 `platforms` 默认只启用 Switch。`flacon run <平台>`（`probe` / `discover` 同样）临时指定本次加速的平台，`all` 表示全部；`flacon config set platforms <平台|all>` 修改默认值。阶段 3 加入 PS 后平台 ID 为 `ps`，启动横幅按启用的平台分别打印各主机的代理设置路径。
5. **域名发现日志**：记录主机访问过的所有域名，用来实测补全域名池。
6. **统计**：原子计数器统计吞吐、连接数、按域名流量、切换次数。
7. **约束**：所有 IO 都有超时；release 体积 < 5MB，内存 < 20MB；代理停止时主机会断网，必须在文档里说明。

## PlayStation 实测（2026-12-09）
- **下载走明文 HTTP**：游戏下载 `gs2.ww.prod.dl.playstation.net`（PS4）、`gst.prod.dl.playstation.net`（PS5），系统更新 `d{us,jp,eu,uk,au,kr,tw}01.ps{4,5}.update.playstation.net`。下载包由主机自己校验签名。
- **多 CDN 按地区调度**：游戏下载经 `*-mf.psn.akadns99.net → *.child.dl.playstation.net` 调度。
  - 大陆 ECS 视角：国内 CDN（acc-edge / bscgslb / rauqa / wtxcdn 等，节点在境内）。
  - 香港：CloudFront 或 Akamai。
  - 日本：Akamai 或 Fastly。
  - 美国：CloudFront 或 GCP。
- **跨厂商可选**：各厂商节点都接受这两个 Host（根路径返回 403/404 即说明已配置），所以按组跨厂商选点。
- **跨运营商分配**：北京联通视角会被分到移动节点（39.13x），这正是测速选点能发挥作用的地方。
- **HTTPS 不加速**：部分国内节点不为 gs2/gst 提供 HTTPS，所以 HTTP 组只对 80 端口加速；同域名的 443 连接走系统解析（`Engine::route` 按组的协议端口判断）。
- **测速指标**：HTTP 节点的 HEAD 响应耗时通常包含回源时间（测速路径无缓存，1~2 秒），不能代表下载速度。因此：
  - HTTP 组按 **TCP 建连耗时**排名；
  - HEAD 只在第一轮发一次，用来确认节点服务该域名。
- **系统更新组**：PS4（Akamai a192.h）、PS5（Akamai a1864.dscw25）各一组。更新列表 `fus01.ps{4,5}.update.playstation.net`（Akamai edgekey）是小文件，暂不加速。
- **国行**：`dcn01.ps{4,5}.update.playstation.net`、`sgst.prod.dl.playstation.net` 走腾讯 EdgeOne，按解析器地理位置调度、不看 ECS，暂不纳入。
- **实测**：
  - 代理下载真实系统更新包（Range 64MB）约 645 Mbps，直连约 600 Mbps；
  - keep-alive 下多次 Range 请求复用同一连接。
- **主动吞吐测试**：PS 内容不需要客户端证书，后续可以用真实流量里见到的下载 URL（或系统更新包）对 Top N 节点做 Range 下载测速。
  - 实验（2026-12-09，移动宽带，PS4 更新包，每节点 32MB）：
    - 延迟 21～25ms 的节点：544～608 Mbps；
    - 53～54ms：213～276 Mbps；
    - 85～105ms：151～181 Mbps；
    - 约 274ms：7～33 Mbps。
  - 结论：延迟排名与吞吐排名基本一致，暂不实现主动测速。
  - 后续：等真机数据（`status` 里的被动吞吐）显示"低延迟节点实际很慢"（如晚高峰拥塞）时再做。

## 工程结构
```
crates/core   config / matcher / discovery / prober / selector / proxy / upstream / stats / engine
crates/cli    clap：run / probe / discover / status
data/         platforms.toml（域名池）、seeds.json（种子 IP）
```
`crates/ffi` 一遍 uniffi 把 `flacon-core` 暴露给 Android；`crates/gui` 一套 React 界面同时供 Tauri 桌面和 Capacitor 安卓外壳使用（`crates/gui/android`）。

## 阶段
发布流程已提前搭好：推送 `v*` 标签后 GitHub Actions 自动构建并发布到 Releases（`-alpha` 等带横线的版本标为预发布）：
- 命令行：macOS（universal）、Windows、Linux（musl 静态）二进制；
- 桌面版：macOS universal `.dmg`、Windows NSIS `-setup.exe`、Ubuntu / Debian `.deb`（不做 AppImage 和 `.msi`）；
- 安卓版：用仓库里固定的预览签名密钥（`crates/gui/android/app/flacon-preview.p12`，仅用于预览，不进应用商店）签名的 APK（`assembleDebug`），GitHub Releases 和官网都提供（alpha.16 起官网下载区与安卓端首屏直接给 APK）。

启动时各组并行测速，约 3 秒全部选点完成。

| 阶段 | 内容 | 验收 | 状态 |
|---|---|---|---|
| 0 | workspace、release 体积优化、tracing、CI | 能编译出空壳 CLI | ✅ |
| 1 | config + matcher + 种子 + TCP/TLS 测速 + selector + 代理 + stats + `run`/`probe` + 域名发现日志 | `curl -x` 命中最优 IP 且证书正常；**Switch 真机下载对比** | 功能完成，真机对比待测 |
| 2 | ECS 发现、吞吐测试、定时调度、滞回、故障切换、降级 | `discover` 列出多地区节点；模拟故障能自动切换 | ✅ |
| 3 | PS 域名池（平台 ID `ps`）、明文 HTTP keep-alive、HTTP 组按建连测速；SOCKS5 上游挪到“与代理软件共存”高阶功能 | PS 真机实测 | 功能完成，真机待测 |
| 4 | Tauri 桌面 GUI | Win/Mac 启停、实时状态 | macOS 已实测；Windows / Ubuntu 待测 |
| 4.5 | 官网、自动更新、种子自动更新、菜单栏 / 托盘 | 见下面各节 | 官网 ✅、种子自动更新 ✅、自动更新 ✅（alpha.6 → alpha.7 实测成功），菜单栏 / 托盘 ✅（2026-12-10，见「菜单栏 / 托盘」） |
| 5 | uniffi + Android（Capacitor 复用 React 界面、前台服务、通知栏停止） | 真机联调 | APK 可构建，已装上手机（alpha.15），C 组待测 |
| 6 | 远程配置 + 镜像、合规声明、安装包 | 正式版 GitHub Release | 远程配置 ✅（2026-12-10，见「远程配置」）；其余未开始（不做签名公证，见「决定」）。前置：A、B、C 三组测试通过 |

## 待测试（真机，2026-12-09 起）

功能都已实现，只差真实环境验证。测完把 `[ ]` 改成 `[x]`，发现的问题直接写在该项下面；结果记到本节末尾的表里，方便以后回看。

### 进 beta 的门槛

A1、A2、B1、B2、C1、C2 全部通过，就打 `0.2.0-beta.1`。D 组不阻塞 beta，但每次发版顺手过一遍。

### A. 主机加速效果

对比方法见 README 的「How do I measure whether it helps?」：主机不显示可靠速度，所以比**同一个游戏的下载耗时**，开 / 关交替 3～4 次，单次不算数（网速随时段波动，CDN 第二次可能已有缓存）。

- [ ] **A1 Switch / Switch 2**
  挑一个几 GB 的游戏，删掉（不删存档）后交替开关代理下载，每次计时。桌面版结束后看 `flacon.log`（选中了哪些节点、每次 ≥ 1 MB 下载的节点和速度、下载中每 30 秒的平均速度）。
  - 域名日志里的下载域名要落在 `switch-*` / `switch2-*` 组，否则说明域名池有漏。
  - Switch 2 的游戏下载可能走 Akamai / Fastly / CloudFront 任一家，alpha.9 起全部支持；alpha.14 起桌面版写 `flacon.log`。
- [ ] **A2 PS4 / PS5**
  连上代理，下载一个几 GB 的游戏或系统更新包。
  - 连接测试能否通过；域名日志里下载域名有没有进 `ps-*` 组；`flacon status` 里 accelerated 有没有涨。
  - 组显示为 `-` 的域名就是没进池子的，记下来补进 `data/platforms.toml`。
  - 这是风险最大的一项：PS 支持至今没在任何真机上验证过，域名列表可能不全。

### B. 桌面版

- [ ] **B1 Windows 10 / 11**
  安装（SmartScreen → 更多信息 → 仍要运行）、首次启动的防火墙提示（允许专用网络）、开始 / 停止、圆环的速度、关窗口后托盘仍在、重新打开唤出已运行的实例而不是开第二个、展开 / 收起「详细信息」时窗口高度。
- [ ] **B2 Ubuntu / Debian**
  `sudo apt install ./FlaCon-<版本>-linux-amd64.deb`，从应用列表启动；开始 / 停止；主机能否连上；展开 / 收起「详细信息」时窗口高度能不能跟着变（GTK 下不可调大小窗口的 `setSize` 没验证过）；托盘菜单。
- [ ] **B3 设置里的几个开关**（alpha.9 起）
  后台运行（关窗口后程序坞 / 托盘图标仍在、点击可恢复）、自动加速、开机启动（后台打开、不弹窗）、加速中 Cmd+Q 的确认框。

### C. Android

- [ ] **C1 安装与基本加速**
  `adb install -r FlaCon-<版本>-android.apk`，或把文件拷到手机、允许未知来源安装。
  - 首次启动的通知权限弹窗：拒绝之后开始加速会怎样（前台服务没有通知就起不来）。
  - 界面与桌面版是否一致：圆环、主机设置、复制按钮、深浅色、状态栏图标。
  - 手机与主机同一 Wi-Fi 时，主机能否连上。
- [ ] **C2 后台与 VPN**
  关掉界面、切到别的 App、锁屏之后加速是否继续（通知栏常驻、里面的「停止」生效）；手机开着 Clash 等代理 App 时，把 FlaCon 加进它的「绕过 / 不代理的应用」后能否真的绕开；国产 ROM 的省电策略会不会把它杀掉。

### D. 回归（不阻塞发版）

- [ ] **D1 TUN 绕开（Windows / Linux）**
  已实现、CI 能编译，但没在真实代理软件下测过。Linux 的 `SO_BINDTOIFINDEX` 可能需要 `CAP_NET_RAW`，绑定失败时会提示一次并回退为普通连接。
- [ ] **D2 自动更新**
  跨两个版本验证一次升级（上一个版本装好 → 新版本发布 → 底栏出现新版本 → 下载、安装、重启）。

### 结果记录

| 日期 | 项目 | 结果 |
|---|---|---|
| 2026-12-10 | A1 Switch 2《守望先锋》 | 走 `switch2-atum`（Akamai），约 20+ MB/s（Wi-Fi，千兆宽带），缺不开代理的对照 |
| 2026-12-14 | A1 Switch 2《守望先锋》（alpha.15） | 走 `switch2-atum`（Akamai），节点 23.200.143.11，5 路并发，稳定阶段每 30 秒平均 23.0～23.6 MB/s；开头首轮完整发现期间有一次降到 14.5 MB/s。仍缺不开代理的对照 |

## 官网（已上线，2026-12-09）
- 地址 https://flacon.top （也有 www）。域名在腾讯云购买，DNS 托管在 Cloudflare，网站放在 Cloudflare Pages（项目名 `flacon`）。国内不翻墙实测：电脑、手机、微信内均可打开和下载。
- `website/` 是纯静态页面，没有构建步骤：默认中文，可切英文；颜色模式有跟随系统 / 浅色 / 深色。首屏圆环、「主机设置」卡片、设置页按桌面版的字体、配色和布局仿制。安卓手机访问时首屏按钮直接下载 APK；其他手机（iPhone 等）提示用电脑或安卓手机打开并可复制网址；微信内提示「在浏览器打开」。
- 部署：`.github/workflows/website.yml` 在网站改动、每次发版后（或手动）运行，把最新版本的桌面安装包和安卓 APK 复制到 `/dl/` 并生成 `release.js`（版本、文件名、大小）。安装包都小于 Pages 单文件 25 MiB 的上限，所以不用 R2，下载也不依赖 GitHub。密钥：`CLOUDFLARE_API_TOKEN`（只需 Cloudflare Pages: Edit）、`CLOUDFLARE_ACCOUNT_ID`。
- 访问统计：用 Cloudflare Web Analytics（不用 cookie，免费），在 Pages 项目里开启。只统计官网访问，与 App「不上报数据」无关。

## 自动更新（已上线，2026-12-09 实测 alpha.6 → alpha.7 升级成功）
用 Tauri updater 插件。版本清单 `latest.json` 和更新包都放在 flacon.top，国内可直接访问。
- **签名**：updater 用自己的密钥对（minisign）校验更新包，不需要苹果 / 微软证书。私钥存为 GitHub 密钥 `TAURI_SIGNING_PRIVATE_KEY`，并在本地备份；私钥丢失后，已安装的版本就再也收不到更新。
- **产物**：发版时同时生成 macOS 的 `.app.tar.gz` 和 Windows 的 `-setup.exe`，以及各自的 `.sig`。官网工作流据此生成 `/update/latest.json`。macOS universal 包同时填 `darwin-aarch64` 和 `darwin-x86_64`。
- **Linux**：updater 只支持 AppImage，不支持 `.deb`，所以 Ubuntu 上只提示有新版本，并打开官网下载。
- **Android**：拉取 `latest.json`，有新版本时底栏显示「新版本 vX」；点击后由原生代码（`FlaConPlugin.installUpdate`）下载 `/dl/FlaCon-vX-android.apk` 并调起系统安装器，用户确认安装即可，不跳浏览器。首次需要授予「安装未知应用」权限，插件会先跳到系统设置页，授权后再点一次即可。签名已固定为仓库里的 `flacon-preview.p12`，从下一个版本起可覆盖安装（alpha.16 及更早是 CI 每次新生成的 debug 密钥，需卸载一次）。
- **交互**：启动时检查一次，之后每 6 小时检查一次，失败时静默。有新版本时，底栏版本号旁出现「新版本 vX」。点击后下载（显示进度）、安装并重启。正在加速时第一次点击只提示「更新会停止加速，再点一次」，确认后先停止加速再下载。Linux 上点击则打开官网。
- **本地打包**：打安装包需要设置 `TAURI_SIGNING_PRIVATE_KEY`（见 `crates/gui/README.md`）；没有私钥时可以关掉 updater 产物再打包。
- 第一个带自动更新的版本（alpha.6）发布后，要等到下一个版本发布，才能端到端验证升级。

## 种子自动更新（已上线，2026-12-09）
- **种子是什么**：`data/seeds.json` 是各加速组**已知 CDN 节点 IP** 的列表，编译进程序，作为候选节点的来源之一。另外两个来源是系统 DNS，以及每次启动时实时运行的多地区节点发现（DoH + ECS）。
- **和加速域名列表的区别**：加速域名列表是 `data/platforms.toml`，决定**哪些域名**要加速、怎么分组。种子决定的是这些域名**有哪些节点 IP** 可以测。两者不是一回事，但现在都通过「远程配置」在线下发。
- **做法**：GitHub Actions 每周运行一次 `flacon discover all --write-seeds data/seeds.json`。如果每组都找到了节点、数量也没有骤降，就提交到 main。下一个发布的版本会带上更新后的种子。
- **怎么到达用户**：种子提交后，工作流触发官网部署，新种子随远程配置发布；App 下次开始加速时生效（见「远程配置」）。正在进行的加速不受影响，没网时用缓存或内置的那份。

## 远程配置（已实现，2026-12-10）
加速域名列表、种子和 CA 证书在线更新，不用发新版本（例：Switch 2 新增 CDN 主机名）。
- **发布**：官网工作流把 `data/platforms.toml`、`data/seeds.json`、`data/certs/*.pem` 打成一个包，发布到 `https://flacon.top/config/v1.json`，`generated` 取最后一次改动 `data/` 的提交时间。`data/` 变动、每周种子刷新后都会重新部署。
- **签名**：和自动更新用同一把密钥（`tauri signer sign`），App 内置公钥校验，网站被篡改也无法下发假配置。
- **App 侧**：桌面版启动时和每 6 小时在后台拉取，命令行 `flacon run` 启动前最多等 5 秒。校验通过且比缓存新才写入缓存（配置目录下 `remote-config.json` + `.sig`），下次开始加速时生效。缓存无效、格式不认识（`schema` 不是 1）或拉取失败时，用内置数据。
- **例外**：用户自定义了 catalog / seeds 文件时用自定义的；`flacon discover` 永远用内置数据（它生成的种子要和仓库里的域名列表对应）；debug 构建默认不用远程配置（`remote_config = false`），方便开发时修改 `data/`。
- **兼容**：远程配置里的 `platforms.toml` 如果用了老版本不认识的字段，老版本解析失败后退回内置数据，不会出错。改格式时把 `schema` 加一。

## Android（已实现，alpha.15 起装机，真机待测）
- 实现：`crates/gui/android` 是 Capacitor 外壳，WebView 里跑同一套 React 界面；`crates/ffi` 用 uniffi 把 `flacon-core` 暴露给 Kotlin（`FlaConPlugin.kt`），JS 侧在 `crates/gui/src/lib/api.ts` 按 `Capacitor.getPlatform()` 切换实现。
- 加速跑在前台服务里（`ProxyService`），关掉界面或切走不会停；通知栏有「停止」按钮，状态栏用小图标。
- 绕开代理 App（VPN）用 `install_socket_hook`：Kotlin 侧检测 VPN 并取底层 Wi-Fi 的 `Network`，对每个出站 socket 调 `Network.bindSocket`（见「后续高阶功能」）。
- 图标与启动画面：自适应图标（`mipmap-anydpi-v26`）和旧式各密度图标、以及 splash 都由 `crates/gui/android/make_icons.py` 从 `crates/gui/app_icon.png` 生成（alpha.16 起替换掉 Capacitor 模板图标）。
- 版本与更新：底栏版本号来自 `Cargo.toml`；更新检查走官网 `latest.json`，有新版本时底栏显示「新版本 vX」，点击后 App 内下载 APK 并调起系统安装器（`FlaConPlugin.installUpdate`，`FileProvider` + `REQUEST_INSTALL_PACKAGES`；未授权时跳到「安装未知应用」设置页）。签名固定在仓库的 `flacon-preview.p12`（预览用，公开密钥，不进商店），所以新版本能直接覆盖旧版本；alpha.16 及更早的 APK 是 CI 临时 debug 密钥签的，升级到第一个固定签名版本前要卸载一次。
- 真机测试项见「待测试」C 组。

## 菜单栏 / 托盘（已实现，2026-12-10）
参考 Magpie 的交互：常驻菜单栏 / 托盘，左键弹出简化面板，右键打开菜单。
- **图标**：圆环，中间一道闪电。未加速时是间隔明显的虚线圆环，加速中是实线圆环。macOS 用模板图（跟随菜单栏深浅色）；Windows / Linux 未加速为灰色、加速中为青色。
- **简化面板**（左键）：圆环（开始 / 停止、实时速度、每秒刷新）、服务器和端口（不带复制按钮：要在主机上手动输入，复制没用）、「打开 FlaCon」「退出」。macOS 是贴在图标下方的半透明圆角小窗，Windows 弹在任务栏图标上方。点别处、Esc、右键图标都会收起。
- **右键菜单**：打开 FlaCon、开始 / 停止加速（文字随状态变化）、退出 FlaCon。菜单文字跟随 App 语言。从菜单开始加速失败时，打开主窗口显示错误。
- **关窗口即退出**（「后台运行」关闭时）：主窗口被关闭后整个 App 退出。alpha.10 的 bug：隐藏的面板窗口让 App 留在菜单栏，但主窗口已销毁，菜单、面板、程序坞都打不开；alpha.11 修复。
- **设置面板**最高占窗口的 3/4，标题固定，内容在面板里滚动，所以窗口不再为它保留最小高度。
- **完整界面**：现在的主窗口。「后台运行」开启时（默认），关闭主窗口只是隐藏，加速不中断，从图标（macOS 也可以点程序坞图标）重新打开。三个入口（主窗口、面板、菜单）的开始 / 停止实时同步。
- **隐藏程序坞图标**（仅 macOS，设置 → 通用，默认关闭）：只在菜单栏显示。存在配置目录的 `gui.json`，启动时就生效。
- **开机启动**：现在所有平台都在后台打开（只有菜单栏 / 托盘图标，不弹窗口）。
- **单实例**：再次打开 FlaCon（开始菜单、启动器）会唤出已在运行的那个，不会开第二个。
- **Linux**：托盘只能弹菜单（左键也是），没有面板。GNOME 需要 AppIndicator 扩展（Ubuntu 自带）；`.deb` 依赖 `libayatana-appindicator3-1`（Tauri 启用托盘后自动加上）。没有托盘的桌面环境里，关窗口后可以再次打开 FlaCon 唤出窗口。
- 实现：Tauri 2 `tray-icon`（`src-tauri/src/tray.rs`）+ 第二个 webview 窗口 `mini`（同一前端，按窗口 label 显示 `mini-panel.tsx`）。macOS 的半透明效果需要 `macOSPrivateApi`（不上架 App Store，没有影响）。

## 推广（测试完成后）
- 分享卡片图（1200×630，og:image）、小红书和 X 的截图与十几秒的演示录屏。
- 有了真机对比数据后，在官网首屏和推广文案中写上实测提升，而不是只写形容词。

## 决定
- **不做** macOS 签名公证、Windows 代码签名。首次打开的提示在 README 和官网里写清楚。
- **暂不做**反馈渠道（邮箱 / 群）。官网先只链接 GitHub Issues。
- 官网访问统计用 Cloudflare Web Analytics。
