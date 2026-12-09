//! 引擎：持有配置、域名匹配器、各组选点结果与统计，供代理查询路由；
//! 后台调度定时测速（带滞回）、节点发现，并在优选节点连接失败时秒切到备用节点。

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::candidates;
use crate::catalog::Group;
use crate::config::Config;
use crate::discovery;
use crate::domain_log::DomainLog;
use crate::matcher::Matcher;
use crate::prober::{self, Target};
use crate::seeds::Seeds;
use crate::selector::{self, Reselect, Selection};
use crate::stats::{Counters, DomainStats, NodeStats, Stats};

/// 每组保留的备用节点数。
pub const BACKUPS: usize = 2;
/// 优选节点连接失败后，这么久内不再把连接发给它。
pub const FAIL_COOLDOWN: Duration = Duration::from_secs(60);
/// 故障触发提前测速时，先等一会儿，合并短时间内的多次故障。
const REPROBE_DEBOUNCE: Duration = Duration::from_secs(10);

pub struct Engine {
    config: Config,
    groups: Vec<Group>,
    matcher: Matcher,
    seeds: Seeds,
    state: RwLock<HashMap<String, GroupState>>,
    /// 暂不可用的节点：IP → 冷却结束时间。
    bad: Mutex<HashMap<IpAddr, Instant>>,
    /// 节点发现的结果：组 ID → IP。
    discovered: RwLock<HashMap<String, Vec<IpAddr>>>,
    /// 故障时通知调度器提前测速。
    reprobe: Notify,
    pub stats: Stats,
    domain_log: Option<DomainLog>,
}

#[derive(Debug, Default)]
struct GroupState {
    selection: Option<Selection>,
    last_probe: Option<Instant>,
    candidates: usize,
    switches: u64,
}

