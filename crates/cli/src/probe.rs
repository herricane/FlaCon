//! `flacon probe`：对各组候选 IP 测速并输出排名。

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
        bail!("未知的组 {unknown:?}（或其平台未启用）");
    }

    let dns_timeout = Duration::from_millis(config.probe.timeout_ms);
    let mut all_ok = true;
    for group in groups {
        let cands = candidates::gather(group, &seeds, dns_timeout).await;
        println!(
            "\n== {}  {}  （候选 {} 个：DNS {}，种子 {}；{} 轮）",
            group.id,
            group.probe_host,
            cands.ips.len(),
            cands.from_dns,
            cands.ips.len() - cands.from_dns,
            config.probe.rounds
        );
        if cands.ips.is_empty() {
            println!("   没有候选 IP");
            all_ok = false;
            continue;
        }

        let target = Target::for_group(group)?;
        let started = Instant::now();
        let results = prober::probe_ips(&target, &cands.ips, &config.probe).await;
        let ranked = selector::rank(&results);
        print_table(&ranked, top);
        print_failures(&results, ranked.len());
        println!(
            "   可用 {}/{}，用时 {:.1}s",
            ranked.len(),
            results.len(),
            started.elapsed().as_secs_f64()
        );
        all_ok &= !ranked.is_empty();
    }
    if !all_ok {
        bail!("部分组没有可用节点");
    }
    Ok(())
}

fn print_table(ranked: &[selector::Ranked<'_>], top: usize) {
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
        pad("排名", 4, true),
        pad("IP", ip_w, false),
        pad("建连", 7, true),
        pad("握手", 7, true),
        pad("总计", 7, true),
        pad("失败", 5, true),
        pad("得分", 6, true),
    );
    for (i, r) in shown.iter().enumerate() {
        let res = r.result;
        println!(
            "   {:>4}  {:<ip_w$}  {:>7} {:>7} {:>7} {:>5} {:>6.0}",
            i + 1,
            res.ip.to_string(),
            ms(res.median_by(|s| s.connect)),
            ms(res.median_by(|s| s.handshake)),
            ms(res.latency()),
            format!("{}/{}", res.failures, res.attempts()),
            r.score,
        );
    }
}

/// 按终端显示宽度补齐（中日韩字符算两列）。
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
                "{}（{}）",
                r.ip,
                r.last_error.as_deref().unwrap_or("未知错误")
            )
        })
        .collect();
    let more = failed.len().saturating_sub(shown.len());
    println!(
        "   不可用 {} 个：{}{}",
        failed.len(),
        shown.join("；"),
        if more > 0 {
            format!(" 等 {more} 个")
        } else {
            String::new()
        }
    );
}

fn ms(d: Option<Duration>) -> String {
    d.map_or_else(|| "-".into(), |d| format!("{}ms", d.as_millis()))
}
