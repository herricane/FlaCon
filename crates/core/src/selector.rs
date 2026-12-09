//! Node selection: scores candidate IPs from probe results and picks a primary and backups.
//!
//! Re-selection uses hysteresis: switch only when the new best is clearly better (see `reselect`).

use std::net::IpAddr;

use crate::prober::ProbeResult;

/// IPs with a loss rate above this are excluded.
pub const MAX_LOSS: f64 = 0.5;
/// Loss penalty factor: score = latency × (1 + LOSS_PENALTY × loss).
pub const LOSS_PENALTY: f64 = 3.0;

/// Score in milliseconds (lower is better). None if there are no successful samples or loss is too high.
pub fn score(r: &ProbeResult) -> Option<f64> {
    let latency = r.latency()?;
    let loss = r.loss();
    if loss > MAX_LOSS {
        return None;
    }
    Some(latency.as_secs_f64() * 1000.0 * (1.0 + LOSS_PENALTY * loss))
}

/// A usable candidate and its score.
#[derive(Debug, Clone)]
pub struct Ranked<'a> {
    pub result: &'a ProbeResult,
    pub score: f64,
}

/// Sorts by score, best first, dropping unusable IPs. Ties keep input order.
pub fn rank(results: &[ProbeResult]) -> Vec<Ranked<'_>> {
    let mut ranked: Vec<_> = results
        .iter()
        .filter_map(|r| score(r).map(|score| Ranked { result: r, score }))
        .collect();
    ranked.sort_by(|a, b| a.score.total_cmp(&b.score));
    ranked
}

/// The selection for one group.
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub primary: IpAddr,
    /// Backups, best first.
    pub backups: Vec<IpAddr>,
    /// Score of the primary (milliseconds).
    pub score: f64,
}

impl Selection {
    /// The primary followed by the backups.
    pub fn ips(&self) -> impl Iterator<Item = IpAddr> + '_ {
        std::iter::once(self.primary).chain(self.backups.iter().copied())
    }
}

/// Picks a primary and up to `backups` backups; None if no IP is usable (fall back to system DNS).
pub fn select(results: &[ProbeResult], backups: usize) -> Option<Selection> {
    let ranked = rank(results);
    let (first, rest) = ranked.split_first()?;
    Some(Selection {
        primary: first.result.ip,
        backups: rest.iter().take(backups).map(|r| r.result.ip).collect(),
        score: first.score,
    })
}

/// Outcome of a re-selection.
#[derive(Debug, Clone, PartialEq)]
pub enum Reselect {
    /// No usable node.
    None,
    /// Kept the current primary (backups refreshed from the new ranking).
    Kept(Selection),
    /// Switched primary (the first selection counts as a switch).
    Switched(Selection),
}

