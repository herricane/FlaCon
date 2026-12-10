//! Local HTTP proxy: CONNECT tunnel pass-through plus absolute-URI forwarding for plain HTTP.
//!
//! Routing only, no decryption or tampering: bytes inside a CONNECT tunnel are relayed as-is; for plain
//! HTTP only the request line is rewritten (absolute URI → path) and hop-by-hop headers are removed.
//! Connections to accelerated domains go to the selected nodes; everything else resolves and connects normally.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::engine::Engine;
use crate::http1::{self, BodyLen, BufIo, Head};
use crate::net::is_public;
use crate::stats::{RATE_MIN_BYTES, RouteKind, Stats};
use crate::upstream;

/// Maximum size of the request head.
const MAX_HEAD: usize = 64 * 1024;
/// Timeout for reading the request head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
/// How long an idle client connection is kept open between requests (keep-alive).
const KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(120);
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
///
/// Connection tasks belong to this future: dropping or aborting it closes the listener and every
/// open connection, which is how a [`Session`](crate::session::Session) stops.
pub async fn serve(engine: Arc<Engine>, listener: TcpListener) -> Result<()> {
    let limit = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut conns = JoinSet::new();
    loop {
        // Reap finished connections so the set doesn't grow
        while conns.try_join_next().is_some() {}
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
        conns.spawn(async move {
            if let Err(e) = handle(&engine, stream, peer).await {
                tracing::debug!(%peer, "connection ended: {e:#}");
            }
            drop(permit);
        });
    }
}

async fn handle(engine: &Engine, client: TcpStream, peer: SocketAddr) -> Result<()> {
    let (r, w) = client.into_split();
    let mut c = Client {
        r: BufIo::new(r, BUF_SIZE, IDLE_TIMEOUT),
        w,
    };
    // Plain-HTTP upstream kept open across requests on this client connection (keep-alive)
    let mut up: Option<Upstream<'_>> = None;
    let mut counted = None; // connection counter guard, taken on the first proxied request
    let mut first = true;
    let result = loop {
        let wait = if first {
            HEAD_TIMEOUT
        } else {
            KEEPALIVE_TIMEOUT
        };
        let head = match tokio::time::timeout(wait, c.r.read_head(MAX_HEAD)).await {
            Ok(Ok(Head::Complete(h))) => h,
            Ok(Ok(Head::Eof)) => break Ok(()),
            Ok(Err(e)) => break Err(e),
            Err(_) if first => break Err(anyhow!("timed out reading the request head")),
            Err(_) => break Ok(()), // idle keep-alive connection
        };
        first = false;

        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut req = httparse::Request::new(&mut headers);
        if let Err(e) = req.parse(&head) {
            let msg = format!("malformed request: {e}\n");
            respond(&mut c.w, 400, "Bad Request", &msg).await;
            break Err(anyhow!("malformed request: {e}"));
        }
        let (Some(method), Some(target)) = (req.method, req.path) else {
            break Err(anyhow!("incomplete request"));
        };
        let connect = method.eq_ignore_ascii_case("CONNECT");

        if target.starts_with('/') && !connect {
            // Requests addressed to the proxy itself (status endpoint etc.) are not counted
            let client = c.reunite()?;
            break local(engine, client, peer, method, target).await;
        }
        counted.get_or_insert_with(|| engine.stats.connection());
        if connect {
            if let Some(u) = up.take() {
                u.finish(engine);
            }
            let (host, port) = match split_host_port(target, 443) {
                Ok(x) => x,
                Err(e) => break Err(e),
            };
            let leftover = c.r.take_buffered();
            let client = c.reunite()?;
            break tunnel(engine, client, peer, &host, port, &leftover).await;
        }
        match forward(engine, &mut c, &mut up, peer, &req).await {
            Ok(Next::KeepAlive) => {}
            Ok(Next::Close) => break Ok(()),
            Ok(Next::Upgrade) => match up.take() {
                Some(u) => break upgrade(engine, c, u).await,
                None => break Err(anyhow!("upgrade without an upstream")),
            },
            Err(e) => break Err(e),
        }
    };
    if let Some(u) = up.take() {
        u.finish(engine);
    }
    result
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
    let (group, preferred) = engine.route(host, port);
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
    finish(
        engine,
        host,
        group,
        node,
        first + p.up,
        p.down,
        p.down_active,
    );
    Ok(())
}

