//! 网络相关的小工具。

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// 是否是可用作 CDN 候选的公网地址。
///
/// 排除回环、私有、链路本地、CGNAT、组播、文档保留段，以及代理软件 fake-IP
/// 常用的 198.18.0.0/15（基准测试保留段）。
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(v6),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b)) // 100.64.0.0/10 CGNAT
        || (a == 198 && (b == 18 || b == 19)) // 198.18.0.0/15 fake-IP / 基准测试
        || (a == 192 && b == 0 && c == 0)) // 192.0.0.0/24 IETF 协议分配
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 ULA
        || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 链路本地
        || (s[0] == 0x2001 && s[1] == 0x0db8)) // 2001:db8::/32 文档
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_filter() {
        for ip in ["23.204.80.239", "2.17.106.180", "2606:4700::1"] {
            assert!(is_public(ip.parse().unwrap()), "{ip} 应是公网");
        }
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "198.18.0.120",
            "198.19.255.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:198.18.0.1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip} 不应是公网");
        }
    }
}
