//! 多地区节点发现：以各地区网段（ECS）的视角通过 DoH 查询加速域名，收集各地的 CDN 边缘节点。
//!
//! 公共解析器会把 ECS 转发给 CDN 的权威 DNS，效果等同于直接带 ECS 查询权威 DNS，
//! 但不需要自己沿 CNAME 链找权威服务器，也不受明文 DNS 劫持影响。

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

/// 每个解析器同时进行的查询数上限（并发太高会被限流：连接重置或拒绝）。
const CONCURRENCY_PER_RESOLVER: usize = 4;
/// 查询失败后重试前的等待。
const RETRY_DELAY: Duration = Duration::from_millis(500);

/// 一个发现视角：地区网段。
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

/// 内置地区列表。
pub fn builtin_regions() -> Result<Vec<Region>> {
    let f: RegionsFile = toml::from_str(BUILTIN_REGIONS).context("内置 regions.toml 无效")?;
    Ok(f.regions)
}

/// 某个视角下的查询结果。
#[derive(Debug, Clone)]
pub struct Sighting {
    /// 地区名；None 表示不带 ECS（解析器自身视角）。
    pub region: Option<String>,
    pub resolver: &'static str,
    pub ips: Vec<IpAddr>,
    pub error: Option<String>,
}

/// 一个组的发现结果。
#[derive(Debug, Clone)]
pub struct GroupDiscovery {
    pub group: String,
    pub host: String,
    /// 观察到的 CNAME 链（取第一个成功的查询）。
    pub cnames: Vec<String>,
    pub sightings: Vec<Sighting>,
    /// 去重后的公网 IP，按首次出现顺序。
    pub ips: Vec<IpAddr>,
}

/// 对一个组做发现：每个解析器 ×（不带 ECS + 每个地区网段）。查询失败不算错误，记在结果里。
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
                    // 解析器偶尔限流（连接重置/拒绝）或临时 SERVFAIL，稍等重试一次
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

/// 依次对多个组做发现。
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
            let (net, len) = r.subnet.split_once('/').expect("网段需带前缀长度");
            net.parse::<IpAddr>().unwrap();
            assert!(len.parse::<u8>().unwrap() <= 32);
        }
    }

    /// 真实网络测试：默认忽略，`cargo test -- --ignored` 运行。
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