/// The client side of a proxied connection.
struct Client {
    r: BufIo<OwnedReadHalf>,
    w: OwnedWriteHalf,
}

impl Client {
    /// Turns the halves back into a stream. Buffered bytes are dropped; take them first if needed.
    fn reunite(self) -> Result<TcpStream> {
        Ok(self.r.into_inner().reunite(self.w)?)
    }
}

/// A plain-HTTP upstream connection, reused across requests to the same host:port.
struct Upstream<'e> {
    host: String,
    port: u16,
    group: Option<&'e str>,
    /// The selected node in use; None on fallback or direct.
    node: Option<IpAddr>,
    r: BufIo<OwnedReadHalf>,
    w: OwnedWriteHalf,
    up: u64,
    down: u64,
    /// Sum of the time spent receiving responses (for the real download rate).
    down_active: Duration,
}

impl<'e> Upstream<'e> {
    async fn open(engine: &'e Engine, host: &str, port: u16, peer: SocketAddr) -> Result<Self> {
        let (group, preferred) = engine.route(host, port);
        engine.saw_domain(host, group);
        let (stream, node) = open_upstream(engine, host, port, group, &preferred, peer).await?;
        let (r, w) = stream.into_split();
        Ok(Self {
            host: host.to_owned(),
            port,
            group,
            node,
            r: BufIo::new(r, BUF_SIZE, IDLE_TIMEOUT),
            w,
            up: 0,
            down: 0,
            down_active: Duration::ZERO,
        })
    }

    fn finish(self, engine: &Engine) {
        finish(
            engine,
            &self.host,
            self.group,
            self.node,
            self.up,
            self.down,
            self.down_active,
        );
    }
}

/// What the client connection does after a plain-HTTP exchange.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    KeepAlive,
    Close,
    /// The upstream switched protocols (101): relay raw bytes from now on.
    Upgrade,
}

/// Result of one request/response exchange.
struct Outcome {
    next: Next,
    keep_upstream: bool,
}

/// A failed exchange, with what had already happened.
struct Failure {
    err: anyhow::Error,
    /// Some bytes of the response were received from the upstream.
    got_response: bool,
    /// Some bytes were written to the client (so an error response can't be sent).
    wrote_client: bool,
}

/// Absolute-URI forwarding for plain HTTP, one request at a time. The upstream connection is kept
/// for the next request to the same host:port; a reused connection that turns out to have been
/// closed by the server is replaced once, if the request can be replayed (no body).
async fn forward<'e>(
    engine: &'e Engine,
    c: &mut Client,
    slot: &mut Option<Upstream<'e>>,
    peer: SocketAddr,
    req: &httparse::Request<'_, '_>,
) -> Result<Next> {
    let method = req.method.unwrap_or("GET");
    let target = req.path.unwrap_or("");
    let Some((host, port, path)) = parse_http_uri(target) else {
        respond(
            &mut c.w,
            400,
            "Bad Request",
            "only absolute http:// URIs are supported; use CONNECT for HTTPS\n",
        )
        .await;
        bail!("unsupported request target {target:?}");
    };
    let body = match http1::request_body(req.headers) {
        Ok(b) => b,
        Err(e) => {
            respond(&mut c.w, 400, "Bad Request", &format!("{e:#}\n")).await;
            return Err(e);
        }
    };
    let client_close = wants_close(req);
    let head = rewrite_head(method, path, req, &host, port, client_close);

    if slot
        .as_ref()
        .is_some_and(|u| u.host != host || u.port != port)
        && let Some(old) = slot.take()
    {
        old.finish(engine);
    }
    let mut reused = slot.is_some();
    loop {
        if slot.is_none() {
            match Upstream::open(engine, &host, port, peer).await {
                Ok(u) => *slot = Some(u),
                Err(e) => {
                    respond(&mut c.w, 502, "Bad Gateway", &format!("{e:#}\n")).await;
                    return Err(e);
                }
            }
        }
        let Some(u) = slot.as_mut() else {
            unreachable!("upstream was just opened");
        };
        match exchange(&engine.stats, c, u, method, &head, body, client_close).await {
            Ok(out) => {
                if !out.keep_upstream
                    && out.next != Next::Upgrade
                    && let Some(old) = slot.take()
                {
                    old.finish(engine);
                }
                return Ok(out.next);
            }
            Err(f) => {
                if let Some(old) = slot.take() {
                    old.finish(engine);
                }
                if reused && !f.got_response && body == BodyLen::None {
                    tracing::debug!(%host, "kept-alive upstream was closed, reconnecting: {:#}", f.err);
                    reused = false;
                    continue;
                }
                if !f.wrote_client {
                    respond(&mut c.w, 502, "Bad Gateway", &format!("{:#}\n", f.err)).await;
                }
                return Err(f.err);
            }
        }
    }
}

