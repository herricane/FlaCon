//! Coexisting with proxy software on this machine.
//!
//! - **System proxy** settings don't affect FlaCon: it never reads them, so its own connections
//!   go out directly.
//! - **TUN / VPN mode** does: the proxy software's virtual interface becomes the route for some
//!   or all destinations. Probes would then be answered by its local network stack (connect
//!   times of ~1 ms) and connections to the chosen nodes would leave through whatever its rules
//!   say, possibly a far-away proxy server, which defeats node selection.
//!
//! When TUN mode is detected, connections to CDN nodes (probes, discovery queries and the
//! proxy's connections to selected nodes) are bound to the physical LAN interface, the same
//! technique proxy software uses to keep its own traffic out of its TUN. Everything else (other
//! domains, and the system-DNS fallback, whose answers are fake IPs under TUN) still follows the
//! proxy software's rules.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{OnceLock, RwLock};

use tokio::net::{TcpSocket, TcpStream};

use crate::config::NetworkConfig;

/// A network interface with an IPv4 address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iface {
    pub name: String,
    pub index: u32,
    pub ip: Ipv4Addr,
}

/// What [`detect`] found.
#[derive(Debug, Clone, Default)]
pub struct NetEnv {
    /// The physical LAN interface (where consoles reach this machine).
    pub lan: Option<Iface>,
    /// Destinations whose route leaves through a non-physical interface, with that interface's
    /// local address: a sign of TUN / VPN mode.
    pub tunneled: Vec<(Ipv4Addr, IpAddr)>,
    /// Interface that connections to CDN nodes are bound to, if bypassing.
    pub bypass: Option<Iface>,
}

impl NetEnv {
    /// TUN / VPN mode appears to be active.
    pub fn tun_detected(&self) -> bool {
        !self.tunneled.is_empty()
    }
}

/// Destinations whose routes are checked: a mainland DNS server, Akamai and other foreign
/// ranges. Split-routing setups often send mainland addresses direct and the rest through TUN.
const ROUTE_CHECKS: [Ipv4Addr; 4] = [
    Ipv4Addr::new(223, 5, 5, 5),
    Ipv4Addr::new(23, 32, 0, 1),
    Ipv4Addr::new(13, 32, 0, 1),
    Ipv4Addr::new(8, 8, 8, 8),
];

/// Detects the LAN interface and whether TUN / VPN mode is active.
pub fn detect(cfg: &NetworkConfig) -> NetEnv {
    let all = interfaces();
    let physical: Vec<&Candidate> = all.iter().filter(|c| !c.is_virtual).collect();
    let routes: Vec<(Ipv4Addr, IpAddr)> = ROUTE_CHECKS
        .iter()
        .filter_map(|&dst| route_source(dst).map(|src| (dst, src)))
        .collect();

    let lan = match cfg.interface.as_deref().filter(|s| !s.is_empty()) {
        Some(name) => {
            let found = all.iter().find(|c| c.iface.name == name);
            if found.is_none() {
                tracing::warn!(interface = name, "configured network.interface not found");
            }
            found.map(|c| c.iface.clone())
        }
        None => {
            // Prefer the physical interface that the routing table actually uses
            let routed = physical
                .iter()
                .find(|c| routes.iter().any(|(_, src)| *src == IpAddr::V4(c.iface.ip)));
            routed
                .or_else(|| physical.iter().max_by_key(|c| c.rank))
                .map(|c| c.iface.clone())
        }
    };
    let tunneled: Vec<_> = routes
        .into_iter()
        .filter(|(_, src)| !physical.iter().any(|c| IpAddr::V4(c.iface.ip) == *src))
        .collect();
    let bypass = if cfg.bypass_tun && !tunneled.is_empty() {
        lan.clone()
    } else {
        None
    };
    NetEnv {
        lan,
        tunneled,
        bypass,
    }
}

/// The address consoles should use as their proxy server: the detected physical LAN interface,
/// or else the source address of the default route.
pub fn console_ip(env: &NetEnv) -> Option<IpAddr> {
    env.lan
        .as_ref()
        .map(|l| IpAddr::V4(l.ip))
        .or_else(default_route_ip)
}

