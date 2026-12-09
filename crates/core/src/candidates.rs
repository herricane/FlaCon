//! 候选 IP 收集：系统 DNS 解析结果 + 内置种子。
//!
//! 阶段 2 会加入 DoH + ECS 多地区发现。

use std::collections::HashSet;
use std::net::IpAddr;
use std::time::Duration;

use crate::catalog::Group;
use crate::net::is_public;
use crate::seeds::Seeds;

/// 收集结果。
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    /// 去重后的候选 IP，系统 DNS 的结果排在前面。
    pub ips: Vec<IpAddr>,
    /// 来自系统 DNS 的数量。
    pub from_dns: usize,
    /// 系统 DNS 返回的非公网地址（多半是代理软件的 fake-IP），已丢弃。
    pub rejected: Vec<IpAddr>,
}

/// 收集一个组的候选 IP。系统 DNS 失败不算错误，只记日志。
pub async fn gather(group: &Group, seeds: &Seeds, dns_timeout: Duration) -> Candidates {
    let mut out = Candidates::default();
    let mut seen = HashSet::new();

    let lookup = tokio::net::lookup_host((group.probe_host.as_str(), group.port()));
    match tokio::time::timeout(dns_timeout, lookup).await {
        Ok(Ok(addrs)) => {
            for addr in addrs {
                let ip = addr.ip();
                if !is_public(ip) {
                    out.rejected.push(ip);
                } else if seen.insert(ip) {
                    out.ips.push(ip);
                    out.from_dns += 1;
                }
            }
        }
        Ok(Err(e)) => tracing::warn!(host = %group.probe_host, "系统 DNS 解析失败：{e}"),
        Err(_) => tracing::warn!(host = %group.probe_host, "系统 DNS 解析超时"),
    }
    if !out.rejected.is_empty() {
        tracing::warn!(
            host = %group.probe_host,
            rejected = ?out.rejected,
            "系统 DNS 返回了非公网地址，可能开启了代理软件（fake-IP / TUN），测速结果可能失真"
        );
    }

    for &ip in seeds.for_group(&group.id) {
        if is_public(ip) && seen.insert(ip) {
            out.ips.push(ip);
        }
    }
    out
}
