//! Local HTTP proxy: CONNECT tunnel pass-through plus absolute-URI forwarding for plain HTTP.
//!
//! Routing only, no decryption or tampering: bytes inside a CONNECT tunnel are relayed as-is; for plain
//! HTTP only the request line is rewritten (absolute URI → path) and hop-by-hop headers are removed.
//! Connections to accelerated domains go to the selected nodes; everything else resolves and connects normally.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

use crate::engine::Engine;
use crate::net::is_public;
use crate::stats::{RouteKind, Stats};
use crate::upstream;

/// Maximum size of the request head.
const MAX_HEAD: usize = 64 * 1024;
/// Timeout for reading the request head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
/// Timeout for connecting to an upstream (per IP).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Close a tunnel when neither direction has carried data for this long.
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// Maximum concurrent connections; accepting pauses above this.
const MAX_CONNECTIONS: usize = 512;
/// Relay buffer size (per direction).
const BUF_SIZE: usize = 16 * 1024;
/// Path of the status endpoint (loopback only).
pub const STATUS_PATH: &str = "/flacon/status";

/// Accepts connections on a bound listener forever. Only LAN / loopback clients are accepted.
pub async fn serve(engine: Arc<Engine>, listener: TcpListener) -> Result<()> {
    let limit = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let permit = limit.clone().acquire_owned().await?;
        let (stream, peer) = match listener.accept().await {
            Ok(x) => x,
            Err(e) => {
                // Transient errors such as running out of file descriptors: back off briefly instead of spinning
                tracing::warn!("accept failed: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        if is_public(peer.ip()) {
            tracing::warn!(%peer, "rejected connection from a public address");
            continue;
        }
        stream.set_nodelay(true).ok();
        let engine = engine.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(&engine, stream, peer).await {
                tracing::debug!(%peer, "connection ended: {e:#}");
            }
            drop(permit);
        });
    }
}

async fn handle(engine: &Engine, mut client: TcpStream, peer: SocketAddr) -> Result<()> {
    let (head, leftover) = tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut client))
        .await
        .map_err(|_| anyhow!("timed out reading the request head"))??;

    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut req = httparse::Request::new(&mut headers);
    if let Err(e) = req.parse(&head) {
        respond(
            &mut client,
            400,
            "Bad Request",
            &format!("malformed request: {e}\n"),
        )
        .await;
        bail!("malformed request: {e}");
    }
    let (Some(method), Some(target)) = (req.method, req.path) else {
        bail!("incomplete request");
    };

    if target.starts_with('/') && !method.eq_ignore_ascii_case("CONNECT") {
        // Requests addressed to the proxy itself (status endpoint etc.) are not counted
        return local(engine, client, peer, method, target).await;
    }
    let _conn = engine.stats.connection();
    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(target, 443)?;
        tunnel(engine, client, peer, &host, port, &leftover).await
    } else {
        forward(engine, client, peer, &req, &leftover).await
    }
}

/// CONNECT tunnel.
async fn tunnel(
    engine: &Engine,
    mut client: TcpStream,
    peer: SocketAddr,
    host: &str,
    port: u16,
    leftover: &[u8],
) -> Result<()> {
    let (group, preferred) = engine.route(host);
    engine.saw_domain(host, group);
    let (mut up, node) = match open_upstream(engine, host, port, group, &preferred, peer).await {
        Ok(up) => up,
        Err(e) => {
            respond(&mut client, 502, "Bad Gateway", &format!("{e:#}\n")).await;
            return Err(e);
        }
    };
    client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    let first = leftover.len() as u64;
    if first > 0 {
        up.write_all(leftover).await?;
        engine.stats.add_up(first);
    }
    let p = pump(client, up, &engine.stats).await;
    finish(engine, host, group, node, first + p.up, &p);
    Ok(())
}

