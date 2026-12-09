//! 选点：按测速结果给候选 IP 打分，选出主节点和备用节点。
//!
//! 阶段 2 会加入滞回切换（新节点好 20% 以上才切）和故障切换。

use std::net::IpAddr;

use crate::prober::ProbeResult;

/// 失败率超过这个值的 IP 不参与选点。
pub const MAX_LOSS: f64 = 0.5;
/// 丢包惩罚系数：得分 = 延迟 × (1 + LOSS_PENALTY × 失败率)。
pub const LOSS_PENALTY: f64 = 3.0;

/// 得分（毫秒，越小越好）。没有成功样本或失败率过高时返回 None。
pub fn score(r: &ProbeResult) -> Option<f64> {
    let latency = r.latency()?;
    let loss = r.loss();
    if loss > MAX_LOSS {
        return None;
    }
    Some(latency.as_secs_f64() * 1000.0 * (1.0 + LOSS_PENALTY * loss))
}

/// 可用的候选及其得分。
#[derive(Debug, Clone)]
pub struct Ranked<'a> {
    pub result: &'a ProbeResult,
    pub score: f64,
}

/// 按得分从好到差排序，剔除不可用的。得分相同时按输入顺序。
pub fn rank(results: &[ProbeResult]) -> Vec<Ranked<'_>> {
    let mut ranked: Vec<_> = results
        .iter()
        .filter_map(|r| score(r).map(|score| Ranked { result: r, score }))
        .collect();
    ranked.sort_by(|a, b| a.score.total_cmp(&b.score));
    ranked
}

/// 一个组的选点结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub primary: IpAddr,
    /// 备用节点，按得分从好到差。
    pub backups: Vec<IpAddr>,
    /// 主节点得分（毫秒）。
    pub score: f64,
}

impl Selection {
    /// 主节点在前，其后是备用节点。
    pub fn ips(&self) -> impl Iterator<Item = IpAddr> + '_ {
        std::iter::once(self.primary).chain(self.backups.iter().copied())
    }
}

/// 选出主节点和最多 `backups` 个备用节点；没有可用 IP 时返回 None（应回退系统解析）。
pub fn select(results: &[ProbeResult], backups: usize) -> Option<Selection> {
    let ranked = rank(results);
    let (first, rest) = ranked.split_first()?;
    Some(Selection {
        primary: first.result.ip,
        backups: rest.iter().take(backups).map(|r| r.result.ip).collect(),
        score: first.score,
    })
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
        assert_eq!(score(&result("1.1.1.1", &[10], 2)), None); // 失败率 2/3 > 0.5
        assert_eq!(score(&result("1.1.1.1", &[40, 40], 0)), Some(40.0));
        // 失败率 1/3 → 40 × (1 + 3 × 1/3) = 80
        let s = score(&result("1.1.1.1", &[40, 40], 1)).unwrap();
        assert!((s - 80.0).abs() < 1e-9);
    }

    #[test]
    fn select_primary_and_backups() {
        let results = vec![
            result("1.0.0.1", &[50, 50, 50], 0), // 50
            result("1.0.0.2", &[30, 30], 1),     // 30 × 2 = 60
            result("1.0.0.3", &[20, 20, 20], 0), // 20
            result("1.0.0.4", &[], 3),           // 不可用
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
}
