//! End-to-end proxy tests: fake local upstreams plus the real proxy.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use flacon_core::config::Config;
use flacon_core::engine::Engine;
use flacon_core::http1::{self, BodyLen, BufIo, Head};
use flacon_core::proxy;
use flacon_core::selector::Selection;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Starts an upstream that writes back the first chunk it receives prefixed with "ECHO:", then keeps echoing.
async fn echo_upstream() -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut first = true;
                loop {
                    let n = match s.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    if first {
                        s.write_all(b"ECHO:").await.unwrap();
                        first = false;
                    }
                    s.write_all(&buf[..n]).await.unwrap();
                }
            });
        }
    });
    addr
}

struct Setup {
    engine: Arc<Engine>,
    proxy: SocketAddr,
    _dir: TempDir,
}

struct TempDir(std::path::PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn setup(name: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("flacon-proxy-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("platforms.toml"),
        "[[platforms]]\nid = \"t\"\nname = \"T\"\n[[platforms.groups]]\nid = \"g\"\ndomains = [\"accel.invalid\", \"*.wild.invalid\", \"localhost\"]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("flacon.toml"),
        "listen = \"127.0.0.1:1\"\nplatforms = [\"t\"]\ncatalog = \"platforms.toml\"\ndomain_log = \"domains.log\"\n",
    )
    .unwrap();
    let config = Config::load(&dir.join("flacon.toml"), true).unwrap();
    let engine = Engine::new(config).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = listener.local_addr().unwrap();
    tokio::spawn(proxy::serve(engine.clone(), listener));
    Setup {
        engine,
        proxy,
        _dir: TempDir(dir),
    }
}

async fn read_until(s: &mut TcpStream, needle: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    tokio::time::timeout(Duration::from_secs(10), async {
        while !out.windows(needle.len()).any(|w| w == needle) {
            let n = s.read(&mut buf).await.unwrap();
            assert!(
                n > 0,
                "connection closed early, received so far: {:?}",
                String::from_utf8_lossy(&out)
            );
            out.extend_from_slice(&buf[..n]);
        }
    })
    .await
    .expect("timed out waiting for the response");
    out
}

async fn read_to_end(s: &mut TcpStream) -> String {
    let mut out = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8(out).unwrap()
}

#[tokio::test]
async fn connect_tunnel_uses_selected_ip() {
    let up = echo_upstream().await;
    let s = setup("accel").await;
    s.engine.set_selection(
        "g",
        Selection {
            primary: up.ip(),
            backups: vec![],
            score: 1.0,
        },
    );

    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    // Tunnel data right after the request head (clients may do this) must be relayed too
    let req = format!(
        "CONNECT x.wild.invalid:{} HTTP/1.1\r\nHost: x.wild.invalid\r\n\r\nhello",
        up.port()
    );
    c.write_all(req.as_bytes()).await.unwrap();
    let got = read_until(&mut c, b"ECHO:hello").await;
    assert!(got.starts_with(b"HTTP/1.1 200 "));
    c.write_all(b" world").await.unwrap();
    read_until(&mut c, b" world").await;
    drop(c);

    // Per-domain stats land when the tunnel closes; give a slow CI runner time for that
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let st = loop {
        let st = s.engine.status();
        if st.domains.first().is_some_and(|d| d.bytes_up == 11)
            || tokio::time::Instant::now() > deadline
        {
            break st;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(st.counters.connections_accelerated, 1);
    assert_eq!(st.counters.connections_fallback, 0);
    assert_eq!(st.domains[0].domain, "x.wild.invalid");
    assert_eq!(st.domains[0].group.as_deref(), Some("g"));
    assert_eq!(st.domains[0].bytes_up, 11);

    let log = std::fs::read_to_string(s.engine.domain_log().unwrap().path()).unwrap();
    assert!(log.contains("\tx.wild.invalid\tg\n"), "{log}");
}

#[tokio::test]
async fn unmatched_domain_goes_direct() {
    let up = echo_upstream().await;
    let s = setup("direct").await;
    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\n\r\n", up.port()).as_bytes())
        .await
        .unwrap();
    read_until(&mut c, b"\r\n\r\n").await;
    c.write_all(b"ping").await.unwrap();
    read_until(&mut c, b"ECHO:ping").await;
    let st = s.engine.status();
    assert_eq!(st.counters.connections_accelerated, 0);
    assert_eq!(st.counters.connections_fallback, 0);
}

#[tokio::test]
async fn unreachable_accelerated_domain_returns_502() {
    // Proxy software in fake-IP mode answers every lookup, even for .invalid
    if tokio::net::lookup_host("accel.invalid:443").await.is_ok() {
        eprintln!("skipped: system DNS resolves accel.invalid (fake-IP proxy software?)");
        return;
    }
    let s = setup("502").await;
    // No selection, so fall back to system DNS; .invalid never resolves
    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(b"CONNECT accel.invalid:443 HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    let resp = read_to_end(&mut c).await;
    assert!(resp.starts_with("HTTP/1.1 502 "), "{resp}");
    assert_eq!(s.engine.status().counters.connections_failed, 1);
}

/// How the fake HTTP upstream frames and ends its responses.
#[derive(Clone, Copy)]
struct UpstreamMode {
    chunked: bool,
    /// Close the connection after each response without announcing it (a stale keep-alive connection).
    close_after: bool,
}

/// An HTTP/1.1 upstream that answers every request with a body echoing the request head and body.
/// Returns its address and the number of connections it accepted.
async fn http_upstream(mode: UpstreamMode) -> (SocketAddr, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let conns = Arc::new(AtomicUsize::new(0));
    let counter = conns.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            counter.fetch_add(1, SeqCst);
            tokio::spawn(async move {
                let (r, mut w) = s.into_split();
                let mut r = BufIo::new(r, 4096, Duration::from_secs(10));
                while let Ok(Head::Complete(head)) = r.read_head(65536).await {
                    let mut headers = [httparse::EMPTY_HEADER; 32];
                    let mut req = httparse::Request::new(&mut headers);
                    req.parse(&head).unwrap();
                    let mut body = Vec::new();
                    let framing = http1::request_body(req.headers).unwrap();
                    r.copy_body(&mut body, framing, |_| {}).await.unwrap();
                    let mut echo = head.clone();
                    echo.extend_from_slice(&body);
                    let resp = if mode.chunked {
                        let mut out =
                            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
                        for part in echo.chunks(10) {
                            out.extend_from_slice(format!("{:x}\r\n", part.len()).as_bytes());
                            out.extend_from_slice(part);
                            out.extend_from_slice(b"\r\n");
                        }
                        out.extend_from_slice(b"0\r\n\r\n");
                        out
                    } else {
                        let mut out = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nKeep-Alive: timeout=5\r\n\r\n",
                            echo.len()
                        )
                        .into_bytes();
                        out.extend_from_slice(&echo);
                        out
                    };
                    w.write_all(&resp).await.unwrap();
                    if mode.close_after {
                        break;
                    }
                }
            });
        }
    });
    (addr, conns)
}