/// Absolute-URI forwarding for plain HTTP. Each client connection forwards a single request
/// (the upstream is sent `Connection: close`).
async fn forward(
    engine: &Engine,
    mut client: TcpStream,
    peer: SocketAddr,
    req: &httparse::Request<'_, '_>,
    leftover: &[u8],
) -> Result<()> {
    let method = req.method.unwrap_or("GET");
    let target = req.path.unwrap_or("");
    let Some((host, port, path)) = parse_http_uri(target) else {
        respond(
            &mut client,
            400,
            "Bad Request",
            "only absolute http:// URIs are supported; use CONNECT for HTTPS\n",
        )
        .await;
        bail!("unsupported request target {target:?}");
    };
    let (group, preferred) = engine.route(&host);
    engine.saw_domain(&host, group);
    let (mut up, node) = match open_upstream(engine, &host, port, group, &preferred, peer).await {
        Ok(up) => up,
        Err(e) => {
            respond(&mut client, 502, "Bad Gateway", &format!("{e:#}\n")).await;
            return Err(e);
        }
    };

    let head = rewrite_head(method, path, req, &host, port);
    up.write_all(&head).await?;
    if !leftover.is_empty() {
        up.write_all(leftover).await?;
    }
    let first = (head.len() + leftover.len()) as u64;
    engine.stats.add_up(first);
    let p = pump(client, up, &engine.stats).await;
    finish(engine, &host, group, node, first + p.up, &p);
    Ok(())
}

/// Connection finished: record per-domain and per-node stats.
fn finish(
    engine: &Engine,
    host: &str,
    group: Option<&str>,
    node: Option<IpAddr>,
    up: u64,
    p: &Pumped,
) {
    engine.stats.record_domain(host, group, up, p.down);
    if let (Some(g), Some(ip)) = (group, node) {
        engine.stats.node_transfer(ip, g, p.down, p.down_active);
    }
}

/// Requests addressed to the proxy itself (origin-form): the status endpoint and an info page.
async fn local(
    engine: &Engine,
    mut client: TcpStream,
    peer: SocketAddr,
    method: &str,
    path: &str,
) -> Result<()> {
    if method == "GET" && path == STATUS_PATH {
        if !peer.ip().is_loopback() {
            respond(
                &mut client,
                403,
                "Forbidden",
                "the status endpoint is only available from this machine\n",
            )
            .await;
            return Ok(());
        }
        let body = serde_json::to_string(&engine.status())?;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        client.write_all(resp.as_bytes()).await?;
        return Ok(());
    }
    if method == "GET" && path == "/" {
        respond(
            &mut client,
            200,
            "OK",
            &format!(
                "FlaCon {} proxy is running. Point your console's proxy server setting at this machine.\n",
                crate::VERSION
            ),
        )
        .await;
        return Ok(());
    }
    respond(&mut client, 404, "Not Found", "Not Found\n").await;
    Ok(())
}

/// Connects to the upstream and records routing stats. Returns (stream, the selected node's IP;
/// None on fallback or direct).
/// Selected nodes that cannot be reached are reported to the engine, triggering failover.
async fn open_upstream(
    engine: &Engine,
    host: &str,
    port: u16,
    group: Option<&str>,
    preferred: &[IpAddr],
    peer: SocketAddr,
) -> Result<(TcpStream, Option<IpAddr>)> {
    let started = Instant::now();
    let on_fail = |ip| {
        if let Some(g) = group {
            engine.report_failure(g, ip);
        }
    };
    match upstream::connect(host, port, preferred, CONNECT_TIMEOUT, on_fail).await {
        Ok(c) => {
            let kind = match (group, c.preferred) {
                (None, _) => RouteKind::Direct,
                (Some(_), true) => RouteKind::Accelerated,
                (Some(_), false) => RouteKind::Fallback,
            };
            engine.stats.routed(kind);
            let log = |msg| {
                tracing::debug!(
                    %peer, %host, port, upstream = %c.addr, group = group.unwrap_or("-"),
                    connect_ms = started.elapsed().as_millis() as u64, "{msg}"
                )
            };
            match kind {
                RouteKind::Accelerated => log("accelerated"),
                RouteKind::Fallback => {
                    tracing::info!(%host, upstream = %c.addr, "accelerated domain fell back to system DNS (no usable node, or probing not finished yet)")
                }
                RouteKind::Direct => log("direct"),
            }
            let node = (kind == RouteKind::Accelerated).then(|| c.addr.ip());
            Ok((c.stream, node))
        }
        Err(e) => {
            engine.stats.failed();
            tracing::warn!(%peer, %host, port, "failed to connect upstream: {e:#}");
            Err(e)
        }
    }
}

