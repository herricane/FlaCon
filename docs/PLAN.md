# FlaCon (Flash Console) 开发计划

## 目标
纯本地运行的主机下载加速工具。在局域网设备上测速选出厂商**官方** CDN 的最优边缘节点，让主机经本地 HTTP 代理连到该节点。只选路：不解密、不篡改、无自有服务器、不上报数据。

## 范围
| 项 | 一期 | 后续 |
|---|---|---|
| 主机 | Switch → PS4/PS5 | Xbox（DNS 模式，暂不做） |
| 接入方式 | HTTP 代理（CONNECT 透传 + 明文 HTTP 转发） | DNS 模式 |
| 终端 | 桌面 CLI（Win/Mac） | 桌面 GUI（Tauri 2）、Android 原生（Compose + uniffi） |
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

**Android（阶段 5 移植时）**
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
1. **候选 IP 发现**：沿 CNAME 链找到 CDN 权威 DNS，带 EDNS Client Subnet（国内各省/运营商、HK/JP/SG/US）查询，收集边缘节点；内置种子列表兜底（后续由 GitHub Actions 每日更新）。
   - 实测：带代理工具（Clash/Surge 等 TUN + fake-IP）的机器上，系统 DNS 和发往公共 DNS 的 UDP 53 都会被劫持（返回 198.18.0.0/15）。因此发现走 **DoH**（AliDNS JSON 接口支持 `edns_client_subnet` 参数），并过滤 fake-IP 段。
   - 实现（阶段 2a）：不自己沿 CNAME 找权威 DNS，而是通过公共 DoH（AliDNS、DNSPod，均会把 ECS 转发给权威）带 ECS 查询，效果等同且不受明文 DNS 劫持影响。地区网段见 `data/regions.toml`；`flacon discover --write-seeds` 生成种子。注意 DNSPod 不接受编码成 `%2F` 的网段，且并发高会限流。
   - 同一厂商的不同域名可能落在不同的 CDN 边缘集群（如 Switch 的 atum/sun/aqua 分属 Akamai 不同集群），候选 IP **按组**管理，不跨组混用。
2. **候选校验**：用原域名做 SNI 握手 TLS，证书必须有效；明文 HTTP 域名发带 Host 的 HEAD 请求。
   - 实测：Switch CDN 证书由任天堂私有 CA "Nintendo Class 2 CA - G3" 签发（SAN 含 `*.hac.lp1.d4c.nintendo.net`），需用**内置 CA** 校验证书链，主机名照常校验。
3. **测速打分**：TCP RTT 平滑值 + 丢包惩罚 + Top 5 低频吞吐测试；滞回切换（好 20% 以上才切）；保留主备节点，失败秒切，全部不可用时回退系统解析。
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
后续：`crates/ffi`（uniffi，供 Android 使用）、`apps/gui`（Tauri 桌面）、`apps/android`。

## 阶段
发布流程已提前搭好：推送 `v*` 标签后 GitHub Actions 自动构建 macOS（universal）、Windows、Linux（musl 静态）二进制并发布到 Releases（`-alpha` 等带横线的版本标为预发布）。启动时各组并行测速，约 3 秒全部选点完成。

| 阶段 | 内容 | 验收 |
|---|---|---|
| 0 | workspace、release 体积优化、tracing、CI | 能编译出空壳 CLI |
| 1 | config + matcher + 种子 + TCP/TLS 测速 + selector + 代理 + stats + `run`/`probe` + 域名发现日志 | `curl -x` 命中最优 IP 且证书正常；**Switch 真机下载对比** |
| 2 | ECS 发现、吞吐测试、定时调度、滞回、故障切换、降级 | `discover` 列出多地区节点；模拟故障能自动切换 |
| 3 | PS 域名池（平台 ID `ps`）、明文 HTTP keep-alive、HTTP 组按建连测速；SOCKS5 上游挪到“与代理软件共存”高阶功能 | PS 真机实测 |
| 4 | Tauri 桌面 GUI | Win/Mac 启停、实时状态 |
| 5 | uniffi + Android Compose（前台服务） | 真机联调 |
| 6 | 远程配置 + 镜像、合规声明、macOS 签名公证 / Windows 签名、安装包 | 正式版 GitHub Release |
