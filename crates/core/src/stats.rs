//! 统计：原子计数器（全局吞吐、连接数）+ 按域名汇总。

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// 连接走了哪条路。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteKind {
    /// 命中加速组，连到了优选节点。
    Accelerated,
    /// 命中加速组，但优选节点不可用（或尚未测速完成），回退系统解析。
    Fallback,
    /// 未命中加速组，正常解析直连。
    Direct,
}

#[derive(Debug)]
pub struct Stats {
    started: Instant,
    conns_total: AtomicU64,
    conns_active: AtomicU64,
    conns_accelerated: AtomicU64,
    conns_fallback: AtomicU64,
    conns_failed: AtomicU64,
    bytes_up: AtomicU64,
    bytes_down: AtomicU64,
    domains: Mutex<HashMap<String, DomainStats>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DomainStats {
    pub domain: String,
    pub group: Option<String>,
    pub connections: u64,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

/// 计数器快照。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Counters {
    pub uptime_secs: u64,
    pub connections_total: u64,
    pub connections_active: u64,
    pub connections_accelerated: u64,
    pub connections_fallback: u64,
    pub connections_failed: u64,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            conns_total: AtomicU64::new(0),
            conns_active: AtomicU64::new(0),
            conns_accelerated: AtomicU64::new(0),
            conns_fallback: AtomicU64::new(0),
            conns_failed: AtomicU64::new(0),
            bytes_up: AtomicU64::new(0),
            bytes_down: AtomicU64::new(0),
            domains: Mutex::new(HashMap::new()),
        }
    }
}

impl Stats {
    /// 新连接进入；返回的守卫在连接结束时自动减少活动连接数。
    pub fn connection(&self) -> ConnGuard<'_> {
        self.conns_total.fetch_add(1, Relaxed);
        self.conns_active.fetch_add(1, Relaxed);
        ConnGuard(self)
    }

    pub fn routed(&self, kind: RouteKind) {
        match kind {
            RouteKind::Accelerated => &self.conns_accelerated,
            RouteKind::Fallback => &self.conns_fallback,
            RouteKind::Direct => return,
        }
        .fetch_add(1, Relaxed);
    }

    pub fn failed(&self) {
        self.conns_failed.fetch_add(1, Relaxed);
    }

    pub fn add_up(&self, n: u64) {
        self.bytes_up.fetch_add(n, Relaxed);
    }

    pub fn add_down(&self, n: u64) {
        self.bytes_down.fetch_add(n, Relaxed);
    }

    /// 连接结束时按域名汇总。
    pub fn record_domain(&self, domain: &str, group: Option<&str>, up: u64, down: u64) {
        let mut map = self.domains.lock().unwrap_or_else(|e| e.into_inner());
        let d = map.entry(domain.to_owned()).or_insert_with(|| DomainStats {
            domain: domain.to_owned(),
            group: group.map(str::to_owned),
            ..Default::default()
        });
        d.connections += 1;
        d.bytes_up += up;
        d.bytes_down += down;
    }

    pub fn counters(&self) -> Counters {
        Counters {
            uptime_secs: self.started.elapsed().as_secs(),
            connections_total: self.conns_total.load(Relaxed),
            connections_active: self.conns_active.load(Relaxed),
            connections_accelerated: self.conns_accelerated.load(Relaxed),
            connections_fallback: self.conns_fallback.load(Relaxed),
            connections_failed: self.conns_failed.load(Relaxed),
            bytes_up: self.bytes_up.load(Relaxed),
            bytes_down: self.bytes_down.load(Relaxed),
        }
    }

    /// 按下行流量从多到少排序的域名统计。
    pub fn domains(&self) -> Vec<DomainStats> {
        let map = self.domains.lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<_> = map.values().cloned().collect();
        v.sort_by(|a, b| {
            (b.bytes_down + b.bytes_up)
                .cmp(&(a.bytes_down + a.bytes_up))
                .then_with(|| a.domain.cmp(&b.domain))
        });
        v
    }
}

pub struct ConnGuard<'a>(&'a Stats);

impl Drop for ConnGuard<'_> {
    fn drop(&mut self) {
        self.0.conns_active.fetch_sub(1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting() {
        let s = Stats::default();
        {
            let _g = s.connection();
            s.routed(RouteKind::Accelerated);
            s.routed(RouteKind::Direct);
            s.add_up(10);
            s.add_down(1000);
            assert_eq!(s.counters().connections_active, 1);
        }
        let c = s.counters();
        assert_eq!(c.connections_total, 1);
        assert_eq!(c.connections_active, 0);
        assert_eq!(c.connections_accelerated, 1);
        assert_eq!((c.bytes_up, c.bytes_down), (10, 1000));

        s.record_domain("a.com", Some("g"), 1, 10);
        s.record_domain("b.com", None, 1, 500);
        s.record_domain("a.com", Some("g"), 1, 10);
        let d = s.domains();
        assert_eq!(d[0].domain, "b.com");
        assert_eq!(d[1].connections, 2);
        assert_eq!(d[1].bytes_down, 20);
        assert_eq!(d[1].group.as_deref(), Some("g"));
    }
}