/// Reads one HTTP response from `r`; returns (head, decoded body).
async fn read_response(r: &mut BufIo<tokio::net::tcp::OwnedReadHalf>) -> (String, String) {
    let Head::Complete(head) = tokio::time::timeout(Duration::from_secs(10), r.read_head(65536))
        .await
        .expect("timed out waiting for the response")
        .unwrap()
    else {
        panic!("proxy closed the connection");
    };
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut resp = httparse::Response::new(&mut headers);
    resp.parse(&head).unwrap();
    let framing = http1::response_body("GET", resp.code.unwrap(), resp.headers).unwrap();
    let mut raw = Vec::new();
    r.copy_body(&mut raw, framing, |_| {}).await.unwrap();
    let body = if framing == BodyLen::Chunked {
        // Decode the chunked body
        let mut out = Vec::new();
        let mut rest = &raw[..];
        loop {
            let line_end = rest.windows(2).position(|w| w == b"\r\n").unwrap();
            let size =
                usize::from_str_radix(std::str::from_utf8(&rest[..line_end]).unwrap(), 16).unwrap();
            rest = &rest[line_end + 2..];
            if size == 0 {
                break;
            }
            out.extend_from_slice(&rest[..size]);
            rest = &rest[size + 2..];
        }
        out
    } else {
        raw
    };
    (
        String::from_utf8(head).unwrap(),
        String::from_utf8(body).unwrap(),
    )
}

