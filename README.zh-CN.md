# FlaCon（Flash Console）

[English](README.md) | 简体中文

主机下载加速工具，完全在本地运行。它在你的电脑上给厂商**官方** CDN 的各个节点测速，选出最快的一个，再让游戏主机通过这台电脑上的代理连到那个节点下载。

- **只选路**：不解密、不篡改、不缓存。HTTPS 流量原样转发，证书仍由主机自己校验。
- **纯本地**：没有自建服务器，不上传任何数据。
- **支持的主机**：Nintendo Switch，以及 PS4 / PS5（预览，尚未在真机上测试）。路线图见 [docs/PLAN.md](docs/PLAN.md)。
- **桌面版和命令行**：一键操作的桌面 App（macOS、Windows、Ubuntu / Debian），以及使用同一套引擎、方便脚本和排查问题的命令行程序。

> ⚠️ **FlaCon 停止后主机会断网。** 不用时请把主机的代理服务器设置改回"不使用"。

---

## 快速开始

### 0. 准备

- 一台和 Switch 在**同一个局域网**里的电脑（macOS、Windows 或 Linux），运行期间要保持开机。"同一个局域网"指接在同一台路由器上，不要求连同一个 WiFi：比如电脑插网线、Switch 连 WiFi 也可以。但**访客网络**或开了 **AP 隔离**的 WiFi 不行，那样设备之间互相访问不到。
- 电脑上的代理软件（Clash、Surge 等）可以不关，系统代理和 TUN 模式都没问题，见[代理软件](#代理软件)。
### 1. 下载

从 [Releases](https://github.com/herricane/FlaCon/releases) 下载。

**桌面版**（推荐）：

| 系统 | 文件 |
|---|---|
| macOS（Apple 芯片和 Intel 通用） | `FlaCon-<版本>-macos-universal.dmg` |
| Windows 10 / 11 | `FlaCon-<版本>-windows-x86_64-setup.exe` |
| Ubuntu / Debian（x86_64） | `FlaCon-<版本>-linux-amd64.deb` |

**命令行版**：只有一个程序文件，不用安装。

| 系统 | 文件 |
|---|---|
| macOS（Apple 芯片和 Intel 通用） | `flacon-<版本>-macos-universal.tar.gz` |
| Windows | `flacon-<版本>-windows-x86_64.zip` |
| Linux（x86_64） | `flacon-<版本>-linux-x86_64.tar.gz` |

想自己从源码编译见[开发](#开发)。

### 2. 启动

#### 桌面版

- **macOS**：打开 `.dmg`，把 FlaCon 拖进"应用程序"。App 还没有经过苹果公证，第一次打开会被拦下（提示"无法验证…"）。到 系统设置 → 隐私与安全性，往下翻，点 **仍要打开**。只需要做一次。
- **Windows**：运行 `-setup.exe` 安装。如果 SmartScreen 提示"Windows 已保护你的电脑"，点 **更多信息 → 仍要运行**。系统里没有 Microsoft Edge WebView2 时安装程序会自动下载（Windows 11 自带）。
- **Ubuntu / Debian**：`sudo apt install ./FlaCon-<版本>-linux-amd64.deb`，然后在应用列表里打开 FlaCon。

打开后选择主机（Switch、PlayStation 或全部），点中间的大圆环。它会在几秒内找到最快的节点，然后实时显示下载速度。主机上要填的**服务器**和**端口**显示在圆环下方，带**复制**按钮，以及各主机的设置步骤。端口、绕开代理软件、外观、语言、开机启动等设置在底部的**设置**里。

系统询问是否允许 FlaCon 接受传入网络连接时，请选**允许**（Windows 上允许"专用网络"），否则主机连不上。

#### 命令行版

**Windows**：双击 `flacon.exe`，会打开一个命令行窗口显示运行状态，使用期间不要关闭。

**macOS**：在访达里双击 `flacon`，会在"终端"窗口里运行。

**Linux**：在解压出的文件夹里打开终端，运行 `./flacon`。

> macOS 会拦截从网上下载、未经苹果公证的程序（提示"无法打开，因为无法验证开发者"）。在该文件夹里运行一次 `xattr -d com.apple.quarantine flacon` 再启动即可；或者在第一次被拦截后，到 系统设置 → 隐私与安全性 里点"仍要打开"。

不带参数运行 `flacon` 等同于 `flacon run`。

不需要准备配置文件，直接用默认配置：监听 8080 端口，开启域名日志。启动后会打印类似下面的内容（程序输出为英文），**记下 "Server"（服务器）和 "Port"（端口）**：

```
FlaCon 0.1.0 started, listening on 0.0.0.0:8080
Platforms: Nintendo Switch
Acceleration groups: switch-atum, switch-atumn, switch-sun, switch-aqua
Domain log: /Users/you/Library/Application Support/FlaCon/flacon-domains.log

On your Switch: System Settings → Internet → Internet Settings → (your network) → Change Settings → Proxy Settings
  Proxy Settings: On    Server: 192.168.1.23    Port: 8080    Authentication: Off
```

之后它会在后台给各节点测速，只需几秒，每组打印一行 `node selected`（选点完成）就生效了。测速完成前 Switch 也能正常联网，只是还没走加速节点。

之后它会自动维护节点：后台通过多地区节点发现补充候选节点（约 25 秒）并重新测速，发现明显更快的节点才切换，期间加速不中断；运行期间每 10 分钟重测一次，只有新节点比当前快 20% 以上才切换；如果正在用的节点连不上，会立刻切到备用节点。

如果提示 8080 端口被占用，可以临时换一个端口：`flacon run --port 8081`；或者永久修改：`flacon config set port 8081`。见[配置](#配置)。

> macOS 首次运行时如果弹出"是否允许 flacon 接受传入网络连接"，请选**允许**，否则 Switch 连不上。

### 3. 设置 Switch

1. 打开 **设置 → 互联网 → 互联网设置**，选中当前连接的网络 → **更改设置**。
2. **代理服务器设置** 选 **启用**：
   - 服务器：App 里显示的、或命令行打印的 IP（例如 `192.168.1.23`）
   - 端口：App 里显示的、或命令行打印的端口（默认 `8080`）
   - 认证：不使用
3. **保存**，然后做一次 **连接测试**，能连上就说明代理通了。

**PS4 / PS5**（App 里开始前选 PlayStation 或全部；命令行用 `flacon run ps` 或 `flacon run all`，见[加速平台](#加速平台)）：

- **PS5**：设定 → 网络 → 设定 → 设定互联网连接，选中当前网络后按 **OPTIONS** 键 → **高级设定** → 代理服务器：**使用**，地址填 IP，端口号填端口。
- **PS4**：设定 → 网络 → 设定互联网连接 → 使用 Wi-Fi / 使用 LAN 连接线 → **定制**。其它选项保持"自动 / 不指定 / 不使用"，到 **代理服务器** 时选 **使用**，填入 IP 和端口。

App 里的"如何设置我的主机"和命令行的启动横幅（英文菜单名）都会按所选平台列出这些步骤，并填好你的 IP 和端口。

### 4. 停止

App 里再点一下圆环即可。命令行版在终端按 **Ctrl-C**，它会打印本次的统计汇总。**记得把主机的代理服务器设置改回"不使用"。**

---

## 怎么测加速效果

Switch 下载时不显示实时速度，所以用**下载同一个游戏的耗时**来对比。FlaCon 会显示经过它的实时速度（App 的圆环里实时显示，命令行每 5 秒打印一次），可以作为参考。

1. 选一个几 GB 的游戏或体验版。已经装过的可以在"数据管理"里**删除软件**（不是删除存档），再从 eShop 或"重新下载"。
2. **不开代理**下载一次，用秒表计时；或者记下下载 2 分钟后的进度。
3. 删除软件，**开代理**（按上面第 2、3 步）再下载一次，同样计时。
4. 最好**交替重复几次**（不开 → 开 → 不开 → 开）。网速随时段波动，CDN 也可能在第二次下载时已经有缓存，单次对比不可靠。

App 里展开**详细信息**可以看到所选节点、延迟和流量。命令行版可以另开一个终端查看状态：

```bash
./flacon status
```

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
- **Domains（按流量排列的域名）**：哪些域名流量最大。组显示为 `-` 的是没在加速列表里的域名。

### 测完请提供

1. 开、关代理的下载耗时（或速度）对比。
2. **域名发现日志** `flacon-domains.log`。它和配置文件在同一个目录：macOS 上是 `~/Library/Application Support/FlaCon/`，Windows 上是 `%APPDATA%\FlaCon\`。启动时会打印完整路径，`flacon config get domain_log` 也能查到。它记录了 Switch 经过代理访问的所有域名，每行格式是 `时间(UTC)  域名  所属加速组`，`-` 表示不在加速列表里。用它可以检查 Switch 下载时是否还用到了没被加速的域名。
3. `flacon status` 的输出。

---

## 使用命令行

日常使用双击就够了。要修改设置（比如端口）或使用下面的其它命令，需要在 `flacon` 所在的文件夹里打开终端：

- **Windows**：在文件资源管理器里打开该文件夹，在地址栏输入 `cmd` 回车，然后输入 `flacon config show`、`flacon status` 等命令。（PowerShell 里要写成 `.\flacon`。）
- **macOS**：打开"终端"，输入 `cd `（后面带一个空格），把文件夹拖进终端窗口，回车。然后输入 `./flacon config show`、`./flacon status` 等命令。

本文的命令都写成 `flacon …`；macOS 和 Linux 上在该文件夹里要写成 `./flacon …`。设置保存在用户配置目录里，不在程序文件夹里，所以下载新版本后设置仍然保留。

## 命令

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

全局参数：`-c <文件>` 使用指定的配置文件，而不是默认位置的那个；`-v` / `-vv` 输出更详细的日志，比如每条连接走了哪个节点。

## 配置

**不需要手动编辑文件，用 `flacon config` 命令修改即可**：

```bash
flacon config show                  # 查看所有配置项、当前值和说明
flacon config set port 8081         # 改监听端口（Switch 上的端口也要跟着改）
flacon config set domain_log ""     # 关闭域名日志
flacon config unset port            # 恢复默认
flacon config set platforms all     # 默认加速所有支持的平台
```

### 加速平台

默认只加速 **Switch**。其它域名照样经过代理，只是不做节点优选。指定平台：

- 只对本次生效：`flacon run switch`、`flacon run ps`（PS4 / PS5）或 `flacon run all`。
- 设为默认：`flacon config set platforms ps` 或 `all`（改回只加速 Switch：`flacon config unset platforms`）。

只启用用得到的平台，启动测速和节点发现会更快。

配置保存在用户配置目录下的 `flacon.toml`：

| 系统 | 位置 |
|---|---|
| macOS | `~/Library/Application Support/FlaCon/flacon.toml` |
| Windows | `%APPDATA%\FlaCon\flacon.toml` |
| Linux | `~/.config/FlaCon/flacon.toml` |

没有这个文件时使用默认配置；第一次执行 `flacon config set` 时会自动创建。所有配置项和默认值见 [flacon.example.toml](flacon.example.toml)。

## 工作原理

1. **候选节点**：每组加速域名（例如 Switch 下载游戏用的 `atum.hac.lp1.d4c.nintendo.net`）的候选 IP 有三个来源：系统 DNS、内置种子 `data/seeds.json`，以及运行时的**多地区节点发现**。节点发现通过 DoH（加密 DNS，阿里 AliDNS 和腾讯 DNSPod）带上各地区网段（ECS）查询，CDN 会按网段返回当地的边缘节点，这样就能收集到不同省份、运营商甚至海外的节点。
2. **测速和校验**：对每个候选 IP 做 TCP 建连加 TLS 握手，用原域名作为 SNI，并用任天堂的 CA 证书校验对方证书，确保连到的是真正的任天堂 CDN 节点。按"建连 + 握手耗时"和失败率打分，选出主节点和 2 个备用节点。每 10 分钟重测一次，新节点要比当前主节点快 20% 以上才切换，避免来回跳。
3. **代理**：主机发起 HTTPS 连接时会先发 `CONNECT 域名:443` 给代理。域名在加速列表里时，FlaCon 依次连接主节点、备用节点，都不通就走系统 DNS；其它域名正常解析直连。之后的字节原样转发。明文 HTTP 请求（PS 的游戏和系统更新下载）支持 keep-alive，一次下载的大量分段请求复用同一条到节点的连接。
4. **故障切换**：主节点连不上时，同一个请求内就改连备用节点，备用节点随即升为主节点，故障节点冷却 60 秒，同时提前触发一轮重测。
5. **实测速度**：经过优选节点的大流量连接（≥ 1MB）会记录真实下载速率，可在 `flacon status` 的 "Measured node throughput"（节点实测）里看到。Switch CDN 的下载需要主机的客户端证书，FlaCon 无法自己下载内容做吞吐测试，所以用真实流量来衡量。

### PlayStation 的特点

PS 的游戏下载（PS4 用 `gs2.ww.prod.dl.playstation.net`，PS5 用 `gst.prod.dl.playstation.net`）走明文 HTTP，索尼按地区把它们分配给多家 CDN：中国大陆用国内 CDN，其它地区用 CloudFront、Akamai、Fastly 或 Google。各家 CDN 的节点都能服务这些域名，所以 FlaCon 会在所有厂商的节点里选最优的。下载包的签名由主机自己校验。

- **测速方式**：明文 HTTP 节点按 TCP 建连耗时排名。第一轮会发一个 HEAD 请求确认节点确实服务该域名，但它的耗时通常包含节点回索尼源站的时间（测速用的路径没有缓存），所以不参与排名。
- **HTTPS 不加速**：这些组只对明文 HTTP 加速，因为部分国内节点不为这些域名提供 HTTPS。
- **什么情况下有用**：如果你的 DNS 本来就分配了同运营商的节点，FlaCon 通常也会选到同类节点。效果最明显的是 DNS 分配了跨运营商节点（比如联通线路被分到移动节点），或者用了距离很远的公共 DNS。

## 代理软件

FlaCon 可以和同一台电脑上的代理软件（Clash、Surge 等）一起用：

- **系统代理**：没有影响。FlaCon 不使用系统代理设置，直接连接 CDN 节点。
- **TUN / 虚拟网卡模式**：代理软件会接管所有流量，这样测速就没有意义，下载也可能被送到代理服务器绕路。FlaCon 启动时会检测到这种情况，改为通过物理网卡（Wi-Fi / 网线）连接 CDN 节点，代理软件自己也是用这种方式绕开 TUN 的。主机的其它流量（登录、商店等）仍按代理软件的规则走。生效时启动日志会提示：

  ```
  Proxy software in TUN mode detected (traffic to 223.5.5.5 goes through 198.18.0.1). Connections to CDN nodes bypass it through en0 (192.168.1.23); other traffic still follows the proxy software's rules.
  ```

相关设置：`flacon config set network.bypass_tun off` 关闭绕开功能；如果选错了网卡，用 `flacon config set network.interface en0` 指定（Windows 上填网卡名，比如 `Wi-Fi` 或 `WLAN`）。

## 常见问题

**Switch 连接测试失败 / 无法连接到代理**
- 确认 FlaCon 正在运行，Switch 和电脑接在同一台路由器上，且不是访客网络或开了 AP 隔离的 WiFi。
- 确认填的 IP 和端口是 App 里显示的、或启动时打印的那个。电脑换了网络或重启路由器后 IP 可能会变。
- macOS：系统设置 → 网络 → 防火墙，允许 FlaCon（或 flacon）接受传入连接。Windows：首次运行弹出防火墙提示时允许"专用网络"。

**启动时提示系统 DNS 返回了非公网地址（可能开启了代理软件）**
代理软件开着 TUN / fake-IP 模式，但 FlaCon 没能绕开它（绕开功能被关掉了，或没找到物理网卡）。见[代理软件](#代理软件)。

**提示"端口 8080 被其它程序占用"或 "cannot listen on 0.0.0.0:8080"**
换个端口：App 里在 设置 → 代理端口 修改；命令行用 `flacon run --port 8081` 只对这次生效，`flacon config set port 8081` 永久生效。主机上的端口也要一起改。App 和命令行共用同一份设置。

**停止 FlaCon 后主机上不了网**
这是代理模式的特性：主机所有流量都要经过代理。把主机的代理服务器设置改回"不使用"即可。

## 当前限制

- 选点依据的是延迟（HTTPS 用建连 + 握手，明文 HTTP 用建连）；真实下载速率目前只统计、展示，还不参与选点。
- 只能发现 TCP 连不上的故障；节点能连上但下载很慢，要等下一轮重测才会被换掉。
- PS 支持还没在真机上测试过，域名列表可能不完整。
- 绕开代理软件 TUN 模式的功能已在 macOS + Clash 上实测；Windows 和 Linux 上已实现，但还没在真实代理软件下测过。
- 桌面版还没有代码签名和公证，macOS 和 Windows 首次打开会有安全提示（见[启动](#2-启动)）。目前在 macOS 上实测过，Windows 和 Linux 版是新出的。

## 开发

从源码编译需要 Rust 工具链：<https://rustup.rs>，或者 macOS 上用 `brew install rust`。

```bash
cargo build --release                                   # 生成 target/release/flacon
cargo test --workspace                                  # 测试
cargo clippy --workspace --all-targets -- -D warnings   # 静态检查
cargo fmt --all                                         # 格式化
```

桌面版（`crates/gui`，Tauri + React）还需要 Node.js 和 pnpm，见 [crates/gui/README.md](crates/gui/README.md)。

代码结构和开发计划见 [docs/PLAN.md](docs/PLAN.md)。

## 许可证

[MIT](LICENSE)
