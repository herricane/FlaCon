//! 上游连接：优先连优选节点（主 → 备），全部失败时回退系统解析。

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use tokio::net::TcpStream;

/// 连接结果。
pub struct Connected {
    pub stream: TcpStream,
    pub addr: SocketAddr,
    /// 是否连到了优选节点（否则是系统解析的结果）。
    pub preferred: bool,
}

/// 连接 `host:port`。依次尝试 `preferred` 中的 IP，都失败再用系统解析。
/// 每次尝试都受 `timeout` 限制。每个连不上的优选 IP 都会调用一次 `on_fail`。
pub async fn connect(
    host: &str,
    port: u16,
    preferred: &[IpAddr],
    timeout: Duration,
    on_fail: impl Fn(IpAddr),
) -> Result<Connected> {
    for &ip in preferred {
        let addr = SocketAddr::new(ip, port);
        match tcp_connect(addr, timeout).await {
            Ok(stream) => {
                return Ok(Connected {
                    stream,
                    addr,
                    preferred: true,
                });
            }
            Err(e) => {
                tracing::warn!(%host, %addr, "优选节点连接失败，尝试下一个：{e:#}");
                on_fail(ip);
            }
        }
    }

    let addrs: Vec<SocketAddr> =
        tokio::time::timeout(timeout, tokio::net::lookup_host((host, port)))
            .await
            .map_err(|_| anyhow!("解析 {host} 超时"))?
            .with_context(|| format!("解析 {host} 失败"))?
            .collect();
    let mut last_err = anyhow!("{host} 没有解析结果");
    for addr in addrs {
        match tcp_connect(addr, timeout).await {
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

async fn tcp_connect(addr: SocketAddr, timeout: Duration) -> Result<TcpStream> {
    let stream = tokio::time::timeout(timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| anyhow!("连接 {addr} 超时"))?
        .with_context(|| format!("连接 {addr} 失败"))?;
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

        // 优选 IP 可用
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

        // 优选 IP 不可用（127.0.0.2 在 macOS 上默认不可达，Linux 上可达但端口无人监听）→ 回退解析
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
