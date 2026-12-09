//! `flacon status`：向运行中的代理查询状态（仅本机）。

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use flacon_core::config::Config;
use flacon_core::engine::Status;
use flacon_core::proxy::STATUS_PATH;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::fmt;

const TIMEOUT: Duration = Duration::from_secs(5);

pub async fn run(config: &Config, json: bool) -> Result<()> {
    let mut addr = config.listen;
    if addr.ip().is_unspecified() {
        addr = match addr {
            SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port())),
            SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port())),
        };
    }
    let body = tokio::time::timeout(TIMEOUT, fetch(addr))
        .await
        .map_err(|_| anyhow!("查询 {addr} 超时"))??;
    if json {
        println!("{body}");
        return Ok(());
    }
    let st: Status = serde_json::from_str(&body).context("状态数据格式不对（版本不一致？）")?;
    print(&st);
    Ok(())
}

async fn fetch(addr: SocketAddr) -> Result<String> {
    let mut s = TcpStream::connect(addr)
        .await
        .with_context(|| format!("连不上 {addr}，FlaCon 是否在运行？"))?;
    s.write_all(
        format!("GET {STATUS_PATH} HTTP/1.1\r\nHost: flacon\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )
    .await?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).await?;
    let resp = String::from_utf8(resp).context("响应不是 UTF-8")?;
    let (head, body) = resp.split_once("\r\n\r\n").context("响应格式不对")?;
    if !head.starts_with("HTTP/1.1 200") {
        bail!("查询失败：{}", head.lines().next().unwrap_or(head));
    }
    Ok(body.to_owned())
}

fn print(st: &Status) {
    let c = &st.counters;
    println!(
        "FlaCon {}  运行 {}  监听 {}",
        st.version,
        fmt::duration(c.uptime_secs),
        st.listen
    );
    println!(
        "连接：共 {}，活动 {}，加速 {}，回退 {}，失败 {}",
        c.connections_total,
        c.connections_active,
        c.connections_accelerated,
        c.connections_fallback,
        c.connections_failed
    );
    println!(
        "流量：↓ {}  ↑ {}",
        fmt::bytes(c.bytes_down),
        fmt::bytes(c.bytes_up)
    );
    println!(
        "切换：故障切换 {} 次，测速后切换 {} 次",
        c.failovers, c.reselects
    );

    println!("\n加速组：");
    for g in &st.groups {
        let probed = g.last_probe_secs.map_or_else(
            || "尚未测速".to_owned(),
            |s| format!("{} 前测速", fmt::duration(s)),
        );
        match (g.primary, g.score_ms) {
            (Some(p), Some(score)) => {
                let backups: Vec<_> = g.backups.iter().map(ToString::to_string).collect();
                println!(
                    "  {:<14} 主 {:<15} {:>5.0}ms  备 {}",
                    g.id,
                    p,
                    score,
                    if backups.is_empty() {
                        "-".into()
                    } else {
                        backups.join(", ")
                    }
                );
                let cooling = if g.cooling.is_empty() {
                    String::new()
                } else {
                    let ips: Vec<_> = g.cooling.iter().map(ToString::to_string).collect();
                    format!("，冷却中 {}", ips.join(", "))
                };
                println!(
                    "  {:<14} {probed}，候选 {} 个，切换 {} 次{cooling}",
                    "", g.candidates, g.switches
                );
            }
            _ => println!("  {:<14} 尚无可用节点（走系统解析），{probed}", g.id),
        }
    }

    let busy: Vec<_> = st
        .nodes
        .iter()
        .filter(|n| n.bytes_down > 0 || n.failures > 0)
        .collect();
    if !busy.is_empty() {
        println!("\n节点实测（来自真实下载流量）：");
        for n in busy.iter().take(10) {
            let rate = |r: Option<f64>| r.map_or_else(|| "-".to_owned(), fmt::rate);
            println!(
                "  {:<15} {:<14} ↓ {:>10}  最近 {}  峰值 {}  连接 {}  失败 {}",
                n.ip.to_string(),
                n.group,
                fmt::bytes(n.bytes_down),
                rate(n.last_rate),
                rate(n.peak_rate),
                n.connections,
                n.failures
            );
        }
    }

    if !st.domains.is_empty() {
        println!("\n域名（按流量）：");
        for d in st.domains.iter().take(20) {
            println!(
                "  {:<45} {:<14} ↓ {:>10}  ↑ {:>10}  连接 {}",
                d.domain,
                d.group.as_deref().unwrap_or("-"),
                fmt::bytes(d.bytes_down),
                fmt::bytes(d.bytes_up),
                d.connections
            );
        }
    }
}
