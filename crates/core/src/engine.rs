//! Engine: holds the config, domain matcher, per-group selections and stats, and answers routing
//! queries from the proxy.
//! In the background it schedules periodic probes (with hysteresis) and discovery, and fails over
//! to a backup immediately when a selected node cannot be reached.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::task::JoinSet;

use crate::candidates;
use crate::catalog::{Group, Platform};
use crate::config::{Config, ProbeConfig};
use crate::discovery;
use crate::domain_log::DomainLog;
use crate::matcher::Matcher;
use crate::prober::{self, Target};
use crate::seeds::Seeds;
use crate::selector::{self, Reselect, Selection};
use crate::stats::{Counters, DomainStats, NodeStats, Stats};

/// Number of backups kept per group.
pub const BACKUPS: usize = 2;
/// After a selected node fails, no connections are sent to it for this long.
pub const FAIL_COOLDOWN: Duration = Duration::from_secs(60);
/// Delay before a failure-triggered early probe, so that a burst of failures causes one probe.
const REPROBE_DEBOUNCE: Duration = Duration::from_secs(10);

pub struct Engine {
    platforms: Vec<Platform>,
    config: Config,
    groups: Vec<Group>,
    matcher: Matcher,
    seeds: Seeds,
    state: RwLock<HashMap<String, GroupState>>,
    /// Nodes in cooldown: IP → end of cooldown.
    bad: Mutex<HashMap<IpAddr, Instant>>,
    /// Discovery results: group ID → IPs.
    discovered: RwLock<HashMap<String, Vec<IpAddr>>>,
    /// Wakes the scheduler for an early probe after a failure.
    reprobe: Notify,
    pub stats: Stats,
    domain_log: Option<DomainLog>,
    /// Set once the first probe round has finished for every group.
    probed: AtomicBool,
}

#[derive(Debug, Default)]
struct GroupState {
    selection: Option<Selection>,
    /// The selection comes from the quick start-up round; the first full round may replace it
    /// without counting as a switch.
    provisional: bool,
    /// The best nodes of the last full (or quick) round, re-measured every minute in between.
    top: Vec<IpAddr>,
    last_probe: Option<Instant>,
    candidates: usize,
    switches: u64,
}

/// A probe round: the quick one at start-up, or a full one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// One handshake per candidate with a short timeout: a good node fast, if not the best.
    Quick,
    /// Every candidate, with all rounds.
    Full,
    /// Only the current nodes and the last full round's best: notices a node slowing down
    /// within a minute without re-measuring hundreds of candidates each time.
    Light,
}

/// How often the light round runs between full rounds.
const LIGHT_EVERY: Duration = Duration::from_secs(60);
/// How many of a full round's best nodes the light round re-measures.
const LIGHT_SET: usize = 10;

/// Timeout of each quick-round handshake. The nodes worth having answer well within it.
const QUICK_TIMEOUT_MS: u64 = 1200;

impl Pass {
    fn config(self, cfg: &ProbeConfig) -> ProbeConfig {
        match self {
            Pass::Full | Pass::Light => cfg.clone(),
            // One handshake per node, so more of them can be in flight at once
            Pass::Quick => ProbeConfig {
                rounds: 1,
                timeout_ms: cfg.timeout_ms.min(QUICK_TIMEOUT_MS),
                concurrency: cfg.concurrency * 2,
                ..cfg.clone()
            },
        }
    }
}

