//! Upstream connections: try the selected nodes first (primary → backups), and fall back to system DNS if all fail.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use tokio::net::TcpStream;

/// A connected upstream.
pub struct Connected {
    pub stream: TcpStream,
    pub addr: SocketAddr,
    /// Whether this is a selected node (otherwise an address from system DNS).
    pub preferred: bool,
}

/// Connects to `host:port`. Tries each IP in `preferred` in turn, then falls back to system DNS.
/// Each attempt is bounded by `timeout`. `on_fail` is called once for every preferred IP that fails.
pub async fn connect(
    host: &str,
    port: u16,
    preferred: &[IpAddr],
    timeout: Duration,
    on_fail: impl Fn(IpAddr),
) -> Result<Connected> {
    for &ip in preferred {
        let addr = SocketAddr::new(ip, port);
        // Selected nodes bypass TUN (if detected); the system-DNS fallback below goes the normal
        // way, since under TUN its answers are fake IPs only the proxy software can route
        match tcp_connect(addr, timeout, true).await {
            Ok(stream) => {
                return Ok(Connected {
                    stream,
                    addr,
                    preferred: true,
                });
            }
            Err(e) => {
                tracing::warn!(%host, %addr, "selected node unreachable, trying the next one: {e:#}");
                on_fail(ip);
            }
        }
    }

    let addrs: Vec<SocketAddr> =
        tokio::time::timeout(timeout, tokio::net::lookup_host((host, port)))
            .await
            .map_err(|_| anyhow!("timed out resolving {host}"))?
            .with_context(|| format!("failed to resolve {host}"))?
            .collect();
    let mut last_err = anyhow!("{host} resolved to no addresses");
    for addr in addrs {
        match tcp_connect(addr, timeout, false).await {
            Ok(stream) => {
                return Ok(Connected {
                    stream,
                    addr,
                    preferred: false,
                });
            }
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

async fn tcp_connect(addr: SocketAddr, timeout: Duration, bypass: bool) -> Result<TcpStream> {
    let connect = async {
        if bypass {
            crate::netenv::connect(addr).await
        } else {
            TcpStream::connect(addr).await
        }
    };
    let stream = tokio::time::timeout(timeout, connect)
        .await
        .map_err(|_| anyhow!("timed out connecting to {addr}"))?
        .with_context(|| format!("failed to connect to {addr}"))?;
    stream.set_nodelay(true).ok();
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn falls_back_when_preferred_fails() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { while listener.accept().await.is_ok() {} });

        // Preferred IP is reachable
        let failed = std::sync::Mutex::new(Vec::new());
        let c = connect(
            "localhost",
            port,
            &["127.0.0.1".parse().unwrap()],
            Duration::from_secs(2),
            |ip| failed.lock().unwrap().push(ip),
        )
        .await
        .unwrap();
        assert!(c.preferred);
        assert!(failed.lock().unwrap().is_empty());

        // Preferred IP unusable (127.0.0.2 is unreachable on macOS by default; on Linux it is reachable
        // but nothing listens on the port) → fall back to resolution
        let dead: IpAddr = "127.0.0.2".parse().unwrap();
        let c = connect(
            "127.0.0.1",
            port,
            &[dead],
            Duration::from_millis(500),
            |ip| failed.lock().unwrap().push(ip),
        )
        .await
        .unwrap();
        assert!(!c.preferred);
        assert_eq!(*failed.lock().unwrap(), [dead]);
        assert_eq!(c.addr.port(), port);
    }
}