/// Sends one request (head + body) upstream and relays the response back to the client.
async fn exchange(
    stats: &Stats,
    c: &mut Client,
    u: &mut Upstream<'_>,
    method: &str,
    head: &[u8],
    body: BodyLen,
    client_close: bool,
) -> std::result::Result<Outcome, Failure> {
    let got_response = AtomicBool::new(false);
    let wrote_client = AtomicBool::new(false);
    let fail = |err: anyhow::Error| Failure {
        err,
        got_response: got_response.load(Relaxed),
        wrote_client: wrote_client.load(Relaxed),
    };
    let Client { r: cr, w: cw } = c;
    let Upstream {
        r: ur,
        w: uw,
        up: up_bytes,
        down: down_bytes,
        down_active,
        ..
    } = u;

    let up_count = AtomicU64::new(0);
    let count_up = |n: usize| {
        up_count.fetch_add(n as u64, Relaxed);
        stats.add_up(n as u64);
    };
    let send = async {
        uw.write_all(head)
            .await
            .context("failed to send the request upstream")?;
        count_up(head.len());
        cr.copy_body(uw, body, count_up).await
    };
    let down_count = AtomicU64::new(0);
    let count_down = |n: usize| {
        down_count.fetch_add(n as u64, Relaxed);
        stats.add_down(n as u64);
    };
    // Reads the final response head, relaying interim (1xx) responses to the client
    let recv = async {
        loop {
            let head = match ur.read_head(MAX_HEAD).await? {
                Head::Complete(h) => h,
                Head::Eof => bail!("upstream closed the connection without a response"),
            };
            got_response.store(true, Relaxed);
            let code = {
                let mut headers = [httparse::EMPTY_HEADER; 128];
                let mut resp = httparse::Response::new(&mut headers);
                resp.parse(&head).context("malformed upstream response")?;
                resp.code.context("incomplete upstream response")?
            };
            if (100..200).contains(&code) && code != 101 {
                cw.write_all(&head)
                    .await
                    .context("failed to write to client")?;
                wrote_client.store(true, Relaxed);
                count_down(head.len());
                continue;
            }
            return Ok::<_, anyhow::Error>(head);
        }
    };
    let (_, resp_head) = tokio::try_join!(send, recv).map_err(fail)?;
    let started = Instant::now();

    let mut headers = [httparse::EMPTY_HEADER; 128];
    let mut resp = httparse::Response::new(&mut headers);
    resp.parse(&resp_head)
        .map_err(|e| fail(anyhow!("malformed upstream response: {e}")))?;
    let code = resp.code.unwrap_or(0);
    let outcome = if code == 101 {
        cw.write_all(&resp_head)
            .await
            .map_err(|e| fail(anyhow!("failed to write to client: {e}")))?;
        wrote_client.store(true, Relaxed);
        count_down(resp_head.len());
        Outcome {
            next: Next::Upgrade,
            keep_upstream: true,
        }
    } else {
        let framing = http1::response_body(method, code, resp.headers).map_err(fail)?;
        let server_close = framing == BodyLen::UntilClose
            || http1::has_token(resp.headers, "connection", "close")
            || (resp.version == Some(0)
                && !http1::has_token(resp.headers, "connection", "keep-alive"));
        let keep_client = !client_close && framing != BodyLen::UntilClose;
        let out_head =
            rewrite_response_head(code, resp.reason.unwrap_or(""), resp.headers, keep_client);
        cw.write_all(&out_head)
            .await
            .map_err(|e| fail(anyhow!("failed to write to client: {e}")))?;
        wrote_client.store(true, Relaxed);
        count_down(out_head.len());
        ur.copy_body(cw, framing, count_down).await.map_err(fail)?;
        Outcome {
            next: if keep_client {
                Next::KeepAlive
            } else {
                Next::Close
            },
            keep_upstream: !server_close && !client_close,
        }
    };
    *up_bytes += up_count.load(Relaxed);
    *down_bytes += down_count.load(Relaxed);
    *down_active += started.elapsed();
    Ok(outcome)
}