/// Runtime status as shown by `flacon status`.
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
    /// None if probing has not finished or no node is usable (fall back to system DNS).
    pub primary: Option<IpAddr>,
    pub backups: Vec<IpAddr>,
    pub score_ms: Option<f64>,
    /// Seconds since the last probe.
    #[serde(default)]
    pub last_probe_secs: Option<u64>,
    /// Number of candidates in the last probe.
    #[serde(default)]
    pub candidates: usize,
    /// Primary switches (failovers + switches after re-probe).
    #[serde(default)]
    pub switches: u64,
    /// Nodes currently in cooldown (not used).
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
        let enabled: Vec<Platform> = platforms.iter().map(|&p| p.clone()).collect();
        let domain_log = config
            .domain_log
            .as_deref()
            .map(DomainLog::open)
            .transpose()?;
        Ok(Arc::new(Self {
            config,
            platforms: enabled,
            groups,
            matcher,
            seeds,
            state: RwLock::new(HashMap::new()),
            bad: Mutex::new(HashMap::new()),
            discovered: RwLock::new(HashMap::new()),
            reprobe: Notify::new(),
            stats: Stats::default(),
            domain_log,
            probed: AtomicBool::new(false),
        }))
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The enabled platforms.
    pub fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn domain_log(&self) -> Option<&DomainLog> {
        self.domain_log.as_ref()
    }

    /// Routing lookup: returns the group ID and the selected IPs (primary first, nodes in cooldown skipped).
    /// The group is None if no group matches; the IP list is empty if a group matches but has no usable
    /// node (fall back to system DNS).
    ///
    /// Nodes are only verified for their group's scheme, so a request on the other standard port
    /// (HTTPS to a group probed over HTTP, or the reverse) is not accelerated: such a node may not
    /// serve that scheme at all.
    pub fn route(&self, host: &str, port: u16) -> (Option<&str>, Vec<IpAddr>) {
        let Some(group) = self.matcher.lookup(host) else {
            return (None, Vec::new());
        };
        let group_port = self.groups.iter().find(|g| g.id == group).map(Group::port);
        if let Some(gp) = group_port
            && gp != port
            && matches!((gp, port), (80, 443) | (443, 80))
        {
            return (None, Vec::new());
        }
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

    /// Called when the proxy fails to connect to a selected node: the node enters cooldown; if it was the
    /// primary, a backup is promoted immediately and an early probe is scheduled.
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
                // Move the failed node to the end: after cooldown it is still a last resort
                sel.backups.push(ip);
                sel.primary = next;
                st.switches += 1;
                self.stats.failover();
                tracing::warn!(group, failed = %ip, primary = %next, "primary unreachable, failed over to backup");
            } else {
                tracing::warn!(group, failed = %ip, "primary unreachable and no usable backup, falling back to system DNS");
            }
        }
        drop(state);
        self.reprobe.notify_one();
    }

    /// Records a domain seen by the proxy (domain log).
    pub fn saw_domain(&self, host: &str, group: Option<&str>) {
        if let Some(log) = &self.domain_log {
            log.record(host, group);
        }
    }

    /// Background scheduler: probe → discovery (when due) → wait for the next round or a failure.
    /// Never returns.
    pub async fn run(self: Arc<Self>) {
        let probe_every = Duration::from_secs(self.config.probe.interval_secs);
        let discover_every = Duration::from_secs(self.config.discovery.interval_secs);
        let mut next_discovery = Instant::now();
        // A quick round first, so acceleration starts within a second or two; the full round
        // follows at once and may refine the choice. Between full rounds, a light round every
        // minute re-measures the nodes in use and the best few.
        self.probe_all(Pass::Quick).await;
        let mut next_full = Instant::now();
        loop {
            if Instant::now() >= next_full {
                next_full = Instant::now() + probe_every;
                self.probe_all(Pass::Full).await;
                if self.config.discovery.enabled && Instant::now() >= next_discovery {
                    next_discovery = Instant::now() + discover_every;
                    let new = self.refresh_discovery().await;
                    if new > 0 {
                        tracing::info!(new, "discovery found new nodes, re-probing now");
                        next_full = Instant::now();
                        continue;
                    }
                }
            } else {
                self.probe_all(Pass::Light).await;
            }
            tokio::select! {
                _ = tokio::time::sleep(LIGHT_EVERY.min(probe_every)) => {}
                _ = self.reprobe.notified() => {
                    tokio::time::sleep(REPROBE_DEBOUNCE).await;
                    tracing::info!("re-probing early after a node failure");
                    next_full = Instant::now();
                }
            }
        }
    }

    /// Runs discovery and returns the number of new IPs (not previously in any candidate source).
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
                tracing::warn!("discovery failed: {e:#}");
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
            "discovery finished"
        );
        new
    }

    /// Probes all groups and updates their selections.
    async fn probe_all(self: &Arc<Self>, pass: Pass) {
        // Groups are probed in parallel, so a round takes about as long as the slowest group
        let mut set = JoinSet::new();
        for idx in 0..self.groups.len() {
            let this = Arc::clone(self);
            set.spawn(async move { this.probe_group(&this.groups[idx], pass).await });
        }
        while let Some(joined) = set.join_next().await {
            if let Err(e) = joined {
                tracing::error!("probe task panicked: {e}");
            }
        }
        self.probed.store(true, Ordering::Release);
    }

    /// Whether the first probe round has finished (until then, accelerated domains use system DNS).
    pub fn probed(&self) -> bool {
        self.probed.load(Ordering::Acquire)
    }

    /// Probes one group and updates its selection under the hysteresis rule.
    async fn probe_group(&self, group: &Group, pass: Pass) {
        let dns_timeout = Duration::from_millis(self.config.probe.timeout_ms);
        let started = Instant::now();
        let (current, top) = read(&self.state)
            .get(&group.id)
            .map(|s| (s.selection.clone(), s.top.clone()))
            .unwrap_or_default();
        let mut cands = if pass == Pass::Light && !top.is_empty() {
            candidates::Candidates {
                ips: top,
                ..Default::default()
            }
        } else {
            candidates::gather(group, &self.seeds, dns_timeout).await
        };
        // Add discovered nodes (except in a light round) and the currently selected ones (so they
        // are re-measured every round)
        let mut seen: HashSet<IpAddr> = cands.ips.iter().copied().collect();
        let discovered: Vec<IpAddr> = if pass == Pass::Light {
            Vec::new()
        } else {
            read(&self.discovered)
                .get(&group.id)
                .into_iter()
                .flatten()
                .copied()
                .collect()
        };
        let extra: Vec<IpAddr> = discovered
            .into_iter()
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
                tracing::error!(group = %group.id, "cannot build probe target: {e:#}");
                return;
            }
        };
        let results =
            prober::probe_ips(&target, &cands.ips, &pass.config(&self.config.probe)).await;

        // Nodes that probed OK leave cooldown
        {
            let mut bad = lock(&self.bad);
            for r in results.iter().filter(|r| selector::score(r).is_some()) {
                bad.remove(&r.ip);
            }
        }

        let provisional = read(&self.state)
            .get(&group.id)
            .is_some_and(|s| s.provisional);
        // Replacing the quick round's pick is still part of the initial selection
        let first = current.is_none() || provisional;
        let outcome = selector::reselect(
            &results,
            // The quick round's pick gets no hysteresis bonus: the full round just takes the best
            current.as_ref().filter(|_| !provisional).map(|s| s.primary),
            self.config.probe.switch_margin(),
            BACKUPS,
        );
        let usable = selector::rank(&results).len();
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mut state = write(&self.state);
        let st = state.entry(group.id.clone()).or_default();
        st.last_probe = Some(Instant::now());
        if pass != Pass::Light {
            st.candidates = cands.ips.len();
            st.provisional = pass == Pass::Quick;
            st.top = selector::rank(&results)
                .iter()
                .take(LIGHT_SET)
                .map(|r| r.result.ip)
                .collect();
        }
        match outcome {
            Reselect::Switched(sel) => {
                if first {
                    tracing::info!(
                        group = %group.id, primary = %sel.primary,
                        score_ms = format_args!("{:.0}", sel.score), backups = ?sel.backups,
                        usable, candidates = cands.ips.len(), elapsed_ms, ?pass, "node selected"
                    );
                } else {
                    st.switches += 1;
                    self.stats.reselected();
                    tracing::info!(
                        group = %group.id,
                        from = %current.as_ref().map_or_else(|| "-".to_owned(), |s| s.primary.to_string()),
                        to = %sel.primary,
                        score_ms = format_args!("{:.0}", sel.score),
                        "switched primary after re-probe"
                    );
                }
                st.selection = Some(sel);
            }
            Reselect::Kept(sel) => {
                tracing::debug!(
                    group = %group.id, primary = %sel.primary,
                    score_ms = format_args!("{:.0}", sel.score), usable, elapsed_ms,
                    "re-probed, keeping primary"
                );
                st.selection = Some(sel);
            }
            Reselect::None => {
                tracing::warn!(
                    group = %group.id,
                    candidates = cands.ips.len(),
                    "no usable node, group falls back to system DNS"
                );
                st.selection = None;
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

    /// For tests: sets a group's selection directly.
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