async fn http_setup(name: &str, mode: UpstreamMode) -> (Setup, SocketAddr, Arc<AtomicUsize>) {
    let (up, conns) = http_upstream(mode).await;
    let s = setup(name).await;
    s.engine.set_selection(
        "g",
        Selection {
            primary: up.ip(),
            backups: vec![],
            score: 1.0,
        },
    );
    (s, up, conns)
}

#[tokio::test]
async fn plain_http_is_rewritten_and_kept_alive() {
    let mode = UpstreamMode {
        chunked: false,
        close_after: false,
    };
    let (s, up, conns) = http_setup("http-keepalive", mode).await;
    let port = up.port();
    let (r, mut w) = TcpStream::connect(s.proxy).await.unwrap().into_split();
    let mut r = BufIo::new(r, 4096, Duration::from_secs(10));

    for path in ["/file?x=1", "/second"] {
        let req = format!(
            "GET http://accel.invalid:{port}{path} HTTP/1.1\r\nHost: accel.invalid:{port}\r\nProxy-Connection: keep-alive\r\nRange: bytes=0-9\r\n\r\n"
        );
        w.write_all(req.as_bytes()).await.unwrap();
        let (head, body) = read_response(&mut r).await;
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert!(head.contains("Connection: keep-alive\r\n"), "{head}");
        assert!(
            !head.contains("Keep-Alive: timeout"),
            "hop-by-hop header leaked: {head}"
        );
        assert_eq!(
            body,
            format!(
                "GET {path} HTTP/1.1\r\nHost: accel.invalid:{port}\r\nRange: bytes=0-9\r\n\r\n"
            )
        );
    }
    // Both requests went over one upstream connection, counted once as accelerated
    assert_eq!(conns.load(SeqCst), 1);
    assert_eq!(s.engine.status().counters.connections_accelerated, 1);

    // A request with Connection: close gets the same treatment and the proxy closes afterwards
    let req = format!(
        "POST http://accel.invalid:{port}/upload HTTP/1.1\r\nHost: accel.invalid:{port}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
    );
    w.write_all(req.as_bytes()).await.unwrap();
    let (head, body) = read_response(&mut r).await;
    assert!(head.contains("Connection: close\r\n"), "{head}");
    assert!(body.starts_with("POST /upload HTTP/1.1\r\n"), "{body}");
    assert!(body.ends_with("Connection: close\r\n\r\nhello"), "{body}");
    assert!(matches!(r.read_head(65536).await.unwrap(), Head::Eof));
}