/// After a 101 response: relay raw bytes in both directions until either side closes.
async fn upgrade(engine: &Engine, mut c: Client, mut u: Upstream<'_>) -> Result<()> {
    let to_up = c.r.take_buffered();
    let to_client = u.r.take_buffered();
    let Upstream {
        host,
        group,
        node,
        r,
        w,
        up,
        down,
        down_active,
        ..
    } = u;
    let mut client = c.reunite()?;
    let mut upstream = r.into_inner().reunite(w)?;
    if !to_client.is_empty() {
        client.write_all(&to_client).await?;
        engine.stats.add_down(to_client.len() as u64);
    }
    if !to_up.is_empty() {
        upstream.write_all(&to_up).await?;
        engine.stats.add_up(to_up.len() as u64);
    }
    let p = pump(client, upstream, &engine.stats).await;
    finish(
        engine,
        &host,
        group,
        node,
        up + p.up + to_up.len() as u64,
        down + p.down + to_client.len() as u64,
        down_active + p.down_active,
    );
    Ok(())
}

/// Whether the client asked to close the connection after this request.
fn wants_close(req: &httparse::Request<'_, '_>) -> bool {
    let h = &*req.headers;
    if http1::has_token(h, "connection", "close")
        || http1::has_token(h, "proxy-connection", "close")
    {
        return true;
    }
    // HTTP/1.0 closes by default unless keep-alive is requested
    req.version == Some(0)
        && !http1::has_token(h, "connection", "keep-alive")
        && !http1::has_token(h, "proxy-connection", "keep-alive")
}