/// `flacon status` 看到的运行状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub listen: SocketAddr,
    pub counters: Counters,
    pub groups: Vec<GroupStatus>,
    pub domains: Vec<DomainStats>,
    #[serde(default)]
    pub nodes: Vec<NodeStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupStatus {
    pub id: String,
    pub probe_host: String,
    /// None 表示尚未测速完成或没有可用节点（回退系统解析）。
    pub primary: Option<IpAddr>,
    pub backups: Vec<IpAddr>,
    pub score_ms: Option<f64>,
    /// 上次测速距今多少秒。
    #[serde(default)]
    pub last_probe_secs: Option<u64>,
    /// 上次测速的候选数。
    #[serde(default)]
    pub candidates: usize,
    /// 主节点切换次数（故障切换 + 定时测速切换）。
    #[serde(default)]
    pub switches: u64,
    /// 正在冷却（暂不使用）的节点。
    #[serde(default)]
    pub cooling: Vec<IpAddr>,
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
            state: RwLock::new(HashMap::new()),
            bad: Mutex::new(HashMap::new()),
            discovered: RwLock::new(HashMap::new()),
            reprobe: Notify::new(),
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

    /// 查路由：返回所属组 ID 与优选 IP（主节点在前，已跳过冷却中的节点）。
    /// 未命中加速组时组为 None；命中但没有可用节点时 IP 列表为空（回退系统解析）。
    pub fn route(&self, host: &str) -> (Option<&str>, Vec<IpAddr>) {
        let Some(group) = self.matcher.lookup(host) else {
            return (None, Vec::new());
        };
        let ips: Vec<IpAddr> = read(&self.state)
            .get(group)
            .and_then(|s| s.selection.as_ref())
            .map(|s| s.ips().collect())
            .unwrap_or_default();
        let now = Instant::now();
        let bad = lock(&self.bad);
        let ips = ips
            .into_iter()
            .filter(|ip| bad.get(ip).is_none_or(|&until| until <= now))
            .collect();
        (Some(group), ips)
    }

    /// 代理连接优选节点失败时调用：节点进入冷却；若是主节点，立即提升备用节点，并安排提前测速。
    pub fn report_failure(&self, group: &str, ip: IpAddr) {
        let now = Instant::now();
        self.stats.node_failed(ip, group);
        {
            let mut bad = lock(&self.bad);
            bad.retain(|_, until| *until > now);
            bad.insert(ip, now + FAIL_COOLDOWN);
        }
        let mut state = write(&self.state);
        if let Some(st) = state.get_mut(group)
            && let Some(sel) = st.selection.as_mut()
            && sel.primary == ip
        {
            let bad = lock(&self.bad);
            if let Some(pos) = sel
                .backups
                .iter()
                .position(|b| bad.get(b).is_none_or(|&u| u <= now))
            {
                let next = sel.backups.remove(pos);
                // 故障节点排到最后：冷却结束后仍可作为最后的备选
                sel.backups.push(ip);
                sel.primary = next;
                st.switches += 1;
                self.stats.failover();
                tracing::warn!(group, failed = %ip, primary = %next, "主节点连接失败，已切换到备用节点");
            } else {
                tracing::warn!(group, failed = %ip, "主节点连接失败，且没有可用的备用节点，回退系统解析");
            }
        }
        drop(state);
        self.reprobe.notify_one();
    }

    /// 记录经过代理的域名（域名发现日志）。
    pub fn saw_domain(&self, host: &str, group: Option<&str>) {
        if let Some(log) = &self.domain_log {
            log.record(host, group);
        }
    }

    /// 后台调度：测速 → （到期则）节点发现 → 等待下一轮或故障触发。永不返回。
    pub async fn run(self: Arc<Self>) {
        let probe_every = Duration::from_secs(self.config.probe.interval_secs);
        let discover_every = Duration::from_secs(self.config.discovery.interval_secs);
        let mut next_discovery = Instant::now();
        loop {
            self.probe_all().await;
            if self.config.discovery.enabled && Instant::now() >= next_discovery {
                next_discovery = Instant::now() + discover_every;
                let new = self.refresh_discovery().await;
                if new > 0 {
                    tracing::info!(new, "发现新节点，立即重新测速");
                    continue;
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(probe_every) => {}
                _ = self.reprobe.notified() => {
                    tokio::time::sleep(REPROBE_DEBOUNCE).await;
                    tracing::info!("因节点故障提前重新测速");
                }
            }
        }
    }

    /// 节点发现：返回新增（之前不在任何候选来源里）的 IP 数。
    pub async fn refresh_discovery(&self) -> usize {
        let regions = match discovery::builtin_regions() {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("{e:#}");
                return 0;
            }
        };
        let started = Instant::now();
        let timeout = Duration::from_millis(self.config.probe.timeout_ms);
        let results = match discovery::discover(&self.groups, &regions, timeout).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("节点发现失败：{e:#}");
                return 0;
            }
        };
        let mut new = 0;
        let mut found = 0;
        {
            let mut discovered = write(&self.discovered);
            for d in results {
                let known: HashSet<IpAddr> = self
                    .seeds
                    .for_group(&d.group)
                    .iter()
                    .chain(discovered.get(&d.group).into_iter().flatten())
                    .copied()
                    .collect();
                new += d.ips.iter().filter(|ip| !known.contains(ip)).count();
                found += d.ips.len();
                discovered.insert(d.group, d.ips);
            }
        }
        tracing::info!(
            found,
            new,
            elapsed_ms = started.elapsed().as_millis() as u64,
            "节点发现完成"
        );
        new
    }

    /// 对所有组测速并按滞回规则更新选点。
    pub async fn probe_all(&self) {
        let dns_timeout = Duration::from_millis(self.config.probe.timeout_ms);
        for group in &self.groups {
            let started = Instant::now();
            let mut cands = candidates::gather(group, &self.seeds, dns_timeout).await;
            let current = read(&self.state)
                .get(&group.id)
                .and_then(|s| s.selection.clone());
            // 加入发现的节点，以及当前选中的节点（保证它们每轮都被重新测量）
            let mut seen: HashSet<IpAddr> = cands.ips.iter().copied().collect();
            let extra: Vec<IpAddr> = read(&self.discovered)
                .get(&group.id)
                .into_iter()
                .flatten()
                .copied()
                .chain(current.iter().flat_map(|s| s.ips().collect::<Vec<_>>()))
                .collect();
            for ip in extra {
                if seen.insert(ip) {
                    cands.ips.push(ip);
                }
            }

            let target = match Target::for_group(group) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!(group = %group.id, "无法构建测速目标：{e:#}");
                    continue;
                }
            };
            let results = prober::probe_ips(&target, &cands.ips, &self.config.probe).await;

            // 测速成功的节点解除冷却
            {
                let mut bad = lock(&self.bad);
                for r in results.iter().filter(|r| selector::score(r).is_some()) {
                    bad.remove(&r.ip);
                }
            }

            let first = current.is_none();
            let outcome = selector::reselect(
                &results,
                current.as_ref().map(|s| s.primary),
                self.config.probe.switch_margin(),
                BACKUPS,
            );
            let usable = selector::rank(&results).len();
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let mut state = write(&self.state);
            let st = state.entry(group.id.clone()).or_default();
            st.last_probe = Some(Instant::now());
            st.candidates = cands.ips.len();
            match outcome {
                Reselect::Switched(sel) => {
                    if first {
                        tracing::info!(
                            group = %group.id, primary = %sel.primary,
                            score_ms = format_args!("{:.0}", sel.score), backups = ?sel.backups,
                            usable, candidates = cands.ips.len(), elapsed_ms, "选点完成"
                        );
                    } else {
                        st.switches += 1;
                        self.stats.reselected();
                        tracing::info!(
                            group = %group.id,
                            from = %current.as_ref().map_or_else(|| "-".to_owned(), |s| s.primary.to_string()),
                            to = %sel.primary,
                            score_ms = format_args!("{:.0}", sel.score),
                            "重新测速后切换主节点"
                        );
                    }
                    st.selection = Some(sel);
                }
                Reselect::Kept(sel) => {
                    tracing::debug!(
                        group = %group.id, primary = %sel.primary,
                        score_ms = format_args!("{:.0}", sel.score), usable, elapsed_ms,
                        "重新测速，保持主节点"
                    );
                    st.selection = Some(sel);
                }
                Reselect::None => {
                    tracing::warn!(
                        group = %group.id,
                        candidates = cands.ips.len(),
                        "没有可用节点，该组回退系统解析"
                    );
                    st.selection = None;
                }
            }
        }
    }

    pub fn status(&self) -> Status {
        let now = Instant::now();
        let state = read(&self.state);
        let bad = lock(&self.bad);
        Status {
            version: crate::VERSION.to_owned(),
            listen: self.config.listen,
            counters: self.stats.counters(),
            groups: self
                .groups
                .iter()
                .map(|g| {
                    let st = state.get(&g.id);
                    let sel = st.and_then(|s| s.selection.as_ref());
                    let cooling = sel
                        .map(|s| {
                            s.ips()
                                .filter(|ip| bad.get(ip).is_some_and(|&u| u > now))
                                .collect()
                        })
                        .unwrap_or_default();
                    GroupStatus {
                        id: g.id.clone(),
                        probe_host: g.probe_host.clone(),
                        primary: sel.map(|s| s.primary),
                        backups: sel.map(|s| s.backups.clone()).unwrap_or_default(),
                        score_ms: sel.map(|s| s.score),
                        last_probe_secs: st
                            .and_then(|s| s.last_probe)
                            .map(|t| now.duration_since(t).as_secs()),
                        candidates: st.map_or(0, |s| s.candidates),
                        switches: st.map_or(0, |s| s.switches),
                        cooling,
                    }
                })
                .collect(),
            domains: self.stats.domains(),
            nodes: self.stats.nodes(),
        }
    }

    /// 测试用：直接设置某组的选点结果。
    #[doc(hidden)]
    pub fn set_selection(&self, group: &str, sel: Selection) {
        write(&self.state)
            .entry(group.to_owned())
            .or_default()
            .selection = Some(sel);
    }
}

fn read<T>(l: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}

fn write<T>(l: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
