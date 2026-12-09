//! 引擎：持有配置、域名匹配器、各组选点结果与统计，供代理查询路由。

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::candidates;
use crate::catalog::Group;
use crate::config::Config;
use crate::domain_log::DomainLog;
use crate::matcher::Matcher;
use crate::prober::{self, Target};
use crate::seeds::Seeds;
use crate::selector::{self, Selection};
use crate::stats::{Counters, DomainStats, Stats};

/// 每组保留的备用节点数。
pub const BACKUPS: usize = 2;

pub struct Engine {
    config: Config,
    groups: Vec<Group>,
    matcher: Matcher,
    seeds: Seeds,
    selections: RwLock<HashMap<String, Selection>>,
    pub stats: Stats,
    domain_log: Option<DomainLog>,
}

/// `flacon status` 看到的运行状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub listen: SocketAddr,
    pub counters: Counters,
    pub groups: Vec<GroupStatus>,
    pub domains: Vec<DomainStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupStatus {
    pub id: String,
    pub probe_host: String,
    /// None 表示尚未测速完成或没有可用节点（回退系统解析）。
    pub primary: Option<IpAddr>,
    pub backups: Vec<IpAddr>,
    pub score_ms: Option<f64>,
}

impl Engine {
    pub fn new(config: Config) -> Result<Arc<Self>> {
        let catalog = config.load_catalog()?;
        let seeds = config.load_seeds()?;
        let platforms = catalog.select(&config.platforms)?;
        let matcher = catalog.matcher_for(platforms.iter().copied())?;
        let groups = platforms
            .iter()
            .flat_map(|p| p.groups.iter().cloned())
            .collect();
        let domain_log = config
            .domain_log
            .as_deref()
            .map(DomainLog::open)
            .transpose()?;
        Ok(Arc::new(Self {
            config,
            groups,
            matcher,
            seeds,
            selections: RwLock::new(HashMap::new()),
            stats: Stats::default(),
            domain_log,
        }))
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn domain_log(&self) -> Option<&DomainLog> {
        self.domain_log.as_ref()
    }

    /// 查路由：返回所属组 ID 与优选 IP（主节点在前）。
    /// 未命中加速组时组为 None；命中但尚无可用节点时 IP 列表为空。
    pub fn route(&self, host: &str) -> (Option<&str>, Vec<IpAddr>) {
        let Some(group) = self.matcher.lookup(host) else {
            return (None, Vec::new());
        };
        let ips = self
            .selections
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(group)
            .map(|s| s.ips().collect())
            .unwrap_or_default();
        (Some(group), ips)
    }

    /// 记录经过代理的域名（域名发现日志）。
    pub fn saw_domain(&self, host: &str, group: Option<&str>) {
        if let Some(log) = &self.domain_log {
            log.record(host, group);
        }
    }

    /// 依次对所有组测速并更新选点。
    pub async fn probe_all(&self) {
        let dns_timeout = Duration::from_millis(self.config.probe.timeout_ms);
        for group in &self.groups {
            let started = Instant::now();
            let cands = candidates::gather(group, &self.seeds, dns_timeout).await;
            let target = match Target::for_group(group) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!(group = %group.id, "无法构建测速目标：{e:#}");
                    continue;
                }
            };
            let results = prober::probe_ips(&target, &cands.ips, &self.config.probe).await;
            let usable = selector::rank(&results).len();
            match selector::select(&results, BACKUPS) {
                Some(sel) => {
                    tracing::info!(
                        group = %group.id,
                        primary = %sel.primary,
                        score_ms = format_args!("{:.0}", sel.score),
                        backups = ?sel.backups,
                        usable,
                        candidates = cands.ips.len(),
                        elapsed_ms = started.elapsed().as_millis() as u64,
                        "选点完成"
                    );
                    self.selections
                        .write()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(group.id.clone(), sel);
                }
                None => {
                    tracing::warn!(
                        group = %group.id,
                        candidates = cands.ips.len(),
                        "没有可用节点，该组回退系统解析"
                    );
                    self.selections
                        .write()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&group.id);
                }
            }
        }
    }

    pub fn status(&self) -> Status {
        let selections = self.selections.read().unwrap_or_else(|e| e.into_inner());
        Status {
            version: crate::VERSION.to_owned(),
            listen: self.config.listen,
            counters: self.stats.counters(),
            groups: self
                .groups
                .iter()
                .map(|g| {
                    let sel = selections.get(&g.id);
                    GroupStatus {
                        id: g.id.clone(),
                        probe_host: g.probe_host.clone(),
                        primary: sel.map(|s| s.primary),
                        backups: sel.map(|s| s.backups.clone()).unwrap_or_default(),
                        score_ms: sel.map(|s| s.score),
                    }
                })
                .collect(),
            domains: self.stats.domains(),
        }
    }

    /// 测试用：直接设置某组的选点结果。
    #[doc(hidden)]
    pub fn set_selection(&self, group: &str, sel: Selection) {
        self.selections
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(group.to_owned(), sel);
    }
}
