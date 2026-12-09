//! `flacon run`: start the proxy, probe and select nodes in the background, report throughput periodically.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use flacon_core::config::Config;
use flacon_core::engine::Engine;
use flacon_core::netenv::NetEnv;
use flacon_core::proxy;
use tokio::net::TcpListener;

use crate::fmt;

/// Throughput report interval.
const REPORT_EVERY: Duration = Duration::from_secs(5);

pub async fn run(config: Config, net: Option<NetEnv>) -> Result<()> {
    let engine = Engine::new(config)?;
    let listen = engine.config().listen;
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| {
            let next = listen.port().wrapping_add(1).max(1);
            format!(
                "cannot listen on {listen}; the port may be in use.\n  Use another port for this run: flacon run --port {next}\n  Change it permanently:         flacon config set port {next}"
            )
        })?;
    let addr = listener.local_addr()?;
    print_banner(&engine, addr, net.as_ref());

    tokio::spawn(proxy::serve(engine.clone(), listener));
    tracing::info!("Probing nodes (accelerated domains use system DNS until this finishes)…");
    // Scheduler: probe → discovery → periodic re-probe / early re-probe on failure
    tokio::spawn(engine.clone().run());
    tokio::spawn(report(engine.clone()));

    tokio::signal::ctrl_c()
        .await
        .context("cannot listen for Ctrl-C")?;
    print_summary(&engine);
    Ok(())
}

/// A note about proxy software in TUN mode, if detected.
pub fn describe_net(net: &NetEnv) -> Option<String> {
    let (dst, via) = net.tunneled.first()?;
    Some(match &net.bypass {
        Some(i) => format!(
            "Proxy software in TUN mode detected (traffic to {dst} goes through {via}). Connections to CDN nodes bypass it through {} ({}); other traffic still follows the proxy software's rules.",
            i.name, i.ip
        ),
        None => format!(
            "Proxy software in TUN mode detected (traffic to {dst} goes through {via}), but bypassing is off or no physical network interface was found: probing and downloads go through the proxy software. Turn it on with `flacon config set network.bypass_tun on`, or name the interface with `flacon config set network.interface <name>`."
        ),
    })
}

fn print_banner(engine: &Engine, addr: SocketAddr, net: Option<&NetEnv>) {
    let host = if addr.ip().is_unspecified() {
        // Under TUN the routing table points at the virtual interface, so use the detected LAN one
        net.and_then(|n| n.lan.as_ref())
            .map(|l| IpAddr::V4(l.ip))
            .or_else(lan_ip)
            .map_or_else(|| "<this machine's LAN IP>".to_owned(), |ip| ip.to_string())
    } else {
        addr.ip().to_string()
    };
    let groups: Vec<_> = engine.groups().iter().map(|g| g.id.as_str()).collect();
    eprintln!(
        "FlaCon {} started, listening on {addr}",
        flacon_core::VERSION
    );
    let names: Vec<_> = engine.platforms().iter().map(|p| p.name.as_str()).collect();
    eprintln!("Platforms: {}", names.join(", "));
    eprintln!("Acceleration groups: {}", groups.join(", "));
    if let Some(log) = engine.domain_log() {
        eprintln!("Domain log: {}", log.path().display());
    }
    for setup in engine.platforms().iter().flat_map(|p| &p.setup) {
        eprintln!();
        eprintln!("On your {}: {}", setup.console, setup.path);
        eprintln!("  {}", setup.values_for(&host, addr.port()));
    }
    eprintln!();
    eprintln!(
        "Note: the console loses internet access once FlaCon stops; turn its proxy setting off again. Press Ctrl-C to stop."
    );
    eprintln!();
}

/// This machine's LAN IP: "connect" a UDP socket to a public address (nothing is sent) and read the local address.
fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("223.5.5.5:53").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Report throughput periodically; stay quiet when idle.
async fn report(engine: Arc<Engine>) {
    let mut tick = tokio::time::interval(REPORT_EVERY);
    tick.tick().await;
    let mut prev = engine.stats.counters();
    let mut prev_at = Instant::now();
    loop {
        tick.tick().await;
        let now = engine.stats.counters();
        let secs = prev_at.elapsed().as_secs_f64();
        let down = (now.bytes_down - prev.bytes_down) as f64 / secs;
        let up = (now.bytes_up - prev.bytes_up) as f64 / secs;
        if now.bytes_down != prev.bytes_down
            || now.bytes_up != prev.bytes_up
            || now.connections_active != prev.connections_active
        {
            tracing::info!(
                "↓ {}  ↑ {}  active {}  total: accelerated {} / fallback {} / failed {}",
                fmt::rate(down),
                fmt::rate(up),
                now.connections_active,
                now.connections_accelerated,
                now.connections_fallback,
                now.connections_failed,
            );
        }
        prev = now;
        prev_at = Instant::now();
    }
}

fn print_summary(engine: &Engine) {
    let st = engine.status();
    let c = &st.counters;
    eprintln!();
    eprintln!(
        "Stopped. Ran {}, connections {} (accelerated {}, fallback {}, failed {}), ↓ {} ↑ {}",
        fmt::duration(c.uptime_secs),
        c.connections_total,
        c.connections_accelerated,
        c.connections_fallback,
        c.connections_failed,
        fmt::bytes(c.bytes_down),
        fmt::bytes(c.bytes_up),
    );
    for d in st.domains.iter().take(10) {
        eprintln!(
            "  {:<45} {:<14} ↓ {:>10}  conns {}",
            d.domain,
            d.group.as_deref().unwrap_or("-"),
            fmt::bytes(d.bytes_down),
            d.connections
        );
    }
}