#[tokio::test]
async fn chunked_responses_and_stale_upstream_connections() {
    let mode = UpstreamMode {
        chunked: true,
        close_after: true,
    };
    let (s, up, conns) = http_setup("http-stale", mode).await;
    let port = up.port();
    let (r, mut w) = TcpStream::connect(s.proxy).await.unwrap().into_split();
    let mut r = BufIo::new(r, 4096, Duration::from_secs(10));
    for path in ["/a", "/b", "/c"] {
        let req = format!(
            "GET http://accel.invalid:{port}{path} HTTP/1.1\r\nHost: accel.invalid:{port}\r\n\r\n"
        );
        w.write_all(req.as_bytes()).await.unwrap();
        // Give the upstream time to close its side, so the proxy sees a stale connection
        let (head, body) = read_response(&mut r).await;
        assert!(head.contains("Transfer-Encoding: chunked\r\n"), "{head}");
        assert!(
            body.starts_with(&format!("GET {path} HTTP/1.1\r\n")),
            "{body}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The upstream closed after every response, so each request needed a new connection
    assert_eq!(conns.load(SeqCst), 3);
    assert_eq!(s.engine.status().counters.connections_failed, 0);
}

#[tokio::test]
async fn status_endpoint_and_info_page() {
    let s = setup("status").await;
    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(format!("GET {} HTTP/1.1\r\nHost: x\r\n\r\n", proxy::STATUS_PATH).as_bytes())
        .await
        .unwrap();
    let resp = read_to_end(&mut c).await;
    let body = resp.split_once("\r\n\r\n").unwrap().1;
    let st: flacon_core::engine::Status = serde_json::from_str(body).unwrap();
    assert_eq!(st.groups.len(), 1);
    assert_eq!(st.groups[0].id, "g");
    assert!(st.groups[0].primary.is_none());

    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
    assert!(read_to_end(&mut c).await.contains("proxy is running"));

    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(b"garbage\r\n\r\n").await.unwrap();
    assert!(read_to_end(&mut c).await.starts_with("HTTP/1.1 400 "));
}

#[tokio::test]
async fn status_requests_are_not_counted() {
    let s = setup("nocount").await;
    for _ in 0..3 {
        let mut c = TcpStream::connect(s.proxy).await.unwrap();
        c.write_all(format!("GET {} HTTP/1.1\r\n\r\n", proxy::STATUS_PATH).as_bytes())
            .await
            .unwrap();
        read_to_end(&mut c).await;
    }
    let c = s.engine.status().counters;
    assert_eq!((c.connections_total, c.connections_active), (0, 0));
}

/// An unreachable preferred IP: the fake upstream only listens on 127.0.0.1, so the same port on
/// [::1] is refused immediately.
/// (Not 127.0.0.2: it is unreachable on macOS and the connection hangs until the timeout.)
const DEAD: &str = "::1";

#[tokio::test]
async fn dead_primary_fails_over_to_backup_immediately() {
    let up = echo_upstream().await;
    let s = setup("failover").await;
    let dead: std::net::IpAddr = DEAD.parse().unwrap();
    s.engine.set_selection(
        "g",
        Selection {
            primary: dead,
            backups: vec![up.ip()],
            score: 1.0,
        },
    );

    // First connection: the primary is unreachable → the same request moves to the backup and succeeds
    for round in 0..2 {
        let mut c = TcpStream::connect(s.proxy).await.unwrap();
        c.write_all(format!("CONNECT accel.invalid:{} HTTP/1.1\r\n\r\nhi", up.port()).as_bytes())
            .await
            .unwrap();
        let got = read_until(&mut c, b"ECHO:hi").await;
        assert!(got.starts_with(b"HTTP/1.1 200 "), "round {round}");
    }

    let st = s.engine.status();
    let g = &st.groups[0];
    // The backup has been promoted; the failed node is last and in cooldown
    assert_eq!(g.primary, Some(up.ip()));
    assert_eq!(g.backups, [dead]);
    assert_eq!(g.cooling, [dead]);
    assert_eq!(g.switches, 1);
    assert_eq!(st.counters.failovers, 1);
    assert_eq!(st.counters.connections_accelerated, 2);
    // The second connection goes straight to the new primary without trying the failed node
    let dead_node = st.nodes.iter().find(|n| n.ip == dead).unwrap();
    assert_eq!(dead_node.failures, 1);
}

#[tokio::test]
async fn all_preferred_dead_falls_back_to_system_dns() {
    let up = echo_upstream().await;
    let s = setup("degrade").await;
    s.engine.set_selection(
        "g",
        Selection {
            primary: DEAD.parse().unwrap(),
            backups: vec![],
            score: 1.0,
        },
    );
    // localhost is in group g: all selected nodes unusable → fall back to system DNS → 127.0.0.1
    let mut c = TcpStream::connect(s.proxy).await.unwrap();
    c.write_all(format!("CONNECT localhost:{} HTTP/1.1\r\n\r\nyo", up.port()).as_bytes())
        .await
        .unwrap();
    read_until(&mut c, b"ECHO:yo").await;

    let st = s.engine.status();
    assert_eq!(st.counters.connections_fallback, 1);
    assert_eq!(st.counters.connections_accelerated, 0);
    // During cooldown the route has no selected IPs, so it goes straight to system DNS
    let (group, ips) = s.engine.route("localhost", 443);
    assert_eq!(group, Some("g"));
    assert!(ips.is_empty());
    // Group g is probed over HTTPS, so plain HTTP on port 80 is not accelerated
    assert_eq!(s.engine.route("localhost", 80).0, None);
}
