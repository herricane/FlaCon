<div align="center">
  <img src="crates/gui/app-icon.png" width="112" alt="FlaCon 图标">
  <h1>FlaCon</h1>
  <p><b>用离你最快的官方 CDN 节点，加速游戏主机下载。<br>完全在你自己的电脑上运行。</b></p>
  <p><a href="https://flacon.top"><b>flacon.top</b></a> · <a href="README.md">English</a> · 简体中文</p>
  <a href="https://github.com/herricane/FlaCon/releases"><img src="https://img.shields.io/github/v/release/herricane/FlaCon?include_prereleases&label=version&style=flat-square" alt="版本"></a>
  <a href="https://github.com/herricane/FlaCon/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/herricane/FlaCon/ci.yml?branch=main&label=CI&style=flat-square" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square" alt="许可证"></a>
</div>

<p align="center">
  <img src="docs/img/app-zh.png" alt="FlaCon 桌面版的浅色和深色界面" width="760">
</p>

> [!WARNING]
> **FlaCon 停止后，主机会断网。** 不用的时候，请把主机的代理服务器设置关掉。

## 特性

- **自动选最快的节点**：在你的电脑上给主机厂商**官方** CDN 的边缘节点测速，把下载引到最快的那个，并随网络变化持续重新评估。
- **只选路**：不解密、不篡改、不缓存，下载的内容仍由主机自己校验。见[安全与隐私](#安全与隐私)。
- **纯本地**：没有自建服务器，不用注册账号，不上传任何数据。
- **Switch 和 PlayStation**：支持 Nintendo Switch 和 Switch 2，以及 PS4 / PS5（预览，尚未在真机上测试）。
- **桌面版和命令行**：一键操作的桌面 App（macOS、Windows、Ubuntu / Debian），以及使用同一套引擎的命令行程序。
- **不用关代理软件**：Clash、Surge 等可以照常开着，TUN 模式也没问题。见[代理软件](#代理软件)。

## 快速开始

你需要一台和主机在**同一个局域网**里的电脑（macOS、Windows 或 Linux），下载期间保持开机。"同一个局域网"指接在同一台路由器上：电脑插网线、主机连 Wi-Fi 也可以。但**访客网络**或开了 **AP 隔离**的 Wi-Fi 不行，那样设备之间互相访问不到。

### 1. 安装

从官网 [flacon.top](https://flacon.top) 或 [Releases](https://github.com/herricane/FlaCon/releases) 下载桌面版：

| 系统 | 文件 | 第一次打开 |
|---|---|---|
| macOS（Apple 芯片和 Intel 通用） | `FlaCon-<版本>-macos-universal.dmg` | 把 FlaCon 拖进"应用程序"。App 还没有经过苹果公证，第一次打开会被拦下：到 系统设置 → 隐私与安全性，点 **仍要打开**（只需一次）。 |
| Windows 10 / 11 | `FlaCon-<版本>-windows-x86_64-setup.exe` | 如果 SmartScreen 提示"Windows 已保护你的电脑"，点 **更多信息 → 仍要运行**。系统里没有 Microsoft Edge WebView2 时安装程序会自动下载（Windows 11 自带）。 |
| Ubuntu / Debian（x86_64） | `FlaCon-<版本>-linux-amd64.deb` | `sudo apt install ./FlaCon-<版本>-linux-amd64.deb`，然后在应用列表里打开 FlaCon。 |

更喜欢用终端？见[命令行](#命令行)。

### 2. 开始加速

1. 打开 FlaCon，选择你的主机：**Switch**、**PlayStation** 或 **全部**。
2. 点中间的大圆环。FlaCon 会在几秒内找到最快的节点，然后实时显示下载速度。
3. 如果系统询问是否允许 FlaCon 接受传入网络连接，请选**允许**（Windows 上允许"专用网络"），否则主机连不上。

圆环下方的**主机设置**里显示了主机上要填的**服务器**和**端口**，带**复制**按钮。

关闭窗口不会停止加速：FlaCon 会继续在菜单栏（macOS）或通知区域（Windows、Linux）运行。点击图标弹出小面板，里面有圆环和服务器地址；右键图标可以打开窗口、开始 / 停止加速或退出。在**设置 → 通用**里可以改成关闭窗口即退出；macOS 上还可以隐藏程序坞图标。

### 3. 在主机上设置代理

填入 App 里显示的服务器和端口。App 里的**如何设置我的主机**也列出了下面这些步骤，并填好了你的服务器和端口。

**Switch / Switch 2**
1. 设置 → 互联网 → 互联网设置 → 选中当前网络 → **更改设置**。
2. **代理服务器设置：启用**。服务器：App 里的服务器（例如 `192.168.1.23`）。端口：App 里的端口（默认 `8080`）。认证：不使用。
3. **保存**，然后做一次**连接测试**，能连上就说明代理通了。

**PS5**：设定 → 网络 → 设定 → 设定互联网连接 → 选中当前网络后按 **OPTIONS** 键 → **高级设定** → 代理服务器：**使用**，填入服务器和端口。

**PS4**：设定 → 网络 → 设定互联网连接 → 使用 Wi-Fi / 使用 LAN 连接线 → **定制**。其它选项保持"自动 / 不指定 / 不使用"，到**代理服务器**时选**使用**，填入服务器和端口。

之后在主机上照常下载就行。

### 4. 停止

再点一下圆环（或用菜单栏 / 托盘图标），然后**把主机的代理服务器设置关掉**。

## 安全与隐私

FlaCon 只决定主机的下载**从哪里来**，从不改变下载的**内容**。

- **HTTPS 原样转发。** FlaCon 读不到也改不了其中的内容，服务器证书仍由主机自己校验，和平时一样。
- **只用真正的官方节点。** 对 Switch 和 Switch 2，每个候选节点都必须出示由任天堂 CA 签发、对应真实域名的证书，否则直接丢弃。
- **PlayStation 的下载**走明文 HTTP，但主机会校验每个下载包的签名，节点无法塞进被修改过的内容。
- **数据不出你的电脑。** 没有 FlaCon 服务器，也没有统计上报。FlaCon 只会连接它测速的 CDN 节点，以及用于发现节点的公共 DNS（阿里 AliDNS 和腾讯 DNSPod）。
- **保存在本地的内容**：你的设置，以及一份**域名日志**，记录主机访问过的域名（不含地址和内容），用来找出值得加速的域名。用 `flacon config set domain_log ""` 关闭。桌面版还会在同一目录写一份运行日志 `flacon.log`：选中了哪些节点、每次下载的大小和速度（只记域名，不记下载了什么），最多占用约 4 MB。
- **谁能用这个代理**：局域网里的设备都可以用，没有密码；来自公网地址的连接会被拒绝。用完请停止 FlaCon，也不要在咖啡店 Wi-Fi 这类公共网络上运行。

## 代理软件

FlaCon 可以和同一台电脑上的代理软件（Clash、Surge 等）一起用：

- **系统代理**：没有影响。FlaCon 不使用系统代理设置，直接连接 CDN 节点。
- **TUN / 虚拟网卡模式**：代理软件会接管所有流量，这样测速就没有意义，下载也可能被送到代理服务器绕路。FlaCon 会检测到这种情况，改为通过物理网卡（Wi-Fi / 网线）连接 CDN 节点，代理软件自己也是用这种方式绕开 TUN 的。主机的其它流量（登录、商店等）仍按代理软件的规则走。生效时 App 的**详细信息**里会有提示。

要关闭绕开功能，在 App 的设置里关掉**绕开代理软件（TUN）**，或运行 `flacon config set network.bypass_tun off`。如果选错了网卡，用 `flacon config set network.interface en0` 指定（Windows 上填网卡名，比如 `Wi-Fi` 或 `WLAN`）。

## 常见问题

**主机连接测试失败 / 无法连接到代理**
- 确认 FlaCon 正在运行（圆环是亮的），主机和电脑接在同一台路由器上，且不是访客网络或开了 AP 隔离的 Wi-Fi。
- 确认主机上填的服务器和端口与 App 里显示的一致。电脑换了网络或重启路由器后 IP 可能会变。
- 让防火墙放行 FlaCon。macOS：系统设置 → 网络 → 防火墙。Windows：弹出提示时允许"专用网络"，或在 Windows 安全中心 → 防火墙 → 允许应用通过防火墙 里设置。

**提示"端口 8080 被其它程序占用"**
在 设置 → 代理端口 里换一个端口（命令行：`flacon config set port 8081`），主机上的端口也要一起改。App 和命令行共用同一份设置。

**停止 FlaCon 后主机上不了网**
这是代理的特性：主机所有流量都要经过它。把主机的代理服务器设置关掉即可。

**速度看起来没变快**
当你的 DNS 给主机分配了慢的或很远的节点时，FlaCon 的效果最明显；如果运营商 DNS 本来就分配得不错，提升空间就小。想准确对比，见[帮忙测试](#帮忙测试)。

**提示系统 DNS 返回了非公网地址**
代理软件开着 TUN / fake-IP 模式，但 FlaCon 没能绕开它（绕开功能被关掉了，或没找到物理网卡）。见[代理软件](#代理软件)。

## 命令行

命令行程序 `flacon` 和 App 用的是同一套引擎，适合没有桌面环境的机器、写脚本以及排查问题。

### 安装和运行

从 [Releases](https://github.com/herricane/FlaCon/releases) 下载对应系统的压缩包并解压。只有一个程序文件，不用安装。

| 系统 | 文件 |
|---|---|
| macOS（Apple 芯片和 Intel 通用） | `flacon-<版本>-macos-universal.tar.gz` |
| Windows | `flacon-<版本>-windows-x86_64.zip` |
| Linux（x86_64） | `flacon-<版本>-linux-x86_64.tar.gz` |

- **Windows**：双击 `flacon.exe`，会打开一个命令行窗口显示运行状态，下载期间不要关闭。
- **macOS**：在访达里双击 `flacon`，会在"终端"里运行。如果提示"无法打开，因为无法验证开发者"，在该文件夹里运行一次 `xattr -d com.apple.quarantine flacon`，或者到 系统设置 → 隐私与安全性 里点"仍要打开"。
- **Linux**：在解压出的文件夹里运行 `./flacon`。

不带参数运行 `flacon` 等同于 `flacon run`。它监听 8080 端口，并打印主机上要填的服务器（Server）和端口（Port），以及各个已启用主机的设置步骤（程序输出为英文）：

```
FlaCon 0.1.0 started, listening on 0.0.0.0:8080
Platforms: Nintendo Switch / Switch 2
Acceleration groups: switch-atum, switch-atumn, switch-sun, switch-aqua, switch2-atum, switch2-atumn, switch2-sni
Domain log: /Users/you/Library/Application Support/FlaCon/flacon-domains.log

On your Switch / Switch 2: System Settings → Internet → Internet Settings → (your network) → Change Settings → Proxy Settings
  Proxy Settings: On    Server: 192.168.1.23    Port: 8080    Authentication: Off
```

几秒后每组打印一行 `node selected`（选点完成），加速就生效了。按 **Ctrl-C** 停止，它会打印本次的统计汇总。

要运行其它命令，需要在 `flacon` 所在的文件夹里打开终端：
- **Windows**：在文件资源管理器的地址栏输入 `cmd` 回车，然后运行 `flacon …`（PowerShell 里写成 `.\flacon …`）。
- **macOS / Linux**：`cd` 进该文件夹（macOS 上可以输入 `cd ` 再把文件夹拖进终端），然后运行 `./flacon …`。

### 命令

| 命令 | 说明 |
|---|---|
| `flacon run [平台]` | 启动代理，后台测速选点，每 5 秒打印吞吐；Ctrl-C 停止。平台默认取配置项 `platforms`（Switch）；`flacon run all` 本次加速所有支持的平台。`--port 8081` 临时换端口（不写入配置） |
| `flacon probe [平台]` | 只测速不启动代理，打印每组节点排名。`-g switch-atum` 只测一组，`-n 20` 显示前 20 名 |
| `flacon status` | 查看运行中代理的状态（只能在运行 FlaCon 的那台电脑上查），`--json` 输出原始数据。用 `run --port` 临时换过端口时，这里也要加同样的 `--port` |
| `flacon config show` | 查看所有配置项的当前值，以及配置文件位置 |
| `flacon config set <项> <值>` | 修改一项并保存，例如 `flacon config set port 8081` |
| `flacon config get <项>` / `unset <项>` | 读取一项 / 恢复默认值 |
| `flacon config path` | 显示配置文件路径 |
| `flacon discover [平台]` | 以国内各省/运营商、港日新美等 22 个地区的视角查询各组的 CDN 节点，标出不在内置种子里的新节点。`--write-seeds 文件` 把结果写成种子文件 |

全局参数：`-c <文件>` 使用另一个配置文件；`-v` / `-vv` 输出更详细的日志，比如每条连接走了哪个节点。

### 配置

不需要任何设置，默认监听 8080 端口并开启域名日志。用 `flacon config` 修改设置，不用手动编辑文件：

```bash
flacon config show                  # 查看所有配置项、当前值和说明
flacon config set port 8081         # 改监听端口（主机上的端口也要跟着改）
flacon config set platforms all     # 默认加速所有支持的平台
flacon config set domain_log ""     # 关闭域名日志
flacon config unset port            # 恢复默认
```

**加速平台**：默认只加速 Switch，其它域名照样经过代理，只是不做节点优选。只对本次生效：`flacon run switch`、`flacon run ps`（PS4 / PS5）或 `flacon run all`；设为默认：`flacon config set platforms ps`（或 `all`）。只启用用得到的平台，测速会更快。

设置保存在用户配置目录下的 `flacon.toml`，App 和命令行共用，更新版本后仍然保留。所有配置项和默认值见 [flacon.example.toml](flacon.example.toml)。

| 系统 | 位置 |
|---|---|
| macOS | `~/Library/Application Support/FlaCon/flacon.toml` |
| Windows | `%APPDATA%\FlaCon\flacon.toml` |
| Linux | `~/.config/FlaCon/flacon.toml` |

## 工作原理

1. **候选节点**：每组加速域名（例如 Switch 下载游戏用的 `atum.hac.lp1.d4c.nintendo.net`）的候选 IP 有三个来源：系统 DNS、内置种子 `data/seeds.json`，以及运行时的**多地区节点发现**。节点发现通过 DoH（加密 DNS，阿里 AliDNS 和腾讯 DNSPod）带上各地区网段（ECS）查询，CDN 会按网段返回当地的边缘节点，这样就能收集到不同省份、运营商甚至海外的节点。
2. **测速和校验**：对每个候选 IP 做 TCP 建连加 TLS 握手，用原域名作为 SNI，并用任天堂的 CA 证书校验对方证书，确保连到的是真正的任天堂 CDN 节点。按"建连 + 握手耗时"和失败率打分，选出主节点和 2 个备用节点。
3. **代理**：主机发起 HTTPS 连接时会先发 `CONNECT 域名:443`。域名在加速列表里时，FlaCon 依次连接主节点、备用节点，都不通就走系统 DNS；其它域名正常解析直连。之后的字节原样转发。明文 HTTP 请求（PlayStation 的下载）支持 keep-alive，一次下载的大量分段请求复用同一条到节点的连接。
4. **始终用最好的节点**：
   - 启动时先快速测一轮（每个候选只握手一次），约 2 秒就开始加速；紧接着完整测一轮，换成测出的最佳节点。
   - 启动后在后台做多地区节点发现（约 25 秒）并重新测速，只在发现明显更快的节点时才切换。
   - 每分钟重测正在用的节点和上一轮最快的 10 个，每 10 分钟完整重测全部候选。新节点要比当前快 20% 以上才切换，避免来回跳。
   - 正在用的节点连不上时，同一个请求内就改连备用节点，备用节点随即升为主节点；故障节点冷却 60 秒，同时提前触发一轮重测。
5. **不发新版也能更新**：加速域名列表、种子和 CA 证书还会以签名包的形式发布在 flacon.top。App 在后台下载，用内置的公钥校验签名后，下次开始加速时使用；校验不通过或下载失败时，用 App 内置的数据。
6. **实测速度**：经过优选节点的大流量连接（≥ 1MB）会记录真实下载速率，显示在 `flacon status` 里。Switch 的下载需要主机的客户端证书，FlaCon 无法自己测下载速度，所以用真实流量来衡量。

**PlayStation 的特点**：PS 的游戏下载（PS4 用 `gs2.ww.prod.dl.playstation.net`，PS5 用 `gst.prod.dl.playstation.net`）走明文 HTTP，索尼按地区把它们分配给多家 CDN：中国大陆用国内 CDN，其它地区用 CloudFront、Akamai、Fastly 或 Google。各家 CDN 的节点都能服务这些域名，所以 FlaCon 会在所有厂商的节点里选最优的。
- **测速方式**：明文 HTTP 节点按 TCP 建连耗时排名。第一轮会发一个 HEAD 请求确认节点确实服务该域名，但它的耗时通常包含节点回索尼源站的时间，所以不参与排名。
- **HTTPS 不加速**：这些组只对明文 HTTP 加速，因为部分国内节点不为这些域名提供 HTTPS。
- **什么情况下有用**：如果你的 DNS 本来就分配了同运营商的节点，FlaCon 通常也会选到同类节点。效果最明显的是 DNS 分配了跨运营商节点（比如联通线路被分到移动节点），或者用了距离很远的公共 DNS。

## 帮忙测试

真实环境下的测试结果最有帮助，尤其是 PS4 / PS5 玩家。

**怎么测加速效果。** 主机不显示可靠的实时速度，所以用**下载同一个游戏的耗时**来对比：
1. 选一个几 GB 的游戏或体验版。已经装过的先删除软件（不是删除存档），再重新下载。
2. **不开代理**下载一次并计时，或者记下下载 2 分钟后的进度。
3. 删除后**开启代理**再下载一次，同样计时。
4. 最好**交替重复几次**（不开 → 开 → 不开 → 开）。网速随时段波动，CDN 也可能在第二次下载时已经有缓存，单次对比不可靠。

FlaCon 会显示经过它的速度（App 圆环里实时显示，命令行每 5 秒打印一次），可以作为参考。用命令行时，另开一个终端运行 `flacon status` 能看到更多信息：

```
FlaCon 0.1.0  up 5m12s  listening on 0.0.0.0:8080
Connections: total 37, active 4, accelerated 12, fallback 0, failed 0
Traffic: ↓ 3.2 GB  ↑ 18.5 MB
Switches: 0 failovers, 1 after re-probe

Acceleration groups:
  switch-atum    primary 23.200.230.186     48ms  backups 23.208.12.150, 23.208.12.144
                 probed 1m53s ago, 107 candidates, 1 switches
  ...

Domains (by traffic):
  atum.hac.lp1.d4c.nintendo.net                 switch-atum    ↓     3.1 GB  ↑    12.0 MB  conns 8
  ...
```

- **accelerated（加速）**：命中加速域名并连到了优选节点的连接数。下载时这个数应该在涨。
- **fallback（回退）**：命中加速域名，但优选节点不可用或还没测完，改走了系统 DNS。
- **Domains（按流量排列的域名）**：组显示为 `-` 的是没在加速列表里的域名。

**测完请提供**（发到 [issue](https://github.com/herricane/FlaCon/issues)）：
1. 开、关代理的下载耗时（或速度）对比，以及主机型号。
2. **域名日志** `flacon-domains.log`，和配置文件在同一个目录（见[配置](#配置)；`flacon config get domain_log` 会打印完整路径）。它记录了主机经过代理访问的域名，每行格式是 `时间(UTC)  域名  所属加速组`，`-` 表示还没加速。
3. 用桌面版时，附上同一目录里的 `flacon.log`；用命令行时，附上 `flacon status` 的输出。

## 当前限制

- 选点依据的是延迟（HTTPS 用建连 + 握手，明文 HTTP 用建连）；真实下载速率目前只统计、展示，还不参与选点。
- 只能发现连不上的故障；节点能连上但下载很慢，要等下一轮重测才会被换掉。
- PS4 / PS5 支持还没在真机上测试过，域名列表可能不完整。
- 绕开代理软件 TUN 模式的功能已在 macOS + Clash 上实测；Windows 和 Linux 上已实现，但还没在真实代理软件下测过。
- 桌面版还没有代码签名和公证，macOS 和 Windows 首次打开会有安全提示。目前在 macOS 上实测过，Windows 和 Linux 版是新出的。
- 安卓版已能构建出安装包，但还没在手机上实测。开着代理软件（Clash、游戏加速器）时，要把 FlaCon 加进它的「绕过 / 不代理」列表，否则流量会走 VPN。

## 开发

FlaCon 用 Rust 编写。工作区有四个 crate：`crates/core`（引擎）、`crates/cli`（`flacon` 程序）、`crates/gui`（桌面版，Tauri + React）和 `crates/ffi`（通过 uniffi 给安卓版用的同一套引擎）。

编译需要 Rust 工具链（<https://rustup.rs>，或者 macOS 上用 `brew install rust`）：

```bash
cargo build --release                                   # 命令行版，生成 target/release/flacon
cargo test --workspace                                  # 测试
cargo clippy --workspace --all-targets -- -D warnings   # 静态检查
cargo fmt --all                                         # 格式化
```

桌面版和安卓版还需要 Node.js 和 pnpm，见 [crates/gui/README.md](crates/gui/README.md)（安卓 APK 由 `scripts/android.sh` 构建）。官网（[flacon.top](https://flacon.top)）是 `website/` 里的纯静态文件，由 `.github/workflows/website.yml` 连同最新版本的安装包一起部署到 Cloudflare Pages。开发计划见 [docs/PLAN.md](docs/PLAN.md)，App 的设计说明见 [docs/design/DESIGN.md](docs/design/DESIGN.md)。

## 许可证

[MIT](LICENSE)
