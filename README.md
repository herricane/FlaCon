<div align="center">
  <img src="crates/gui/app-icon.png" width="112" alt="FlaCon icon">
  <h1>FlaCon</h1>
  <p><b>Faster game console downloads, using the fastest official CDN node near you.<br>Runs entirely on your own computer.</b></p>
  <p><a href="https://flacon.top"><b>flacon.top</b></a> · English · <a href="README.zh-CN.md">简体中文</a></p>
  <a href="https://github.com/herricane/FlaCon/releases"><img src="https://img.shields.io/github/v/release/herricane/FlaCon?include_prereleases&label=version&style=flat-square" alt="Version"></a>
  <a href="https://github.com/herricane/FlaCon/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/herricane/FlaCon/ci.yml?branch=main&label=CI&style=flat-square" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square" alt="License"></a>
</div>

<p align="center">
  <img src="docs/img/app.png" alt="The FlaCon desktop app in light and dark mode" width="760">
</p>

> [!WARNING]
> **Your console loses internet access when FlaCon stops.** When you're not using it, turn the console's proxy setting back off.

## Features

- **Picks the fastest node.** FlaCon probes the console maker's **official** CDN edge nodes from your computer and sends downloads to the fastest one, re-checking as conditions change.
- **Routing only.** No decryption, no tampering, no caching. Your console still verifies everything it downloads, as it always did. See [Safety and privacy](#safety-and-privacy).
- **Fully local.** No servers of ours, no account, nothing uploaded anywhere.
- **Switch and PlayStation.** Nintendo Switch and Switch 2, plus PS4 and PS5 (preview: not yet tested on a real console).
- **Computer, phone or terminal.** The same engine as a one-button desktop app for macOS, Windows and Ubuntu / Debian, as an Android app, and as a `flacon` command for servers and scripts.
- **Works alongside proxy software.** Clash, Surge and the like can stay on, including TUN mode. See [Works with Clash or Surge](#does-it-work-with-clash-or-surge).

## Quick start

You need a computer (macOS, Windows or Linux) or an Android phone on the **same local network** as the console, kept on while you download. "Same network" means the same router: a wired computer with a console on Wi-Fi is fine. A **guest network**, or Wi-Fi with **AP / client isolation**, doesn't work, because devices there can't reach each other.

### 1. Install

Download from [flacon.top](https://flacon.top) or [Releases](https://github.com/herricane/FlaCon/releases):

| System | File | First launch |
|---|---|---|
| macOS (Apple silicon and Intel) | `FlaCon-<version>-macos-universal.dmg` | Drag FlaCon to Applications. It isn't notarized by Apple yet, so the first launch is blocked: go to System Settings → Privacy & Security and click **Open Anyway** (once). |
| Windows 10 / 11 | `FlaCon-<version>-windows-x86_64-setup.exe` | If SmartScreen says "Windows protected your PC", click **More info → Run anyway**. The installer fetches Microsoft Edge WebView2 if it's missing (Windows 11 has it). |
| Ubuntu / Debian (x86_64) | `FlaCon-<version>-linux-amd64.deb` | `sudo apt install ./FlaCon-<version>-linux-amd64.deb`, then open FlaCon from the app list. |
| Android 7+ | `FlaCon-<version>-android.apk` | Open the file on the phone and allow installing from unknown sources. A phone on the same Wi-Fi as the console works on its own, with no computer involved. |

Prefer a terminal? See [Command line](#command-line).

### 2. Start accelerating

1. Open FlaCon and pick your console: **Switch**, **PlayStation** or **Both**.
2. Click the big ring. FlaCon finds the fastest nodes in a few seconds and then shows the live download speed.
3. If the system asks whether FlaCon may accept incoming network connections, choose **Allow** (on Windows, allow private networks). Otherwise the console can't connect.

Below the ring, **Console setup** shows the **Server** and **Port** to enter on your console, with a **Copy** button.

On a computer, closing the window doesn't stop acceleration: FlaCon keeps running in the menu bar (macOS) or the notification area (Windows, Linux). Click that icon for a small panel with the ring and the address; right-click it to open the window, start or stop, or quit. **Settings → General** can make closing the window quit instead, and on macOS hide the Dock icon.

On Android there's no menu bar. Acceleration runs in a foreground service, so closing the app or switching to another one doesn't stop it; the notification has a **Stop** button.

### 3. Point your console at FlaCon

Use the Server and Port from the app. **How to set up my console** in the app shows the same steps with your values filled in.

**Switch / Switch 2**
1. System Settings → Internet → Internet Settings → select your network → **Change Settings**.
2. **Proxy Settings: On**. Server: the app's Server (e.g. `192.168.1.23`). Port: the app's Port (default `8080`). Authentication: Off.
3. **Save**, then run the **connection test**. If it connects, the proxy works.

**PS5**: Settings → Network → Settings → Set Up Internet Connection → highlight your network, press **Options** → **Advanced Settings** → Proxy Server: **Use**, then enter the Server and Port.

**PS4**: Settings → Network → Set Up Internet Connection → Use Wi-Fi / Use a LAN Cable → **Custom**. Keep the other options at Automatic / Do Not Specify / Do Not Use; at **Proxy Server** choose **Use** and enter the Server and Port.

Now download as usual on the console.

### 4. Stop

Click the ring again (on Android, **Stop** in the notification), then **turn the console's proxy setting back off**.

## Safety and privacy

FlaCon only chooses **where** your console's downloads come from. It never changes **what** is downloaded.

- **HTTPS is passed through untouched.** FlaCon can't read or alter it, and the console checks the server certificates itself, as it always does.
- **Only genuine nodes are used.** For the Switch and Switch 2, every candidate node must present a certificate that chains to Nintendo's CA for the real domain name, or it's discarded.
- **PlayStation downloads** are plain HTTP, but the console verifies each package's signature, so a node can't slip in modified content.
- **Nothing leaves your computer.** There are no FlaCon servers and no telemetry. FlaCon contacts only the CDN nodes it probes, and public DNS (AliDNS and DNSPod) to discover them.
- **What stays on disk**: your settings, and a **domain log** that lists the domain names the console accessed (not addresses or content), to help find domains worth accelerating. Turn it off with `flacon config set domain_log ""`. The app also keeps `flacon.log` in the same folder: the nodes it chose, and the size and speed of each download (host names only, never what was downloaded). It's capped at about 4 MB.
- **Who can use the proxy**: devices on your local network, with no password; connections from public internet addresses are refused. Stop FlaCon when you're done, and don't run it on a public network such as a café's Wi-Fi.

## How it works

1. **Candidate nodes**: for each group of accelerated domains (e.g. `atum.hac.lp1.d4c.nintendo.net`, which the Switch uses to download games), candidate IPs come from three sources: system DNS, the built-in seeds in `data/seeds.json`, and **multi-region discovery** at runtime. Discovery queries DNS over HTTPS (AliDNS and DNSPod) with the subnet of each region attached (ECS). The CDN answers with edge nodes local to that subnet, which yields nodes across Chinese provinces and ISPs and abroad.
2. **Probing and verification**: each candidate gets a TCP connect plus TLS handshake, using the original domain as SNI. The certificate is verified against Nintendo's CA to make sure it's a genuine Nintendo CDN node. Nodes are scored by connect + handshake time and failure rate, and a primary plus 2 backups are selected.
3. **Proxy**: for an HTTPS connection the console first sends `CONNECT domain:443`. If the domain is in the acceleration list, FlaCon tries the primary, then the backups, and falls back to system DNS if none connect. Other domains are resolved and connected normally. After that, bytes are forwarded as-is. Plain HTTP requests (PlayStation downloads) are forwarded with keep-alive, so the many range requests of a download reuse one connection to the node.
4. **Staying on the best node**:
   - Startup begins with a quick round (one handshake per candidate) so acceleration starts within about 2 seconds; a full round follows at once and takes the best node it finds.
   - Discovery runs in the background after startup (about 25 seconds) and probes again, switching only to a clearly faster node.
   - Every minute it re-measures the nodes in use and the 10 best of the last full round; every 10 minutes it re-probes all candidates. It only switches when a node is more than 20% faster, which avoids flapping.
   - When the node in use can't be reached, the same request moves on to a backup, which becomes the new primary. The failed node cools down for 60 seconds and a re-probe starts early.
5. **Updated without a new release**: the domain list, seeds and CA certificates are also published as a signed bundle on flacon.top. The app fetches it in the background, checks the signature against a key built into the app, and uses it the next time acceleration starts; otherwise it uses the data built into the app.
6. **Measured throughput**: large connections (≥ 1 MB) through a selected node record their real download rate, shown in `flacon status`. Switch downloads require the console's client certificate, so FlaCon can't test download speed itself; real traffic is used instead.

**PlayStation specifics**: PS game downloads (`gs2.ww.prod.dl.playstation.net` for PS4, `gst.prod.dl.playstation.net` for PS5) are plain HTTP, and Sony steers them by region across several CDNs: domestic CDNs inside mainland China, and CloudFront, Akamai, Fastly or Google elsewhere. Every vendor's nodes serve these domains, so FlaCon picks the best one across all of them.
- **Probing**: plain HTTP nodes are ranked by TCP connect time. A HEAD request in the first round checks that the node serves the domain, but its timing usually includes a trip to Sony's origin, so it isn't used for ranking.
- **HTTPS stays direct**: these groups are only accelerated for plain HTTP, because some mainland nodes don't serve HTTPS for these domains.
- **Where it helps**: if your DNS already hands out a node on your own ISP, FlaCon will usually pick the same kind of node. It helps most when DNS assigns a node on another ISP (e.g. a China Unicom line given China Mobile nodes), or when you use a public DNS far away.

## Command line

The command-line program `flacon` has the same engine as the app. It's handy on a machine without a desktop, for scripting, and for diagnostics.

### Install and run

Download the archive for your system from [Releases](https://github.com/herricane/FlaCon/releases) and extract it. It's a single program with nothing to install.

| System | File |
|---|---|
| macOS (Apple silicon and Intel) | `flacon-<version>-macos-universal.tar.gz` |
| Windows | `flacon-<version>-windows-x86_64.zip` |
| Linux (x86_64) | `flacon-<version>-linux-x86_64.tar.gz` |

- **Windows**: double-click `flacon.exe`. A console window shows the status; keep it open while you download.
- **macOS**: double-click `flacon` in Finder; it opens in Terminal. If macOS says it "cannot be opened because the developer cannot be verified", run `xattr -d com.apple.quarantine flacon` once in that folder, or click "Allow Anyway" in System Settings → Privacy & Security.
- **Linux**: run `./flacon` in the extracted folder.

`flacon` with no arguments is the same as `flacon run`. It listens on port 8080 and prints the Server and Port to enter on the console, plus the setup steps for each enabled console:

```
FlaCon 0.1.0 started, listening on 0.0.0.0:8080
Platforms: Nintendo Switch / Switch 2
Acceleration groups: switch-atum, switch-atumn, switch-sun, switch-aqua, switch2-atum, switch2-atumn, switch2-sni
Domain log: /Users/you/Library/Application Support/FlaCon/flacon-domains.log

On your Switch / Switch 2: System Settings → Internet → Internet Settings → (your network) → Change Settings → Proxy Settings
  Proxy Settings: On    Server: 192.168.1.23    Port: 8080    Authentication: Off
```

Acceleration is active once each group logs a `node selected` line, a few seconds later. Press **Ctrl-C** to stop; it prints a summary of the session.

To run other commands, open a terminal in the folder that contains `flacon`:
- **Windows**: type `cmd` in File Explorer's address bar and press Enter, then run `flacon …` (in PowerShell, `.\flacon …`).
- **macOS / Linux**: `cd` into the folder (on macOS, type `cd ` and drag the folder onto Terminal), then run `./flacon …`.

### Commands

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

Global options: `-c <file>` uses another config file; `-v` / `-vv` prints more detailed logs, such as which node each connection used.

### Configuration

No setup is needed: the defaults listen on port 8080 with the domain log on. Change settings with `flacon config` instead of editing files by hand:

```bash
flacon config show                  # all settings, current values and descriptions
flacon config set port 8081         # change the listen port (change it on the console too)
flacon config set platforms all     # accelerate every supported platform by default
flacon config set domain_log ""     # turn the domain log off
flacon config unset port            # restore the default
```

**Platforms**: FlaCon accelerates the Switch by default; other domains still go through the proxy, just without node selection. Pick platforms for one run with `flacon run switch`, `flacon run ps` (PS4 / PS5) or `flacon run all`, or as the default with `flacon config set platforms ps` (or `all`). Enabling only the platforms you use makes probing faster.

Settings live in `flacon.toml` in your user config directory, shared by the app and the command line, so they survive updates. All settings and their defaults are listed in [flacon.example.toml](flacon.example.toml).

| OS | Location |
|---|---|
| macOS | `~/Library/Application Support/FlaCon/flacon.toml` |
| Windows | `%APPDATA%\FlaCon\flacon.toml` |
| Linux | `~/.config/FlaCon/flacon.toml` |

## FAQ

### The console's connection test fails, or it can't connect to the proxy
- Make sure FlaCon is running (the ring is on), the console and the computer are on the same router, and it isn't a guest network or Wi-Fi with AP isolation.
- Check that the Server and Port on the console match the app. The computer's IP can change after switching networks or restarting the router.
- Allow FlaCon through the firewall. macOS: System Settings → Network → Firewall. Windows: allow "Private networks" when prompted, or in Windows Security → Firewall → Allow an app.

### "Port 8080 is used by another program."
Pick another port in Settings → Proxy port (command line: `flacon config set port 8081`), and change the port on the console too. The app and the command line share the same settings.

### The console can't go online after FlaCon stops
That's how a proxy works: all of the console's traffic goes through it. Turn the console's proxy setting back off.

### The speed doesn't look faster
FlaCon helps most when your DNS hands the console a slow or far-away node. If your ISP's DNS already picks a good one, there's less to gain, and it can't help when the bottleneck is elsewhere on the way. To compare properly, see [How do I measure whether it helps?](#how-do-i-measure-whether-it-helps)

### Does it work with Clash or Surge?
Yes, and you usually don't need to change anything.
- **System proxy**: no effect, since FlaCon doesn't use the system proxy settings and connects to CDN nodes directly.
- **TUN / virtual adapter mode**: the proxy software would take over all traffic, which makes probing meaningless and could send downloads through its proxy servers. FlaCon detects this and connects to CDN nodes through the physical network interface (Wi-Fi / Ethernet) instead, the same way proxy software keeps its own traffic out of its TUN. Everything else the console does (signing in, the store, …) still follows the proxy software's rules. The app's **Details** panel says when the bypass is active.

To turn the bypass off, switch off **Go around proxy software (TUN)** in the app's Settings, or run `flacon config set network.bypass_tun off`. If the wrong interface is picked, name it with `flacon config set network.interface en0` (on Windows, the adapter name such as `Wi-Fi`). On Android every proxy app is a VPN, so instead add FlaCon to that app's list of apps that bypass it.

### A warning says system DNS returned a non-public address
Proxy software is in TUN / fake-IP mode, but FlaCon couldn't bypass it (the bypass is off, or no physical interface was found). See [Does it work with Clash or Surge?](#does-it-work-with-clash-or-surge)

### How do I measure whether it helps?
Consoles don't show a reliable live speed, so compare **the time it takes to download the same game**:
1. Pick a game or demo of a few GB. If it's installed, delete the software (not the save data), then download it again.
2. Download it once **without the proxy** and time it, or note the progress after 2 minutes.
3. Delete it, **turn the proxy on**, download again and time it the same way.
4. Ideally **alternate a few times** (off → on → off → on). Network speed varies over the day, and the CDN may have the content cached the second time, so a single comparison isn't reliable.

The app's ring shows the throughput passing through FlaCon as a reference; with the command line, it's printed every 5 seconds, and `flacon status` in another terminal shows connections, traffic per domain and the nodes in use.

### What should I send with a bug report?
Open an [issue](https://github.com/herricane/FlaCon/issues) with:
1. Download time (or speed) with and without the proxy, and your console model.
2. The **domain log** `flacon-domains.log`, next to the config file (`flacon config get domain_log` prints the path). It lists the domains the console accessed through the proxy, one per line as `time(UTC)  domain  group`, where `-` means not accelerated yet.
3. With the app, `flacon.log` from the same folder; with the command line, the output of `flacon status`.

### What isn't finished yet?
- Nodes are selected by latency (connect + handshake for HTTPS, connect for plain HTTP). Real download rates are recorded and shown, but don't affect selection yet.
- Only connection failures are detected. A node that connects but downloads slowly is only replaced at the next re-probe.
- PS4 / PS5 support hasn't been tested on a real console, so its domain list may be incomplete.
- Bypassing proxy software's TUN mode is tested with Clash on macOS; on Windows and Linux it's built but not yet tried against real proxy software.
- Nothing is code-signed or notarized, so macOS and Windows warn on first launch.
- The Android app is built but hasn't been tested on a phone yet.

## Development

FlaCon is written in Rust. `cargo build --release` builds the command line at `target/release/flacon`; `cargo test --workspace` runs the tests, and `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all` keep it tidy. The desktop and Android apps need Node.js and pnpm as well; see [crates/gui/README.md](crates/gui/README.md) (the APK is built by `scripts/android.sh`). The website ([flacon.top](https://flacon.top)) is plain static files in `website/`. Design notes are in [docs/design/DESIGN.md](docs/design/DESIGN.md) and the development plan in [docs/PLAN.md](docs/PLAN.md) (in Chinese).

## License

[MIT](LICENSE)
