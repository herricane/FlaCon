//! `flacon probe`: probe each group's candidate IPs and print the ranking.

use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use flacon_core::candidates;
use flacon_core::catalog::Group;
use flacon_core::config::Config;
use flacon_core::prober::{self, ProbeResult, Target};
use flacon_core::selector;

pub async fn run(config: &Config, only: &[String], top: usize) -> Result<()> {
    let catalog = config.load_catalog()?;
    let seeds = config.load_seeds()?;
    let groups: Vec<&Group> = catalog
        .select(&config.platforms)?
        .into_iter()
        .flat_map(|p| &p.groups)
        .filter(|g| only.is_empty() || only.contains(&g.id))
        .collect();
    if let Some(unknown) = only.iter().find(|id| !groups.iter().any(|g| &g.id == *id)) {
        bail!("unknown group {unknown:?} (or its platform is not enabled)");
    }

    let dns_timeout = Duration::from_millis(config.probe.timeout_ms);
    let mut all_ok = true;
    for group in groups {
        let cands = candidates::gather(group, &seeds, dns_timeout).await;
        println!(
            "\n== {}  {}  ({} candidates: {} from DNS, {} from seeds; {} rounds)",
            group.id,
            group.probe_host,
            cands.ips.len(),
            cands.from_dns,
            cands.ips.len() - cands.from_dns,
            config.probe.rounds
        );
        if cands.ips.is_empty() {
            println!("   No candidate IPs");
            all_ok = false;
            continue;
        }

        let target = Target::for_group(group)?;
        let started = Instant::now();
        let results = prober::probe_ips(&target, &cands.ips, &config.probe).await;
        let ranked = selector::rank(&results);
        print_table(&ranked, top, target.tls.is_some());
        print_failures(&results, ranked.len());
        println!(
            "   Usable {}/{}, took {:.1}s",
            ranked.len(),
            results.len(),
            started.elapsed().as_secs_f64()
        );
        all_ok &= !ranked.is_empty();
    }
    if !all_ok {
        bail!("some groups have no usable nodes");
    }
    Ok(())
}

/// `tls`: HTTPS group (ranked by connect + handshake); otherwise plain HTTP (ranked by connect;
/// the HEAD column is shown for information).
fn print_table(ranked: &[selector::Ranked<'_>], top: usize, tls: bool) {
    if ranked.is_empty() {
        return;
    }
    let shown = &ranked[..ranked.len().min(top)];
    let ip_w = shown
        .iter()
        .map(|r| r.result.ip.to_string().len())
        .max()
        .unwrap_or(2)
        .max(2);
    println!(
        "   {}  {}  {} {} {} {} {}",
        pad("Rank", 4, true),
        pad("IP", ip_w, false),
        pad("Connect", 7, true),
        pad(if tls { "TLS" } else { "HEAD" }, 7, true),
        pad("Latency", 7, true),
        pad("Fail", 5, true),
        pad("Score", 6, true),
    );
    for (i, r) in shown.iter().enumerate() {
        let res = r.result;
        println!(
            "   {:>4}  {:<ip_w$}  {:>7} {:>7} {:>7} {:>5} {:>6.0}",
            i + 1,
            res.ip.to_string(),
            ms(res.median_by(|s| s.connect)),
            // Plain HTTP only sends HEAD in the first round
            ms(if tls {
                res.median_by(|s| s.handshake)
            } else {
                res.samples
                    .iter()
                    .map(|s| s.handshake)
                    .find(|d| !d.is_zero())
            }),
            ms(res.latency()),
            format!("{}/{}", res.failures, res.attempts()),
            r.score,
        );
    }
}

/// Pad to a terminal display width (CJK characters count as two columns).
fn pad(s: &str, width: usize, right_align: bool) -> String {
    let w: usize = s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
    let fill = " ".repeat(width.saturating_sub(w));
    if right_align {
        format!("{fill}{s}")
    } else {
        format!("{s}{fill}")
    }
}

fn print_failures(results: &[ProbeResult], usable: usize) {
    let failed: Vec<_> = results
        .iter()
        .filter(|r| selector::score(r).is_none())
        .collect();
    if failed.is_empty() {
        return;
    }
    debug_assert_eq!(failed.len(), results.len() - usable);
    let shown: Vec<_> = failed
        .iter()
        .take(3)
        .map(|r| {
            format!(
                "{} ({})",
                r.ip,
                r.last_error.as_deref().unwrap_or("unknown error")
            )
        })
        .collect();
    let more = failed.len().saturating_sub(shown.len());
    println!(
        "   {} unusable: {}{}",
        failed.len(),
        shown.join("; "),
        if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        }
    );
}

fn ms(d: Option<Duration>) -> String {
    d.map_or_else(|| "-".into(), |d| format!("{}ms", d.as_millis()))
}
