//! `flacon discover`: multi-region node discovery, optionally writing a seeds file.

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
        bail!("unknown group {unknown:?} (or its platform is not enabled)");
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
        "\nQueried {} region views × {} resolvers in {:.1}s",
        regions.len() + 1,
        flacon_core::doh::RESOLVERS.len(),
        started.elapsed().as_secs_f64()
    );

    if let Some(path) = write_seeds {
        write(path, &results)?;
        println!("Seeds written to {}", path.display());
    }
    if results.iter().any(|d| d.ips.is_empty()) {
        bail!("some groups found no nodes (no network, or DoH blocked?)");
    }
    Ok(())
}

fn print_group(d: &GroupDiscovery, known: &HashSet<IpAddr>) {
    println!("\n== {}  {}", d.group, d.host);
    if !d.cnames.is_empty() {
        println!("   CNAME: {}", d.cnames.join(" → "));
    }
    for s in &d.sightings {
        let view = s.region.as_deref().unwrap_or("resolver default");
        let what = match &s.error {
            Some(e) => format!("failed: {e}"),
            None if s.ips.is_empty() => "(no answer)".into(),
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
        println!("   {:<8} {}  {}", s.resolver, pad(view, 20), what);
    }
    let new = d.ips.iter().filter(|ip| !known.contains(ip)).count();
    let failed = d.sightings.iter().filter(|s| s.error.is_some()).count();
    println!(
        "   {} nodes, {new} not in the seeds (marked *){}",
        d.ips.len(),
        if failed > 0 {
            format!("; {failed} queries failed")
        } else {
            String::new()
        }
    );
}

/// Write a seeds file (containing only the nodes found in this run).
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
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Pad to a terminal display width (CJK characters count as two columns).
fn pad(s: &str, width: usize) -> String {
    let w: usize = s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
    format!("{s}{}", " ".repeat(width.saturating_sub(w)))
}
