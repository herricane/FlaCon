//! `flacon run`：启动代理，后台测速选点，定时输出吞吐。

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use flacon_core::config::Config;
use flacon_core::engine::Engine;
use flacon_core::proxy;
use tokio::net::TcpListener;

use crate::fmt;

/// 吞吐汇报间隔。
const REPORT_EVERY: Duration = Duration::from_secs(5);

pub async fn run(config: Config) -> Result<()> {
    let engine = Engine::new(config)?;
    let listen = engine.config().listen;
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| {
            let next = listen.port().wrapping_add(1).max(1);
            format!(
                "无法监听 {listen}，端口可能被占用。\n  临时换端口：flacon run --port {next}\n  永久修改：  flacon config set port {next}"
            )
        })?;
    let addr = listener.local_addr()?;
    print_banner(&engine, addr);

    tokio::spawn(proxy::serve(engine.clone(), listener));
    {
        let engine = engine.clone();
        tokio::spawn(async move {
            tracing::info!("开始测速（期间加速域名暂时走系统解析）…");
            engine.probe_all().await;
            tracing::info!("测速完成，加速已生效");
        });
    }
    tokio::spawn(report(engine.clone()));

    tokio::signal::ctrl_c().await.context("无法监听 Ctrl-C")?;
    print_summary(&engine);
    Ok(())
}

fn print_banner(engine: &Engine, addr: SocketAddr) {
    let host = if addr.ip().is_unspecified() {
        lan_ip().map_or_else(|| "<本机局域网 IP>".to_owned(), |ip| ip.to_string())
    } else {
        addr.ip().to_string()
    };
    let groups: Vec<_> = engine.groups().iter().map(|g| g.id.as_str()).collect();
    eprintln!("FlaCon {} 已启动，监听 {addr}", flacon_core::VERSION);
    eprintln!("加速组：{}", groups.join(", "));
    if let Some(log) = engine.domain_log() {
        eprintln!("域名发现日志：{}", log.path().display());
    }
    eprintln!();
    eprintln!(
        "在 Switch 上设置：设置 → 互联网 → 互联网设置 → 选择当前网络 → 更改设置 → 代理服务器设置"
    );
    eprintln!(
        "  代理服务器：启用    服务器：{host}    端口：{}    认证：不使用",
        addr.port()
    );
    eprintln!();
    eprintln!("注意：FlaCon 停止后主机将无法联网，请把代理服务器改回“不使用”。按 Ctrl-C 停止。");
    eprintln!();
}

/// 本机的局域网 IP：向公网地址"连接"一个 UDP 套接字（不发送数据），读出本地地址。
fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("223.5.5.5:53").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// 定时输出吞吐；没有活动时不输出。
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
                "↓ {}  ↑ {}  活动连接 {}  累计：加速 {} / 回退 {} / 失败 {}",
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
        "已停止。运行 {}，连接 {}（加速 {}，回退 {}，失败 {}），↓ {} ↑ {}",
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
            "  {:<45} {:<14} ↓ {:>10}  连接 {}",
            d.domain,
            d.group.as_deref().unwrap_or("-"),
            fmt::bytes(d.bytes_down),
            d.connections
        );
    }
}