/// Reads up to the end of the request head (`\r\n\r\n`). Returns (head, bytes already read past the head).
async fn read_head(stream: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    let mut scanned: usize = 0;
    loop {
        let n = stream
            .read(&mut chunk)
            .await
            .context("failed to read request")?;
        if n == 0 {
            bail!("client closed the connection before the end of the request head");
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_head_end(&buf[scanned.saturating_sub(3)..]) {
            let end = scanned.saturating_sub(3) + pos;
            let rest = buf.split_off(end);
            return Ok((buf, rest));
        }
        if buf.len() > MAX_HEAD {
            bail!("request head too large");
        }
        scanned = buf.len();
    }
}

/// Finds `\r\n\r\n` in `buf` and returns the position just after it.
fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

/// Parses `host:port` / `[v6]:port` / `host`.
fn split_host_port(s: &str, default_port: u16) -> Result<(String, u16)> {
    let (host, port) = if let Some(rest) = s.strip_prefix('[') {
        let (h, after) = rest.split_once(']').context("IPv6 address is missing ]")?;
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => bail!("invalid address {s:?}"),
        };
        (h, port)
    } else {
        match s.rsplit_once(':') {
            Some((h, p)) if !h.contains(':') => (h, Some(p)),
            _ => (s, None),
        }
    };
    let port = match port {
        Some(p) => p.parse().with_context(|| format!("invalid port {p:?}"))?,
        None => default_port,
    };
    if host.is_empty() {
        bail!("empty host name");
    }
    Ok((crate::matcher::normalize(host), port))
}

/// Parses `http://host[:port][/path]` and returns (host, port, path).
fn parse_http_uri(uri: &str) -> Option<(String, u16, &str)> {
    let scheme_end = uri.find("://")?;
    if !uri[..scheme_end].eq_ignore_ascii_case("http") {
        return None;
    }
    let rest = &uri[scheme_end + 3..];
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], &rest[i..]),
        Some(i) => (&rest[..i], &rest[i..]), // "http://host?x": the caller prepends "/" to the path
        None => (rest, "/"),
    };
    // Strip userinfo
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
    let (host, port) = split_host_port(authority, 80).ok()?;
    Some((host, port, path))
}

/// Hop-by-hop headers: not forwarded upstream.
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "proxy-connection",
    "keep-alive",
    "proxy-authorization",
    "proxy-authenticate",
    "te",
    "trailer",
    "upgrade",
];