/// Source address of the default route: "connect" a UDP socket to a public address (nothing is
/// sent) and read the local address. Under TUN this is the virtual interface, so prefer
/// [`NetEnv::lan`].
pub fn default_route_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("223.5.5.5:53").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Interface CDN connections are bound to. Replaced on every [`install`], so an embedder (the GUI)
/// can re-detect the network each time acceleration starts.
static BYPASS: RwLock<Option<Iface>> = RwLock::new(None);

/// Prepares an outbound socket before it connects (e.g. binds it to a network).
pub type SocketHook = Box<dyn Fn(&socket2::Socket) -> io::Result<()> + Send + Sync>;

static HOOK: OnceLock<SocketHook> = OnceLock::new();

/// For embedders that bypass a VPN their own way, used instead of interface binding.
///
/// On Android, proxy apps run as a VPN (`VpnService`) and ordinary apps can't bind sockets to
/// an interface. The app instead detects the VPN with `NetworkCapabilities.TRANSPORT_VPN` and
/// installs a hook that calls `Network.bindSocket` for the underlying Wi-Fi network (allowed
/// when the VPN permits bypassing; otherwise users exclude FlaCon in the proxy app).
pub fn install_socket_hook(hook: SocketHook) {
    let _ = HOOK.set(hook);
}

/// Makes [`connect`] bind to `env.bypass` from now on (or stop binding, if it is None).
pub fn install(env: &NetEnv) {
    *BYPASS.write().unwrap_or_else(|e| e.into_inner()) = env.bypass.clone();
}

/// The interface CDN connections are bound to, if bypassing TUN.
pub fn bypass() -> Option<Iface> {
    BYPASS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Connects to a CDN node (or a DoH resolver), bypassing TUN when [`install`]ed. If binding
/// fails, falls back to a normal connection (and says so once).
pub async fn connect(addr: SocketAddr) -> io::Result<TcpStream> {
    if let Some(hook) = HOOK.get() {
        return hooked_socket(addr, hook)?.connect(addr).await;
    }
    let Some(iface) = bypass() else {
        return TcpStream::connect(addr).await;
    };
    match bound_socket(addr, &iface) {
        Ok(socket) => socket.connect(addr).await,
        Err(e) => {
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Relaxed) {
                tracing::warn!(interface = %iface.name, "cannot bind connections to the interface, connecting normally: {e}");
            }
            TcpStream::connect(addr).await
        }
    }
}

fn hooked_socket(addr: SocketAddr, hook: &SocketHook) -> io::Result<TcpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
    hook(&socket)?;
    socket.set_nonblocking(true)?;
    Ok(TcpSocket::from_std_stream(socket.into()))
}

fn bound_socket(addr: SocketAddr, iface: &Iface) -> io::Result<TcpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
    bind_to_interface(&socket, iface.index, addr.is_ipv4())?;
    socket.set_nonblocking(true)?;
    Ok(TcpSocket::from_std_stream(socket.into()))
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "android"
))]
fn bind_to_interface(socket: &socket2::Socket, index: u32, v4: bool) -> io::Result<()> {
    let index = std::num::NonZeroU32::new(index);
    if v4 {
        socket.bind_device_by_index_v4(index)
    } else {
        socket.bind_device_by_index_v6(index)
    }
}

#[cfg(windows)]
fn bind_to_interface(socket: &socket2::Socket, index: u32, v4: bool) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, SOCKET_ERROR, setsockopt,
    };
    // IPv4 takes the index in network byte order, IPv6 in host byte order
    let (level, name, value) = if v4 {
        (IPPROTO_IP, IP_UNICAST_IF, index.to_be())
    } else {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, index)
    };
    // SAFETY: the socket handle is valid for the call, and optval points to a live u32 whose
    // size is passed as optlen.
    let rc = unsafe {
        setsockopt(
            socket.as_raw_socket() as usize,
            level,
            name,
            (&raw const value).cast(),
            size_of::<u32>() as i32,
        )
    };
    if rc == SOCKET_ERROR {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "android",
    windows
)))]
fn bind_to_interface(_: &socket2::Socket, _: u32, _: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "binding to an interface is not supported on this platform",
    ))
}

/// The local address the routing table picks for `dst` (a UDP "connect" sends nothing).
fn route_source(dst: Ipv4Addr) -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect((dst, 53)).ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

struct Candidate {
    iface: Iface,
    is_virtual: bool,
    /// Higher is a more likely LAN interface.
    rank: u8,
}

