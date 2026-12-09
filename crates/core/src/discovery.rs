//! Multi-region discovery: queries the accelerated domains over DoH from the viewpoint of each
//! region's subnet (ECS) and collects the CDN edge nodes served there.
//!
//! Public resolvers forward ECS to the CDN's authoritative DNS, which is equivalent to querying
//! the authoritative servers with ECS directly, without walking the CNAME chain ourselves and
//! without being affected by plain-DNS hijacking.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::catalog::Group;
use crate::doh::{self, RESOLVERS};
use crate::net::is_public;

const BUILTIN_REGIONS: &str = include_str!("../../../data/regions.toml");

/// Maximum concurrent queries per resolver (too many get rate-limited: resets or refusals).
const CONCURRENCY_PER_RESOLVER: usize = 4;
/// Delay before retrying a failed query.
const RETRY_DELAY: Duration = Duration::from_millis(500);

/// A discovery viewpoint: a region's subnet.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub name: String,
    pub subnet: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegionsFile {
    regions: Vec<Region>,
}

/// Built-in region list.
pub fn builtin_regions() -> Result<Vec<Region>> {
    let f: RegionsFile =
        toml::from_str(BUILTIN_REGIONS).context("built-in regions.toml is invalid")?;
    Ok(f.regions)
}

/// Query result from one viewpoint.
#[derive(Debug, Clone)]
pub struct Sighting {
    /// Region name; None means no ECS (the resolver's own viewpoint).
    pub region: Option<String>,
    pub resolver: &'static str,
    pub ips: Vec<IpAddr>,
    pub error: Option<String>,
}

/// Discovery result for one group.
#[derive(Debug, Clone)]
pub struct GroupDiscovery {
    pub group: String,
    pub host: String,
    /// Observed CNAME chain (from the first successful query).
    pub cnames: Vec<String>,
    pub sightings: Vec<Sighting>,
    /// Deduplicated public IPs, in order of first appearance.
    pub ips: Vec<IpAddr>,
}

/// Discovers one group: each resolver × (no ECS + each region subnet). Failed queries are
/// recorded in the result rather than returned as errors.
pub async fn discover_group(
    client: &doh::Client,
    group: &Group,
    regions: &[Region],
) -> GroupDiscovery {
    let host: Arc<str> = group.probe_host.as_str().into();
    let mut set = JoinSet::new();
    let views: Vec<Option<&Region>> = std::iter::once(None)
        .chain(regions.iter().map(Some))
        .collect();
    let mut idx = 0usize;
    for resolver in RESOLVERS {
        let sem = Arc::new(Semaphore::new(CONCURRENCY_PER_RESOLVER));
        for view in &views {
            let (client, sem, host) = (client.clone(), sem.clone(), host.clone());
            let region = view.map(|r| (r.name.clone(), r.subnet.clone()));
            let i = idx;
            idx += 1;
            set.spawn(async move {
                let _permit = sem.acquire().await;
                let ecs = region.as_ref().map(|(_, s)| s.as_str());
                let mut res = client.query(resolver, &host, ecs).await;
                if res.is_err() {
                    // Resolvers occasionally rate-limit (reset/refuse) or SERVFAIL transiently; wait and retry once
                    tokio::time::sleep(RETRY_DELAY).await;
                    res = client.query(resolver, &host, ecs).await;
                }
                (i, resolver.name, region.map(|(n, _)| n), res)
            });
        }
    }
    let mut results: Vec<_> = Vec::with_capacity(idx);
    while let Some(joined) = set.join_next().await {
        if let Ok(r) = joined {
            results.push(r);
        }
    }
    results.sort_by_key(|(i, ..)| *i);

    let mut out = GroupDiscovery {
        group: group.id.clone(),
        host: group.probe_host.clone(),
        cnames: Vec::new(),
        sightings: Vec::with_capacity(results.len()),
        ips: Vec::new(),
    };
    let mut seen = HashSet::new();
    for (_, resolver, region, res) in results {
        match res {
            Ok(ans) => {
                if out.cnames.is_empty() {
                    out.cnames = ans.cnames;
                }
                let ips: Vec<_> = ans.ips.into_iter().filter(|ip| is_public(*ip)).collect();
                for &ip in &ips {
                    if seen.insert(ip) {
                        out.ips.push(ip);
                    }
                }
                out.sightings.push(Sighting {
                    region,
                    resolver,
                    ips,
                    error: None,
                });
            }
            Err(e) => out.sightings.push(Sighting {
                region,
                resolver,
                ips: Vec::new(),
                error: Some(format!("{e:#}")),
            }),
        }
    }
    out
}

/// Discovers several groups in turn.
pub async fn discover(
    groups: &[Group],
    regions: &[Region],
    timeout: Duration,
) -> Result<Vec<GroupDiscovery>> {
    let client = doh::Client::new(timeout)?;
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        out.push(discover_group(&client, g, regions).await);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::Pattern;

    #[test]
    fn builtin_regions_parse() {
        let regions = builtin_regions().unwrap();
        assert!(regions.len() >= 10);
        for r in &regions {
            let (net, len) = r
                .subnet
                .split_once('/')
                .expect("subnet needs a prefix length");
            net.parse::<IpAddr>().unwrap();
            assert!(len.parse::<u8>().unwrap() <= 32);
        }
    }

    /// Real-network test: ignored by default, run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn real_discovery() {
        let group = Group {
            id: "switch-atum".into(),
            description: String::new(),
            domains: vec![Pattern::parse("atum.hac.lp1.d4c.nintendo.net").unwrap()],
            probe_host: "atum.hac.lp1.d4c.nintendo.net".into(),
            scheme: crate::catalog::Scheme::Https,
            tls_ca: Some("nintendo-class2-g3".into()),
        };
        let regions = builtin_regions().unwrap();
        let res = discover(&[group], &regions[..3], Duration::from_secs(5))
            .await
            .unwrap();
        assert!(!res[0].ips.is_empty(), "{:?}", res[0].sightings);
        assert!(!res[0].cnames.is_empty());
    }
}
