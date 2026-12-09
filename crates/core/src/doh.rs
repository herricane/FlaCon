//! 极简 DoH（DNS over HTTPS）客户端：JSON 接口，支持 EDNS Client Subnet。
//!
//! 用 DoH 而不是 UDP 53：一些网络环境（代理软件的 TUN / fake-IP、运营商劫持）会篡改明文 DNS。
//! 直连解析器的 IP（证书里带 IP SAN），避免"解析 DoH 服务器自身"的鸡生蛋问题。

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

/// 一个 DoH JSON 解析器。
#[derive(Debug, Clone, Copy)]
pub struct Resolver {
    pub name: &'static str,
    pub ip: IpAddr,
}

/// 内置解析器：阿里 AliDNS、腾讯 DNSPod，均支持 `edns_client_subnet` 参数。
pub const RESOLVERS: &[Resolver] = &[
    Resolver {
        name: "AliDNS",
        ip: IpAddr::V4(std::net::Ipv4Addr::new(223, 5, 5, 5)),
    },
    Resolver {
        name: "DNSPod",
        ip: IpAddr::V4(std::net::Ipv4Addr::new(1, 12, 12, 12)),
    },
];

/// 一次查询的结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    /// CNAME 链（按出现顺序，不含查询的域名本身）。
    pub cnames: Vec<String>,
    /// A 记录。
    pub ips: Vec<IpAddr>,
}

#[derive(Deserialize)]
struct Json {
    #[serde(rename = "Status")]
    status: u32,
    #[serde(rename = "Answer", default)]
    answer: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    rtype: u16,
    data: String,
}

/// DoH 客户端（共享 TLS 配置）。
#[derive(Clone)]
pub struct Client {
    tls: Arc<ClientConfig>,
    timeout: Duration,
}

impl Client {
    pub fn new(timeout: Duration) -> Result<Self> {
        Ok(Self {
            tls: crate::tls::client_config(None)?,
            timeout,
        })
    }

    /// 查询 `name` 的 A 记录；`ecs` 为客户端网段（如 `"58.32.0.0/24"`）。
    pub async fn query(
        &self,
        resolver: &Resolver,
        name: &str,
        ecs: Option<&str>,
    ) -> Result<Answer> {
        tokio::time::timeout(self.timeout, self.query_inner(resolver, name, ecs))
            .await
            .map_err(|_| anyhow!("{} 查询超时", resolver.name))?
            .with_context(|| format!("{} 查询 {name} 失败", resolver.name))
    }

    async fn query_inner(
        &self,
        resolver: &Resolver,
        name: &str,
        ecs: Option<&str>,
    ) -> Result<Answer> {
        let mut path = format!("/resolve?name={}&type=1", encode(name));
        if let Some(ecs) = ecs {
            path.push_str("&edns_client_subnet=");
            path.push_str(&encode(ecs));
        }
        let tcp = TcpStream::connect(SocketAddr::new(resolver.ip, 443)).await?;
        tcp.set_nodelay(true).ok();
        let mut tls = TlsConnector::from(self.tls.clone())
            .connect(ServerName::IpAddress(resolver.ip.into()), tcp)
            .await?;
        // HTTP/1.0：响应不会用分块编码，读到连接关闭即可
        let req = format!(
            "GET {path} HTTP/1.0\r\nHost: {}\r\nAccept: application/dns-json\r\nUser-Agent: flacon/{}\r\n\r\n",
            resolver.ip,
            crate::VERSION
        );
        tls.write_all(req.as_bytes()).await?;
        let mut resp = Vec::new();
        // 有的服务器关闭连接时不发 close_notify，读到的 UnexpectedEof 视为正常结束
        match tls.take(256 * 1024).read_to_end(&mut resp).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !resp.is_empty() => {}
            Err(e) => return Err(e.into()),
        }
        parse_response(&resp)
    }
}

fn parse_response(resp: &[u8]) -> Result<Answer> {
    let split = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("HTTP 响应不完整")?;
    let head = std::str::from_utf8(&resp[..split]).context("HTTP 头不是 UTF-8")?;
    let status_line = head.lines().next().unwrap_or("");
    if status_line.split_whitespace().nth(1) != Some("200") {
        bail!("HTTP 状态异常：{status_line}");
    }
    let json: Json = serde_json::from_slice(&resp[split + 4..]).context("DoH 响应不是有效 JSON")?;
    if json.status != 0 {
        bail!("DNS 错误码 {}", json.status);
    }
    let mut ans = Answer::default();
    for r in json.answer {
        match r.rtype {
            1 => {
                if let Ok(ip) = r.data.parse() {
                    ans.ips.push(ip);
                }
            }
            5 => ans.cnames.push(r.data.trim_end_matches('.').to_owned()),
            _ => {}
        }
    }
    Ok(ans)
}

/// URL 查询参数编码。保留 `/`（DNSPod 不接受 `%2F`）。
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_alidns_style_response() {
        let body = r#"{"Status":0,"Question":{"name":"a.com.","type":1},"Answer":[
            {"name":"a.com.","TTL":5,"type":5,"data":"a.com.edgesuite.net."},
            {"name":"a.com.edgesuite.net.","TTL":5,"type":5,"data":"a1.d.akamai.net."},
            {"name":"a1.d.akamai.net.","TTL":20,"type":1,"data":"2.17.106.180"},
            {"name":"a1.d.akamai.net.","TTL":20,"type":1,"data":"23.200.231.111"}]}"#;
        let resp = format!(
            "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let ans = parse_response(resp.as_bytes()).unwrap();
        assert_eq!(ans.cnames, ["a.com.edgesuite.net", "a1.d.akamai.net"]);
        assert_eq!(ans.ips.len(), 2);
    }

    #[test]
    fn parses_dnspod_style_and_errors() {
        // DNSPod 的 Question 是数组；没有 Answer 也合法
        let ok =
            "HTTP/1.1 200 OK\r\n\r\n{\"Status\":0,\"Question\":[{\"name\":\"x.\",\"type\":1}]}";
        assert_eq!(parse_response(ok.as_bytes()).unwrap(), Answer::default());
        let nx = "HTTP/1.1 200 OK\r\n\r\n{\"Status\":3}";
        assert!(parse_response(nx.as_bytes()).is_err());
        let bad = "HTTP/1.1 500 Oops\r\n\r\n{}";
        assert!(parse_response(bad.as_bytes()).is_err());
        assert!(parse_response(b"garbage").is_err());
    }

    #[test]
    fn url_encoding() {
        // "/" 在查询串里合法，不能编码：DNSPod 不认 %2F（返回 400）
        assert_eq!(encode("58.32.0.0/24"), "58.32.0.0/24");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(
            encode("atum.hac.lp1.d4c.nintendo.net"),
            "atum.hac.lp1.d4c.nintendo.net"
        );
    }
}