/// Re-selection with hysteresis: switch only if the new best beats the current primary by more than
/// `margin` (0.2 = 20%), so probe jitter doesn't cause flapping. If the current primary is unusable
/// this round, switch right away.
pub fn reselect(
    results: &[ProbeResult],
    current: Option<IpAddr>,
    margin: f64,
    backups: usize,
) -> Reselect {
    let ranked = rank(results);
    let Some(best) = ranked.first() else {
        return Reselect::None;
    };
    let cur = current.and_then(|ip| ranked.iter().find(|r| r.result.ip == ip));
    let (primary, score, switched) = match cur {
        Some(c) if best.score >= c.score * (1.0 - margin) => (c.result.ip, c.score, false),
        _ => (best.result.ip, best.score, true),
    };
    let sel = Selection {
        primary,
        backups: ranked
            .iter()
            .map(|r| r.result.ip)
            .filter(|&ip| ip != primary)
            .take(backups)
            .collect(),
        score,
    };
    if switched && current != Some(primary) {
        Reselect::Switched(sel)
    } else {
        Reselect::Kept(sel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prober::Sample;
    use std::time::Duration;

    fn result(ip: &str, latencies_ms: &[u64], failures: u32) -> ProbeResult {
        let mut r = ProbeResult::new(ip.parse().unwrap());
        r.samples = latencies_ms
            .iter()
            .map(|&ms| Sample {
                connect: Duration::from_millis(ms),
                handshake: Duration::ZERO,
            })
            .collect();
        r.failures = failures;
        r
    }

    #[test]
    fn scoring() {
        assert_eq!(score(&result("1.1.1.1", &[], 3)), None);
        assert_eq!(score(&result("1.1.1.1", &[10], 2)), None); // loss 2/3 > 0.5
        assert_eq!(score(&result("1.1.1.1", &[40, 40], 0)), Some(40.0));
        // loss 1/3 → 40 × (1 + 3 × 1/3) = 80
        let s = score(&result("1.1.1.1", &[40, 40], 1)).unwrap();
        assert!((s - 80.0).abs() < 1e-9);
    }

    #[test]
    fn select_primary_and_backups() {
        let results = vec![
            result("1.0.0.1", &[50, 50, 50], 0), // 50
            result("1.0.0.2", &[30, 30], 1),     // 30 × 2 = 60
            result("1.0.0.3", &[20, 20, 20], 0), // 20
            result("1.0.0.4", &[], 3),           // unusable
            result("1.0.0.5", &[45, 45, 45], 0), // 45
        ];
        let sel = select(&results, 2).unwrap();
        assert_eq!(sel.primary, "1.0.0.3".parse::<IpAddr>().unwrap());
        assert_eq!(
            sel.backups,
            ["1.0.0.5", "1.0.0.1"].map(|s| s.parse::<IpAddr>().unwrap())
        );
        assert_eq!(sel.ips().count(), 3);
        assert!(select(&results[3..4], 2).is_none());
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn reselect_with_hysteresis() {
        let results = vec![
            result("1.0.0.1", &[50, 50, 50], 0), // current primary, 50
            result("1.0.0.2", &[45, 45, 45], 0), // 10% better, below the 20% margin
            result("1.0.0.3", &[60, 60, 60], 0),
        ];
        // First selection
        let Reselect::Switched(s) = reselect(&results, None, 0.2, 2) else {
            panic!("first selection should be Switched");
        };
        assert_eq!(s.primary, ip("1.0.0.2"));

        // New best is only 10% better: keep the primary, backups follow the new ranking
        let Reselect::Kept(s) = reselect(&results, Some(ip("1.0.0.1")), 0.2, 2) else {
            panic!("should keep");
        };
        assert_eq!(s.primary, ip("1.0.0.1"));
        assert_eq!(s.score, 50.0);
        assert_eq!(s.backups, [ip("1.0.0.2"), ip("1.0.0.3")]);

        // New best is 30% better: switch
        let mut better = results.clone();
        better[1] = result("1.0.0.2", &[35, 35, 35], 0);
        let Reselect::Switched(s) = reselect(&better, Some(ip("1.0.0.1")), 0.2, 2) else {
            panic!("should switch");
        };
        assert_eq!(s.primary, ip("1.0.0.2"));
        assert_eq!(s.backups, [ip("1.0.0.1"), ip("1.0.0.3")]);

        // Current primary unusable this round: switch right away
        let mut dead = results.clone();
        dead[0] = result("1.0.0.1", &[], 3);
        let Reselect::Switched(s) = reselect(&dead, Some(ip("1.0.0.1")), 0.2, 2) else {
            panic!("should switch when the primary is unusable");
        };
        assert_eq!(s.primary, ip("1.0.0.2"));

        // Current primary is the best: Kept
        assert!(matches!(
            reselect(&results, Some(ip("1.0.0.2")), 0.2, 2),
            Reselect::Kept(_)
        ));
        // Nothing usable
        assert_eq!(
            reselect(&dead[..1], Some(ip("1.0.0.1")), 0.2, 2),
            Reselect::None
        );
    }
}
