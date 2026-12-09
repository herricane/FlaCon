# FlaCon (Flash Console)

English | [简体中文](README.zh-CN.md)

A game console download accelerator that runs entirely on your own machine. It probes the console maker's **official** CDN edge nodes from your computer, picks the fastest one, and lets the console download through a proxy on that computer that connects to the chosen node.

- **Routing only**: no decryption, no tampering, no caching. HTTPS traffic is passed through untouched, and the console still verifies the certificates itself.
- **Fully local**: no servers of our own, no data uploaded anywhere.
- **Supported consoles**: Nintendo Switch, and PS4 / PS5 (preview, not yet tested on a real console). See [docs/PLAN.md](docs/PLAN.md) for the roadmap.
- **Desktop app and command line**: a one-button desktop app for macOS, Windows and Ubuntu / Debian, and a command-line program with the same engine for scripting and diagnostics.

> ⚠️ **The console loses internet access when FlaCon stops.** When you're not using it, set the console's proxy setting back to "Off".

---

## Quick start

### 0. Prerequisites

- A computer (macOS, Windows or Linux) on the **same local network** as the Switch, kept on while FlaCon runs. "Same local network" means connected to the same router. They don't have to be on the same Wi-Fi: a wired computer and a Switch on Wi-Fi works too. A **guest network** or Wi-Fi with **AP/client isolation** does not work, because devices can't reach each other there.
- Proxy software on the computer (Clash, Surge, etc.) can stay on, including system proxy and TUN mode. See [Proxy software](#proxy-software).
### 1. Download

Download from [Releases](https://github.com/herricane/FlaCon/releases).

**Desktop app** (recommended):

| System | File |
|---|---|
| macOS (Apple silicon and Intel) | `FlaCon-<version>-macos-universal.dmg` |
| Windows 10 / 11 | `FlaCon-<version>-windows-x86_64-setup.exe` |
| Ubuntu / Debian (x86_64) | `FlaCon-<version>-linux-amd64.deb` |

**Command line**: a single program, no installer.

| System | File |
|---|---|
| macOS (Apple silicon and Intel) | `flacon-<version>-macos-universal.tar.gz` |
| Windows | `flacon-<version>-windows-x86_64.zip` |
| Linux (x86_64) | `flacon-<version>-linux-x86_64.tar.gz` |

To build from source instead, see [Development](#development).

### 2. Start

#### Desktop app

- **macOS**: open the `.dmg` and drag FlaCon to Applications. The app isn't notarized by Apple yet, so the first launch is blocked ("Apple could not verify…"). Go to System Settings → Privacy & Security, scroll down and click **Open Anyway**. You only need to do this once.
- **Windows**: run the `-setup.exe`. If SmartScreen says "Windows protected your PC", click **More info → Run anyway**. The installer downloads Microsoft Edge WebView2 if your system doesn't have it (Windows 11 already does).
- **Ubuntu / Debian**: `sudo apt install ./FlaCon-<version>-linux-amd64.deb`, then start FlaCon from the app list.

In the app, pick your console (Switch, PlayStation, or both) and click the big ring. It finds the fastest nodes in a few seconds and then shows the live download speed. The **Server** and **Port** to enter on your console are shown below the ring, with a **Copy** button and setup steps for each console. Settings (port, proxy-software bypass, theme, language, open at login) are under **Settings** at the bottom.

When the system asks whether FlaCon may accept incoming network connections, choose **Allow** (on Windows, allow private networks). Otherwise the console can't connect.

#### Command line

**Windows**: double-click `flacon.exe`. A console window opens and shows the status; keep it open while you play.

**macOS**: double-click `flacon` in Finder. It opens in a Terminal window.

**Linux**: open a terminal in the extracted folder and run `./flacon`.

> macOS blocks programs downloaded from the internet that aren't notarized by Apple ("cannot be opened because the developer cannot be verified"). Run `xattr -d com.apple.quarantine flacon` once in that folder, then start it again. Alternatively, after the first attempt, go to System Settings → Privacy & Security and click "Allow Anyway".

`flacon` with no arguments is the same as `flacon run`.

No config file is needed; the defaults listen on port 8080 with the domain log enabled. On startup it prints something like the following. **Note the Server and Port**:

```
FlaCon 0.1.0 started, listening on 0.0.0.0:8080
Platforms: Nintendo Switch
Acceleration groups: switch-atum, switch-atumn, switch-sun, switch-aqua
Domain log: /Users/you/Library/Application Support/FlaCon/flacon-domains.log

On your Switch: System Settings → Internet → Internet Settings → (your network) → Change Settings → Proxy Settings
  Proxy Settings: On    Server: 192.168.1.23    Port: 8080    Authentication: Off
```

It then probes the nodes in the background, which takes a few seconds. Acceleration is active once each group logs a `node selected` line. Until then the Switch can still go online, it just doesn't use the accelerated nodes yet.

After that, FlaCon maintains the nodes automatically:
- In the background, it runs multi-region discovery to find more candidate nodes (about 25 seconds) and probes again, switching only if it finds a clearly faster node. Acceleration keeps working throughout.
- While running, it re-probes every 10 minutes, and only switches when a new node is more than 20% faster than the current one.
- If the node in use becomes unreachable, it switches to a backup immediately.

If port 8080 is already in use, pick another one for this run with `flacon run --port 8081`, or change it permanently with `flacon config set port 8081`. See [Configuration](#configuration).

> On macOS, if a dialog asks whether to allow flacon to accept incoming network connections on first run, choose **Allow**, otherwise the Switch can't connect.

### 3. Set up the Switch

1. Open **System Settings → Internet → Internet Settings**, select the network you're connected to → **Change Settings**.
2. Set **Proxy Settings** to **On**:
   - Server: the IP shown in the app, or printed by the command line (e.g. `192.168.1.23`)
   - Port: the port shown in the app, or printed by the command line (default `8080`)
   - Authentication: Off
3. **Save**, then run a **connection test**. If it connects, the proxy works.

**PS4 / PS5** (in the app, pick PlayStation or both before starting; on the command line, `flacon run ps` or `flacon run all`, see [Platforms](#platforms)):

- **PS5**: Settings → Network → Settings → Set Up Internet Connection, highlight your network and press **Options** → **Advanced Settings** → Proxy Server: **Use**, Address: the IP, Port Number: the port.
- **PS4**: Settings → Network → Set Up Internet Connection → Use Wi-Fi / Use a LAN Cable → **Custom**. Keep the other options at Automatic / Do Not Specify / Do Not Use; at **Proxy Server** choose **Use** and enter the IP and port.

The app ("How do I set up my console") and the command line's startup banner both show these steps for the selected consoles, with your IP and port filled in.

### 4. Stop

In the app, click the ring again. On the command line, press **Ctrl-C**; it prints a summary of the session. **Remember to set the console's proxy setting back to "Off".**

---

## Measuring the speed-up

The Switch doesn't show a live download speed, so compare **the time it takes to download the same game**. FlaCon shows the throughput passing through it (live in the app's ring, every 5 seconds on the command line), which you can use as a reference.

1. Pick a game or demo of a few GB. If it's already installed, **delete the software** (not the save data) under Data Management, then download it again from the eShop or via "Redownload".
2. Download it once **without the proxy** and time it with a stopwatch. Alternatively, note the progress after 2 minutes.
3. Delete the software, **enable the proxy** (steps 2 and 3 above), download again and time it the same way.
4. Ideally **alternate several times** (off → on → off → on). Network speed varies over the day, and the CDN may already have the content cached on the second download, so a single comparison isn't reliable.

In the app, open **Details** for the selected nodes, latency and traffic. With the command line, check the status from another terminal:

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

- **accelerated**: connections to an accelerated domain that went to a selected node. This should go up while downloading.
- **fallback**: connections to an accelerated domain that went through system DNS instead, because the selected nodes were unavailable or probing hadn't finished.
- **Measured node throughput**: real download rates per node, shown once large downloads have gone through it.
- **Domains (by traffic)**: the domains with the most traffic. A group shown as `-` means the domain isn't in the acceleration list.

### What to send back after testing

1. Download time (or speed) with and without the proxy.
2. The **domain log** `flacon-domains.log`. It sits in the same directory as the config file: `~/Library/Application Support/FlaCon/` on macOS, `%APPDATA%\FlaCon\` on Windows. The full path is printed on startup, and `flacon config get domain_log` shows it too. It records every domain the Switch accessed through the proxy, one per line as `time(UTC)  domain  group`, where `-` means not in the acceleration list. It shows whether the Switch used domains that aren't accelerated yet.
3. The output of `flacon status`.

---

## Using the command line

Double-clicking covers everyday use. To change settings (such as the port) or run the other commands below, open a terminal in the folder that contains `flacon`:

- **Windows**: open the folder in File Explorer, type `cmd` in the address bar and press Enter. Then run commands as `flacon config show`, `flacon status`, etc. (In PowerShell, write `.\flacon` instead of `flacon`.)
- **macOS**: open Terminal, type `cd ` (with a space), drag the folder onto the Terminal window, and press Enter. Then run commands as `./flacon config show`, `./flacon status`, etc.

The commands in this README are written as `flacon …`; on macOS and Linux, use `./flacon …` from that folder. Settings are saved in your user config directory, not in the program folder, so they survive when you download a newer version.

## Commands

| Command | Description |
|---|---|
| `flacon run [platform]` | Start the proxy, probe and select nodes in the background, print throughput every 5 seconds; Ctrl-C stops. The platform defaults to the `platforms` setting (Switch); `flacon run all` accelerates every supported platform for this run. `--port 8081` uses another port for this run only (not saved) |
| `flacon probe [platform]` | Probe without starting the proxy and print the node ranking per group. `-g switch-atum` probes one group, `-n 20` shows the top 20 |
| `flacon status` | Show the status of the running proxy (only on the computer running FlaCon); `--json` prints the raw data. If you changed the port with `run --port`, pass the same `--port` here |
| `flacon config show` | Show all settings, their current values, and the config file location |
| `flacon config set <key> <value>` | Change a setting and save it, e.g. `flacon config set port 8081` |
| `flacon config get <key>` / `unset <key>` | Read a setting / restore its default |
| `flacon config path` | Print the config file path |
| `flacon discover [platform]` | Query each group's CDN nodes from the viewpoint of 22 regions (Chinese provinces and ISPs, Hong Kong, Japan, Singapore, US, …) and mark nodes not in the built-in seeds. `--write-seeds <file>` writes the result as a seeds file |

Global options: `-c <file>` uses the given config file instead of the default one; `-v` / `-vv` prints more detailed logs, such as which node each connection used.

## Configuration

**No need to edit files by hand, use `flacon config`**:

```bash
flacon config show                  # all settings, current values and descriptions
flacon config set port 8081         # change the listen port (change it on the Switch too)
flacon config set domain_log ""     # disable the domain log
flacon config unset port            # restore the default
flacon config set platforms all     # accelerate every supported platform by default
```

### Platforms

FlaCon accelerates the **Switch** by default. Other domains still pass through the proxy, just without node selection. To pick platforms:

- For one run: `flacon run switch`, `flacon run ps` (PS4 / PS5) or `flacon run all`.
- As the default: `flacon config set platforms ps` or `all` (back to Switch only with `flacon config unset platforms`).

Enabling only the platforms you use makes startup probing and discovery faster.

Settings are stored in `flacon.toml` in the user config directory:

| OS | Location |
|---|---|
| macOS | `~/Library/Application Support/FlaCon/flacon.toml` |
| Windows | `%APPDATA%\FlaCon\flacon.toml` |
| Linux | `~/.config/FlaCon/flacon.toml` |

Without this file the defaults are used. It is created the first time you run `flacon config set`. All settings and their defaults are listed in [flacon.example.toml](flacon.example.toml).

## How it works

1. **Candidate nodes**: for each group of accelerated domains (e.g. `atum.hac.lp1.d4c.nintendo.net`, which the Switch uses to download games), candidate IPs come from three sources: system DNS, the built-in seeds in `data/seeds.json`, and **multi-region discovery** at runtime. Discovery queries DNS over HTTPS (AliDNS and DNSPod) with the subnet of each region attached (ECS). The CDN answers with edge nodes local to that subnet, which yields nodes across Chinese provinces and ISPs and abroad.
2. **Probing and verification**: each candidate IP gets a TCP connect plus TLS handshake, using the original domain as SNI. The certificate is verified against Nintendo's CA to make sure it's a genuine Nintendo CDN node. Nodes are scored by connect + handshake time and failure rate, and a primary plus 2 backups are selected. Probing repeats every 10 minutes, and a new node has to be more than 20% faster than the current primary to replace it, which avoids flapping.
3. **Proxy**: for an HTTPS connection the console first sends `CONNECT domain:443` to the proxy. If the domain is in the acceleration list, FlaCon tries the primary, then the backups, and falls back to system DNS if none connect. Other domains are resolved and connected normally. After that, bytes are forwarded as-is. Plain HTTP requests (PS game and update downloads) are forwarded with keep-alive, so the many range requests of a download reuse one connection to the node.
4. **Failover**: when the primary can't be reached, the same request moves on to a backup, which becomes the new primary. The failed node is put on a 60-second cooldown and a re-probe is triggered early.
5. **Measured throughput**: large connections (≥ 1 MB) through a selected node record their real download rate, shown under "Measured node throughput" in `flacon status`. Switch CDN downloads require the console's client certificate, so FlaCon can't download content itself to test throughput; real traffic is used instead.

### PlayStation specifics

PS game downloads (`gs2.ww.prod.dl.playstation.net` for PS4, `gst.prod.dl.playstation.net` for PS5) are plain HTTP, and Sony steers them by region across several CDNs: domestic CDNs inside mainland China, and CloudFront, Akamai, Fastly or Google elsewhere. Nodes of every vendor serve these domains, so FlaCon picks the best one across all of them. The console verifies package signatures itself.

- **Probing**: plain HTTP nodes are ranked by TCP connect time. A HEAD request in the first round checks that the node serves the domain, but its timing usually includes a trip to Sony's origin (the probed path isn't cached), so it isn't used for ranking.
- **HTTPS stays direct**: these groups are only accelerated for plain HTTP, because some mainland nodes don't serve HTTPS for these domains.
- **Where it helps**: if your DNS already hands out a node on your own ISP, FlaCon will usually pick the same kind of node. It helps most when DNS assigns a node on another ISP (e.g. a China Unicom line given China Mobile nodes), or when you use a public DNS far away.

## Proxy software

FlaCon works alongside proxy software (Clash, Surge, etc.) on the same computer:

- **System proxy**: no effect. FlaCon doesn't use the system proxy settings, so it connects to CDN nodes directly.
- **TUN / virtual adapter mode**: the proxy software takes over all traffic, which would make probing meaningless and could send downloads through its proxy servers. FlaCon detects this on startup and connects to CDN nodes through the physical network interface (Wi-Fi / Ethernet) instead, the same way proxy software keeps its own traffic out of its TUN. Everything else the console does (logging in, the store, …) still follows the proxy software's rules. The startup log says when this is active:

  ```
  Proxy software in TUN mode detected (traffic to 223.5.5.5 goes through 198.18.0.1). Connections to CDN nodes bypass it through en0 (192.168.1.23); other traffic still follows the proxy software's rules.
  ```

Settings: `flacon config set network.bypass_tun off` turns bypassing off. If the wrong interface is picked, name it with `flacon config set network.interface en0` (on Windows, the adapter name such as `Wi-Fi`).

## FAQ

**Switch connection test fails / can't connect to the proxy**
- Make sure FlaCon is running, the Switch and the computer are on the same router, and it isn't a guest network or Wi-Fi with AP isolation.
- Make sure the IP and port are the ones shown in the app or printed on startup. The computer's IP may change after switching networks or restarting the router.
- macOS: System Settings → Network → Firewall, allow incoming connections for FlaCon (or flacon). Windows: when the firewall prompt appears on first run, allow "Private networks".

**Startup warns that system DNS returned a non-public address, possibly because proxy software is running**
Proxy software is in TUN / fake-IP mode, but FlaCon couldn't bypass it (bypassing turned off, or no physical interface found). See [Proxy software](#proxy-software).

**"Port 8080 is used by another program" / "cannot listen on 0.0.0.0:8080"**
Use another port: in the app, Settings → Proxy port. On the command line, `flacon run --port 8081` for this run only, or `flacon config set port 8081` permanently. Change the port on the console too. The app and the command line share the same settings.

**The console can't go online after FlaCon stops**
That's how proxy mode works: all of the console's traffic goes through the proxy. Set the console's proxy setting back to "Off" / "Do Not Use".

## Current limitations

- Nodes are selected by latency (connect + handshake for HTTPS, connect for plain HTTP). Real download rates are only recorded and displayed for now; they don't affect selection yet.
- Only TCP connection failures are detected. A node that connects but downloads slowly is only replaced at the next re-probe.
- PS support hasn't been tested on a real console yet; its domain list may be incomplete.
- Bypassing proxy software's TUN mode is tested with Clash on macOS; on Windows and Linux it's built but not yet tested against real proxy software.
- The desktop app isn't code-signed or notarized yet, so macOS and Windows warn on first launch (see [Start](#2-start)). It has been tested on macOS; the Windows and Linux builds are new.

## Development

Building from source needs the Rust toolchain: <https://rustup.rs>, or `brew install rust` on macOS.

```bash
cargo build --release                                   # binary at target/release/flacon
cargo test --workspace                                  # tests
cargo clippy --workspace --all-targets -- -D warnings   # lints
cargo fmt --all                                         # formatting
```

The desktop app (`crates/gui`, Tauri + React) also needs Node.js and pnpm; see [crates/gui/README.md](crates/gui/README.md).

See [docs/PLAN.md](docs/PLAN.md) for the code structure and development plan (in Chinese).

## License

[MIT](LICENSE)