/// IPv4 interfaces that are up, excluding loopback and link-local addresses.
fn interfaces() -> Vec<Candidate> {
    let Ok(list) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|i| i.oper_status != if_addrs::IfOperStatus::Down)
        .filter_map(|i| {
            let if_addrs::IfAddr::V4(v4) = &i.addr else {
                return None;
            };
            let ip = v4.ip;
            if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                return None;
            }
            let is_virtual = i.is_p2p || is_fake_ip_range(ip) || looks_virtual(&i.name);
            let rank = u8::from(ip.is_private()) * 2 + u8::from(looks_physical(&i.name));
            Some(Candidate {
                iface: Iface {
                    name: i.name,
                    index: i.index.unwrap_or(0),
                    ip,
                },
                is_virtual,
                rank,
            })
        })
        .collect()
}

/// 198.18.0.0/15: used by proxy software for TUN addresses and fake-IP DNS answers.
pub fn is_fake_ip_range(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 198 && (b & 0xfe) == 18
}

/// Interface names of TUN adapters, VPNs, VMs and containers.
fn looks_virtual(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "utun",
        "tun",
        "tap",
        "wg",
        "ipsec",
        "ppp",
        "gif",
        "stf",
        "awdl",
        "llw",
        "anpi",
        "bridge",
        "vmnet",
        "vboxnet",
        "docker",
        "veth",
        "br-",
        "virbr",
        "zt",
        "tailscale",
        "meta",
        "clash",
        "mihomo",
        "sing",
        "wintun",
        "wireguard",
        "openvpn",
        "vethernet",
        "vmware",
        "virtualbox",
        "hyper-v",
        "npcap",
        "loopback",
    ];
    let n = name.to_ascii_lowercase();
    PREFIXES.iter().any(|p| n.starts_with(p)) || n.contains("virtual") || n.contains("tap-windows")
}

/// Typical names of Ethernet / Wi-Fi interfaces.
fn looks_physical(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "en",
        "eth",
        "wl",
        "wi-fi",
        "wifi",
        "wlan",
        "ethernet",
        "以太网",
    ];
    let n = name.to_ascii_lowercase();
    PREFIXES.iter().any(|p| n.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_heuristics() {
        for v in [
            "utun4",
            "Meta",
            "Clash",
            "sing-box",
            "wg0",
            "vEthernet (WSL)",
            "tailscale0",
        ] {
            assert!(looks_virtual(v), "{v}");
        }
        for p in ["en0", "eth0", "Wi-Fi", "Ethernet", "wlan0", "以太网"] {
            assert!(!looks_virtual(p), "{p}");
            assert!(looks_physical(p), "{p}");
        }
    }

    #[test]
    fn fake_ip_range() {
        assert!(is_fake_ip_range(Ipv4Addr::new(198, 18, 0, 1)));
        assert!(is_fake_ip_range(Ipv4Addr::new(198, 19, 255, 254)));
        assert!(!is_fake_ip_range(Ipv4Addr::new(198, 20, 0, 1)));
        assert!(!is_fake_ip_range(Ipv4Addr::new(192, 168, 1, 2)));
    }

    #[test]
    fn detect_finds_a_lan_interface_here() {
        // Machine-dependent, but every CI runner and dev machine has some non-loopback IPv4
        let env = detect(&NetworkConfig::default());
        if let Some(lan) = &env.lan {
            assert!(!lan.ip.is_loopback());
        }
        // Without an explicit interface, nothing is bypassed unless TUN is detected
        assert_eq!(
            env.bypass.is_some(),
            env.tun_detected() && env.lan.is_some()
        );
    }

    #[tokio::test]
    async fn connect_works_without_bypass() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        connect(addr).await.unwrap();
    }

    #[tokio::test]
    async fn bound_socket_reaches_a_local_listener_through_the_lan_interface() {
        // Bind to the LAN interface and connect to a listener on that interface's own address
        let env = detect(&NetworkConfig::default());
        let Some(lan) = env.lan.filter(|l| l.index != 0) else {
            return; // no usable interface on this machine
        };
        let Ok(l) = tokio::net::TcpListener::bind((lan.ip, 0)).await else {
            return;
        };
        let addr = l.local_addr().unwrap();
        let socket = bound_socket(addr, &lan).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), socket.connect(addr))
            .await
            .expect("timed out")
            .unwrap();
    }
}