/// Rewrites the request head: origin-form request line, hop-by-hop headers removed, Host added if
/// missing, and `Connection: close`.
fn rewrite_head(
    method: &str,
    path: &str,
    req: &httparse::Request<'_, '_>,
    host: &str,
    port: u16,
) -> Vec<u8> {
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    // Headers listed in Connection are hop-by-hop too
    let listed: Vec<String> = req
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("connection"))
        .flat_map(|h| {
            String::from_utf8_lossy(h.value)
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = format!("{method} {path} HTTP/1.1\r\n").into_bytes();
    let mut has_host = false;
    for h in req.headers.iter() {
        let name = h.name.to_ascii_lowercase();
        if HOP_BY_HOP.contains(&name.as_str()) || listed.contains(&name) {
            continue;
        }
        has_host |= name == "host";
        out.extend_from_slice(h.name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(h.value);
        out.extend_from_slice(b"\r\n");
    }
    if !has_host {
        let host_hdr = if port == 80 {
            host.to_owned()
        } else {
            format!("{host}:{port}")
        };
        out.extend_from_slice(format!("Host: {host_hdr}\r\n").as_bytes());
    }
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out
}

/// Sends a simple text response. Write errors are ignored (the client may be gone).
async fn respond(client: &mut TcpStream, code: u16, reason: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = client.write_all(resp.as_bytes()).await;
}

/// Relays both directions until both finish or both have been idle longer than IDLE_TIMEOUT.
/// Result of a relay.
struct Pumped {
    up: u64,
    down: u64,
    /// Time from the first to the last downstream byte (used for the real download rate).
    down_active: Duration,
}

async fn pump(client: TcpStream, upstream: TcpStream, stats: &Stats) -> Pumped {
    let started = Instant::now();
    let last = AtomicU64::new(0); // milliseconds from `started` to the latest activity
    let (cr, cw) = client.into_split();
    let (ur, uw) = upstream.into_split();
    let up = copy_half(cr, uw, started, &last, |n| stats.add_up(n));
    let down = copy_half(ur, cw, started, &last, |n| stats.add_down(n));
    let ((up, _), (down, down_active)) = tokio::join!(up, down);
    Pumped {
        up,
        down,
        down_active,
    }
}

async fn copy_half(
    mut r: OwnedReadHalf,
    mut w: OwnedWriteHalf,
    started: Instant,
    last: &AtomicU64,
    count: impl Fn(u64),
) -> (u64, Duration) {
    let mut buf = vec![0u8; BUF_SIZE];
    let mut total = 0u64;
    let mut first_byte: Option<Instant> = None;
    let mut last_byte = started;
    loop {
        let n = match tokio::time::timeout(IDLE_TIMEOUT, r.read(&mut buf)).await {
            Ok(Ok(0)) | Ok(Err(_)) => break,
            Ok(Ok(n)) => n,
            Err(_) => {
                // This direction is idle; close only if the other one is too (during a download the
                // upstream direction is normally silent for long stretches)
                let idle = started.elapsed().as_millis() as u64 - last.load(Relaxed);
                if idle >= IDLE_TIMEOUT.as_millis() as u64 {
                    break;
                }
                continue;
            }
        };
        match tokio::time::timeout(IDLE_TIMEOUT, w.write_all(&buf[..n])).await {
            Ok(Ok(())) => {}
            _ => break,
        }
        last.store(started.elapsed().as_millis() as u64, Relaxed);
        count(n as u64);
        total += n as u64;
        let now = Instant::now();
        first_byte.get_or_insert(now);
        last_byte = now;
    }
    let _ = w.shutdown().await; // half-close: pass EOF on to the peer
    (total, first_byte.map_or(Duration::ZERO, |f| last_byte - f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_port() {
        let ok = |s, d| split_host_port(s, d).unwrap();
        assert_eq!(ok("A.com:8443", 443), ("a.com".into(), 8443));
        assert_eq!(ok("a.com", 443), ("a.com".into(), 443));
        assert_eq!(ok("[::1]:443", 80), ("::1".into(), 443));
        assert_eq!(ok("[::1]", 80), ("::1".into(), 80));
        assert_eq!(ok("1.2.3.4:80", 443), ("1.2.3.4".into(), 80));
        assert!(split_host_port("a.com:x", 443).is_err());
        assert!(split_host_port(":443", 443).is_err());
        assert!(split_host_port("[::1", 443).is_err());
    }

    #[test]
    fn http_uri() {
        assert_eq!(
            parse_http_uri("http://Example.com/a?b=1"),
            Some(("example.com".into(), 80, "/a?b=1"))
        );
        assert_eq!(
            parse_http_uri("HTTP://example.com:8080"),
            Some(("example.com".into(), 8080, "/"))
        );
        assert_eq!(
            parse_http_uri("http://u:p@example.com/x"),
            Some(("example.com".into(), 80, "/x"))
        );
        assert_eq!(
            parse_http_uri("http://example.com?q"),
            Some(("example.com".into(), 80, "?q"))
        );
        assert_eq!(parse_http_uri("https://example.com/"), None);
        assert_eq!(parse_http_uri("/relative"), None);
    }

    #[test]
    fn head_rewrite() {
        let raw = b"GET http://a.com:8080/x HTTP/1.1\r\nHost: a.com:8080\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive, X-Foo\r\nX-Foo: 1\r\nRange: bytes=0-99\r\n\r\n";
        let mut headers = [httparse::EMPTY_HEADER; 16];
        let mut req = httparse::Request::new(&mut headers);
        req.parse(raw).unwrap();
        let out = String::from_utf8(rewrite_head("GET", "/x", &req, "a.com", 8080)).unwrap();
        assert_eq!(
            out,
            "GET /x HTTP/1.1\r\nHost: a.com:8080\r\nRange: bytes=0-99\r\nConnection: close\r\n\r\n"
        );

        let raw = b"GET http://a.com/ HTTP/1.0\r\n\r\n";
        let mut headers = [httparse::EMPTY_HEADER; 4];
        let mut req = httparse::Request::new(&mut headers);
        req.parse(raw).unwrap();
        let out = String::from_utf8(rewrite_head("GET", "/", &req, "a.com", 80)).unwrap();
        assert!(out.contains("Host: a.com\r\n"));
        // Paths like "?q" get a leading "/"
        let out = String::from_utf8(rewrite_head("GET", "?q", &req, "a.com", 80)).unwrap();
        assert!(out.starts_with("GET /?q HTTP/1.1\r\n"));
    }

    #[test]
    fn head_end() {
        assert_eq!(find_head_end(b"GET / HTTP/1.1\r\n\r\nbody"), Some(18));
        assert_eq!(find_head_end(b"GET / HTTP/1.1\r\n"), None);
    }
}
