//! `flacon discover`：多地区节点发现，可选写出种子文件。

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use flacon_core::catalog::Group;
use flacon_core::config::Config;
use flacon_core::discovery::{self, GroupDiscovery};
use flacon_core::domain_log::utc_now;

pub async fn run(config: &Config, only: &[String], write_seeds: Option<&Path>) -> Result<()> {
    let catalog = config.load_catalog()?;
    let seeds = config.load_seeds()?;
    let groups: Vec<Group> = catalog
        .select(&config.platforms)?
        .into_iter()
        .flat_map(|p| p.groups.iter().cloned())
        .filter(|g| only.is_empty() || only.contains(&g.id))
        .collect();
    if let Some(unknown) = only.iter().find(|id| !groups.iter().any(|g| &g.id == *id)) {
        bail!("未知的组 {unknown:?}（或其平台未启用）");
    }
    let regions = discovery::builtin_regions()?;
    let started = Instant::now();
    let results = discovery::discover(
        &groups,
        &regions,
        Duration::from_millis(config.probe.timeout_ms),
    )
    .await?;

    for d in &results {
        let known: HashSet<IpAddr> = seeds.for_group(&d.group).iter().copied().collect();
        print_group(d, &known);
    }
    println!(
        "\n共查询 {} 个地区视角 × {} 个解析器，用时 {:.1}s",
        regions.len() + 1,
        flacon_core::doh::RESOLVERS.len(),
        started.elapsed().as_secs_f64()
    );

    if let Some(path) = write_seeds {
        write(path, &results)?;
        println!("种子已写入 {}", path.display());
    }
    if results.iter().any(|d| d.ips.is_empty()) {
        bail!("部分组没有发现任何节点（网络不通或 DoH 被拦截？）");
    }
    Ok(())
}

fn print_group(d: &GroupDiscovery, known: &HashSet<IpAddr>) {
    println!("\n== {}  {}", d.group, d.host);
    if !d.cnames.is_empty() {
        println!("   CNAME：{}", d.cnames.join(" → "));
    }
    for s in &d.sightings {
        let view = s.region.as_deref().unwrap_or("解析器本地");
        let what = match &s.error {
            Some(e) => format!("失败：{e}"),
            None if s.ips.is_empty() => "（无结果）".into(),
            None => s
                .ips
                .iter()
                .map(|ip| {
                    if known.contains(ip) {
                        ip.to_string()
                    } else {
                        format!("{ip}*")
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        println!("   {:<8} {}  {}", s.resolver, pad(view, 14), what);
    }
    let new = d.ips.iter().filter(|ip| !known.contains(ip)).count();
    let failed = d.sightings.iter().filter(|s| s.error.is_some()).count();
    println!(
        "   共 {} 个节点，其中 {new} 个不在种子里（标 *）{}",
        d.ips.len(),
        if failed > 0 {
            format!("；{failed} 次查询失败")
        } else {
            String::new()
        }
    );
}

/// 写出种子文件（只含本次发现的节点）。
fn write(path: &Path, results: &[GroupDiscovery]) -> Result<()> {
    let mut groups = BTreeMap::new();
    for d in results {
        let mut ips = d.ips.clone();
        ips.sort();
        groups.insert(d.group.clone(), ips);
    }
    let json = serde_json::json!({
        "version": 1,
        "generated": &utc_now()[..10],
        "groups": groups,
    });
    let text = serde_json::to_string_pretty(&json)? + "\n";
    std::fs::write(path, text).with_context(|| format!("无法写入 {}", path.display()))
}

/// 按终端显示宽度补齐（中日韩字符算两列）。
fn pad(s: &str, width: usize) -> String {
    let w: usize = s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
    format!("{s}{}", " ".repeat(width.saturating_sub(w)))
}
