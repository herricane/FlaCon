//! Candidate gathering: system DNS answers plus built-in seeds.
//!
//! Discovered nodes (DoH + ECS) are added by the engine.

use std::collections::HashSet;
use std::net::IpAddr;
use std::time::Duration;

use crate::catalog::Group;
use crate::net::is_public;
use crate::seeds::Seeds;

/// Gathered candidates.
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    /// Deduplicated candidate IPs, system DNS answers first.
    pub ips: Vec<IpAddr>,
    /// How many came from system DNS.
    pub from_dns: usize,
    /// Non-public addresses returned by system DNS (most likely proxy fake IPs), discarded.
    pub rejected: Vec<IpAddr>,
}

/// Gathers a group's candidates. A system DNS failure is logged, not returned as an error.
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
        Ok(Err(e)) => tracing::warn!(host = %group.probe_host, "system DNS lookup failed: {e}"),
        Err(_) => tracing::warn!(host = %group.probe_host, "system DNS lookup timed out"),
    }
    if !out.rejected.is_empty() {
        if crate::netenv::bypass().is_some() {
            // Expected under TUN: fake-IP answers; seeds and discovery provide the candidates
            tracing::debug!(host = %group.probe_host, rejected = ?out.rejected, "ignoring non-public system DNS answers (proxy software fake-IP)");
        } else {
            tracing::warn!(
                host = %group.probe_host,
                rejected = ?out.rejected,
                "system DNS returned non-public addresses; proxy software (fake-IP / TUN) may be running, so probe results may be skewed"
            );
        }
    }

    for &ip in seeds.for_group(&group.id) {
        if is_public(ip) && seen.insert(ip) {
            out.ips.push(ip);
        }
    }
    out
}
