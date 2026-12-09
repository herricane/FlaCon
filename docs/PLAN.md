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
| 运行环境 | 假定运行 FlaCon 的设备**没有**开启系统代理 / TUN 虚拟网卡类软件 | 高阶功能：与代理软件共存（见下） |

### 后续高阶功能：与代理软件共存
许多用户会在电脑或手机上开启系统代理、TUN 虚拟网卡（Clash/Surge 等），甚至同时开启。此时：
- DNS（系统解析和发往公共 DNS 的 UDP 53）会被劫持成 fake-IP（198.18.0.0/15）；
- FlaCon 的出站连接会被 TUN 接管，TCP 建连由本机协议栈直接应答，测速失真，实际下载路径由代理规则决定。

需要研究的方向：检测代理环境并提示；DoH 绕过 DNS 劫持；出站绑定物理网卡绕过 TUN（macOS `IP_BOUND_IF`、Linux `SO_BINDTODEVICE`、Windows `IP_UNICAST_IF`；Android 用 `VpnService`/`Network.bindSocket`）；或生成代理软件的直连规则。

## 核心设计
1. **候选 IP 发现**：沿 CNAME 链找到 CDN 权威 DNS，带 EDNS Client Subnet（国内各省/运营商、HK/JP/SG/US）查询，收集边缘节点；内置种子列表兜底（后续由 GitHub Actions 每日更新）。
   - 实测：带代理工具（Clash/Surge 等 TUN + fake-IP）的机器上，系统 DNS 和发往公共 DNS 的 UDP 53 都会被劫持（返回 198.18.0.0/15）。因此发现走 **DoH**（AliDNS JSON 接口支持 `edns_client_subnet` 参数），并过滤 fake-IP 段。
   - 同一厂商的不同域名可能落在不同的 CDN 边缘集群（如 Switch 的 atum/sun/aqua 分属 Akamai 不同集群），候选 IP **按组**管理，不跨组混用。
2. **候选校验**：用原域名做 SNI 握手 TLS，证书必须有效；明文 HTTP 域名发带 Host 的 HEAD 请求。
   - 实测：Switch CDN 证书由任天堂私有 CA "Nintendo Class 2 CA - G3" 签发（SAN 含 `*.hac.lp1.d4c.nintendo.net`），需用**内置 CA** 校验证书链，主机名照常校验。
3. **测速打分**：TCP RTT 平滑值 + 丢包惩罚 + Top 5 低频吞吐测试；滞回切换（好 20% 以上才切）；保留主备节点，失败秒切，全部不可用时回退系统解析。
   - 实测：TUN 模式下 TCP 建连由本机协议栈直接应答（约 1ms），TCP RTT 失真；同时记录 TCP 建连与 TLS 握手耗时，以**建连 + 握手总耗时**为主要延迟指标。
4. **代理**：HTTP/1.1 绝对 URI 转发（keep-alive / chunked / Range）+ CONNECT 隧道；只有命中的加速域名才走优选 IP，其余正常解析直连。
5. **域名发现日志**：记录主机访问过的所有域名，用来实测补全域名池。
6. **统计**：原子计数器统计吞吐、连接数、按域名流量、切换次数。
7. **约束**：所有 IO 都有超时；release 体积 < 5MB，内存 < 20MB；代理停止时主机会断网，必须在文档里说明。

## 工程结构
```
crates/core   config / matcher / discovery / prober / selector / proxy / upstream / stats / engine
crates/cli    clap：run / probe / discover / status
data/         platforms.toml（域名池）、seeds.json（种子 IP）
```
后续：`crates/ffi`（uniffi，供 Android 使用）、`apps/gui`（Tauri 桌面）、`apps/android`。

## 阶段
| 阶段 | 内容 | 验收 |
|---|---|---|
| 0 | workspace、release 体积优化、tracing、CI | 能编译出空壳 CLI |
| 1 | config + matcher + 种子 + TCP/TLS 测速 + selector + 代理 + stats + `run`/`probe` + 域名发现日志 | `curl -x` 命中最优 IP 且证书正常；**Switch 真机下载对比** |
| 2 | ECS 发现、吞吐测试、定时调度、滞回、故障切换、降级 | `discover` 列出多地区节点；模拟故障能自动切换 |
| 3 | PS 域名池、SOCKS5 上游 | PS 真机实测 |
| 4 | Tauri 桌面 GUI | Win/Mac 启停、实时状态 |
| 5 | uniffi + Android Compose（前台服务） | 真机联调 |
| 6 | 远程配置 + 镜像、README / 合规声明、打包发布 | GitHub Release |