/// Connection finished: record per-domain and per-node stats.
fn finish(
    engine: &Engine,
    host: &str,
    group: Option<&str>,
    node: Option<IpAddr>,
    up: u64,
    down: u64,
    down_active: Duration,
) {
    engine.stats.record_domain(host, group, up, down);
    if let (Some(g), Some(ip)) = (group, node) {
        engine.stats.node_transfer(ip, g, down, down_active);
    }
    // One line per sizeable download, so the log shows which node served it and how fast. Only
    // the host name is logged, never the path.
    if down >= RATE_MIN_BYTES {
        const MB: f64 = 1024.0 * 1024.0;
        let secs = down_active.as_secs_f64();
        let rate = if secs > 0.0 { down as f64 / secs } else { 0.0 };
        tracing::info!(
            %host,
            group = group.unwrap_or("-"),
            node = %node.map_or_else(|| "-".to_owned(), |ip| ip.to_string()),
            size = format_args!("{:.1} MB", down as f64 / MB),
            rate = format_args!("{:.1} MB/s", rate / MB),
            "download finished"
        );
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
/// missing, and `Connection: close` when the client is closing (otherwise HTTP/1.1 keep-alive).
/// A protocol upgrade request (e.g. WebSocket) keeps its `Upgrade` header.
fn rewrite_head(
    method: &str,
    path: &str,
    req: &httparse::Request<'_, '_>,
    host: &str,
    port: u16,
    close: bool,
) -> Vec<u8> {
    let upgrade = http1::has_token(req.headers, "connection", "upgrade");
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
        let keep_upgrade = upgrade && name == "upgrade";
        if !keep_upgrade && (HOP_BY_HOP.contains(&name.as_str()) || listed.contains(&name)) {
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
    if upgrade {
        out.extend_from_slice(b"Connection: Upgrade\r\n");
    } else if close {
        out.extend_from_slice(b"Connection: close\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out
}

/// Rewrites a response head for the client: HTTP/1.1 status line, hop-by-hop headers removed
/// (body framing headers are kept, the body is relayed verbatim), and an explicit Connection header.
fn rewrite_response_head(
    code: u16,
    reason: &str,
    headers: &[httparse::Header<'_>],
    keep_alive: bool,
) -> Vec<u8> {
    let listed: Vec<String> = headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("connection"))
        .flat_map(|h| {
            String::from_utf8_lossy(h.value)
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = format!("HTTP/1.1 {code} {reason}\r\n").into_bytes();
    for h in headers {
        let name = h.name.to_ascii_lowercase();
        if HOP_BY_HOP.contains(&name.as_str()) || listed.contains(&name) {
            continue;
        }
        out.extend_from_slice(h.name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(h.value);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(if keep_alive {
        b"Connection: keep-alive\r\n\r\n".as_slice()
    } else {
        b"Connection: close\r\n\r\n".as_slice()
    });
    out
}

/// Sends a simple text response. Write errors are ignored (the client may be gone).
async fn respond<W: AsyncWrite + Unpin>(client: &mut W, code: u16, reason: &str, body: &str) {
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
        let out = String::from_utf8(rewrite_head("GET", "/x", &req, "a.com", 8080, false)).unwrap();
        assert_eq!(
            out,
            "GET /x HTTP/1.1\r\nHost: a.com:8080\r\nRange: bytes=0-99\r\n\r\n"
        );
        let out = String::from_utf8(rewrite_head("GET", "/x", &req, "a.com", 8080, true)).unwrap();
        assert!(out.ends_with("Range: bytes=0-99\r\nConnection: close\r\n\r\n"));

        let raw = b"GET http://a.com/ HTTP/1.0\r\n\r\n";
        let mut headers = [httparse::EMPTY_HEADER; 4];
        let mut req = httparse::Request::new(&mut headers);
        req.parse(raw).unwrap();
        let out = String::from_utf8(rewrite_head("GET", "/", &req, "a.com", 80, true)).unwrap();
        assert!(out.contains("Host: a.com\r\n"));
        // Paths like "?q" get a leading "/"
        let out = String::from_utf8(rewrite_head("GET", "?q", &req, "a.com", 80, true)).unwrap();
        assert!(out.starts_with("GET /?q HTTP/1.1\r\n"));
    }

    #[test]
    fn response_head_rewrite() {
        let raw = b"HTTP/1.0 200 OK\r\nContent-Length: 3\r\nConnection: keep-alive, X-Hop\r\nX-Hop: 1\r\nKeep-Alive: timeout=5\r\n\r\n";
        let mut headers = [httparse::EMPTY_HEADER; 8];
        let mut resp = httparse::Response::new(&mut headers);
        resp.parse(raw).unwrap();
        let out = String::from_utf8(rewrite_response_head(200, "OK", resp.headers, true)).unwrap();
        assert_eq!(
            out,
            "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: keep-alive\r\n\r\n"
        );
    }

    #[test]
    fn upgrade_request_keeps_upgrade_header() {
        let raw = b"GET http://a.com/ws HTTP/1.1\r\nHost: a.com\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
        let mut headers = [httparse::EMPTY_HEADER; 8];
        let mut req = httparse::Request::new(&mut headers);
        req.parse(raw).unwrap();
        let out = String::from_utf8(rewrite_head("GET", "/ws", &req, "a.com", 80, false)).unwrap();
        assert!(out.contains("Upgrade: websocket\r\n"), "{out}");
        assert!(out.ends_with("Connection: Upgrade\r\n\r\n"), "{out}");
    }
}
