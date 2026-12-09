//! Minimal DoH (DNS over HTTPS) client using the JSON API, with EDNS Client Subnet support.
//!
//! DoH instead of UDP 53, because some environments (proxy software with TUN / fake-IP, ISP hijacking) tamper with plain DNS.
//! Resolvers are reached by IP (their certificates carry IP SANs), avoiding the chicken-and-egg problem of resolving the DoH server itself.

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

/// A DoH JSON resolver.
#[derive(Debug, Clone, Copy)]
pub struct Resolver {
    pub name: &'static str,
    pub ip: IpAddr,
}

/// Built-in resolvers: AliDNS (Alibaba) and DNSPod (Tencent), both supporting the `edns_client_subnet` parameter.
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

/// The result of one query.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    /// CNAME chain in order of appearance, excluding the queried name itself.
    pub cnames: Vec<String>,
    /// A records.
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

/// DoH client (shares one TLS configuration).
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

    /// Queries the A records of `name`; `ecs` is the client subnet (e.g. `"58.32.0.0/24"`).
    pub async fn query(
        &self,
        resolver: &Resolver,
        name: &str,
        ecs: Option<&str>,
    ) -> Result<Answer> {
        tokio::time::timeout(self.timeout, self.query_inner(resolver, name, ecs))
            .await
            .map_err(|_| anyhow!("{} query timed out", resolver.name))?
            .with_context(|| format!("{} query for {name} failed", resolver.name))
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
        // HTTP/1.0: the response is never chunked, so just read until the connection closes
        let req = format!(
            "GET {path} HTTP/1.0\r\nHost: {}\r\nAccept: application/dns-json\r\nUser-Agent: flacon/{}\r\n\r\n",
            resolver.ip,
            crate::VERSION
        );
        tls.write_all(req.as_bytes()).await?;
        let mut resp = Vec::new();
        // Some servers close without close_notify; treat UnexpectedEof as a normal end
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
        .context("incomplete HTTP response")?;
    let head = std::str::from_utf8(&resp[..split]).context("HTTP header is not UTF-8")?;
    let status_line = head.lines().next().unwrap_or("");
    if status_line.split_whitespace().nth(1) != Some("200") {
        bail!("unexpected HTTP status: {status_line}");
    }
    let json: Json =
        serde_json::from_slice(&resp[split + 4..]).context("DoH response is not valid JSON")?;
    if json.status != 0 {
        bail!("DNS error code {}", json.status);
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

/// Percent-encodes a query parameter, keeping `/` (DNSPod rejects `%2F`).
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
        // DNSPod returns Question as an array; a missing Answer is valid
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
        // "/" is valid in a query string and must stay unencoded: DNSPod answers %2F with 400
        assert_eq!(encode("58.32.0.0/24"), "58.32.0.0/24");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(
            encode("atum.hac.lp1.d4c.nintendo.net"),
            "atum.hac.lp1.d4c.nintendo.net"
        );
    }
}
