//! 测速：对候选 IP 做 TCP 建连 + TLS 握手（或明文 HTTP HEAD），记录耗时与失败。

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_rustls::TlsConnector;

use crate::catalog::Group;
use crate::config::ProbeConfig;
use crate::tls;

/// 一个加速组的测速目标。
#[derive(Clone)]
pub struct Target {
    pub group: String,
    /// SNI / Host。
    pub host: String,
    pub port: u16,
    /// Some：做 TLS 握手并校验证书；None：明文 HTTP，发 HEAD 请求。
    pub tls: Option<Arc<ClientConfig>>,
}

impl Target {
    pub fn for_group(group: &Group) -> Result<Self> {
        use crate::catalog::Scheme;
        let tls = match group.scheme {
            Scheme::Https => Some(tls::client_config(group.tls_ca.as_deref())?),
            Scheme::Http => None,
        };
        Ok(Self {
            group: group.id.clone(),
            host: group.probe_host.clone(),
            port: group.port(),
            tls,
        })
    }
}

/// 一次成功探测的耗时。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// TCP 建连耗时。
    pub connect: Duration,
    /// TLS 握手耗时；明文 HTTP 时为收到响应首行的耗时。
    pub handshake: Duration,
}

impl Sample {
    pub fn total(&self) -> Duration {
        self.connect + self.handshake
    }
}

/// 一个 IP 的多轮探测结果。
#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub ip: IpAddr,
    pub samples: Vec<Sample>,
    pub failures: u32,
    pub last_error: Option<String>,
}

impl ProbeResult {
    pub fn new(ip: IpAddr) -> Self {
        Self {
            ip,
            samples: Vec::new(),
            failures: 0,
            last_error: None,
        }
    }

    pub fn attempts(&self) -> u32 {
        self.samples.len() as u32 + self.failures
    }

    /// 失败率（0.0 ~ 1.0）；没有探测过时为 1.0。
    pub fn loss(&self) -> f64 {
        match self.attempts() {
            0 => 1.0,
            n => f64::from(self.failures) / f64::from(n),
        }
    }

    /// 某项耗时的中位数；没有成功样本时为 None。
    pub fn median_by(&self, f: impl Fn(&Sample) -> Duration) -> Option<Duration> {
        let mut v: Vec<_> = self.samples.iter().map(f).collect();
        if v.is_empty() {
            return None;
        }
        v.sort_unstable();
        let mid = v.len() / 2;
        Some(if v.len() % 2 == 1 {
            v[mid]
        } else {
            (v[mid - 1] + v[mid]) / 2
        })
    }

    /// 主要延迟指标：建连 + 握手总耗时的中位数。
    pub fn latency(&self) -> Option<Duration> {
        self.median_by(Sample::total)
    }
}

/// 对单个 IP 探测一次，整个过程受 `timeout` 限制。
pub async fn probe_once(target: &Target, ip: IpAddr, timeout: Duration) -> Result<Sample> {
    tokio::time::timeout(timeout, probe_inner(target, ip))
        .await
        .map_err(|_| anyhow!("超时（{} ms）", timeout.as_millis()))?
}

async fn probe_inner(target: &Target, ip: IpAddr) -> Result<Sample> {
    let addr = SocketAddr::new(ip, target.port);
    let start = Instant::now();
    let mut tcp = TcpStream::connect(addr).await.context("TCP 连接失败")?;
    let connect = start.elapsed();
    tcp.set_nodelay(true).ok();

    let start = Instant::now();
    match &target.tls {
        Some(config) => {
            let name = ServerName::try_from(target.host.clone())
                .with_context(|| format!("无效的 SNI {:?}", target.host))?;
            TlsConnector::from(config.clone())
                .connect(name, tcp)
                .await
                .context("TLS 握手失败")?;
        }
        None => {
            let req = format!(
                "HEAD / HTTP/1.1\r\nHost: {}\r\nUser-Agent: flacon/{}\r\nConnection: close\r\n\r\n",
                target.host,
                crate::VERSION
            );
            tcp.write_all(req.as_bytes())
                .await
                .context("发送 HEAD 失败")?;
            let mut buf = [0u8; 16];
            let mut got = 0;
            while got < 5 {
                let n = tcp.read(&mut buf[got..]).await.context("读取响应失败")?;
                if n == 0 {
                    bail!("连接被关闭，未收到 HTTP 响应");
                }
                got += n;
            }
            if !buf.starts_with(b"HTTP/") {
                bail!("响应不是 HTTP");
            }
        }
    }
    Ok(Sample {
        connect,
        handshake: start.elapsed(),
    })
}

/// 对一组 IP 各探测 `rounds` 轮，并发数受 `concurrency` 限制。返回顺序与输入一致。
pub async fn probe_ips(target: &Target, ips: &[IpAddr], cfg: &ProbeConfig) -> Vec<ProbeResult> {
    let timeout = Duration::from_millis(cfg.timeout_ms);
    let sem = Arc::new(Semaphore::new(cfg.concurrency));
    let target = Arc::new(target.clone());
    let mut set = JoinSet::new();
    for (idx, &ip) in ips.iter().enumerate() {
        let (sem, target, rounds) = (sem.clone(), target.clone(), cfg.rounds);
        set.spawn(async move {
            let mut res = ProbeResult::new(ip);
            for _ in 0..rounds {
                // 信号量不会被关闭，acquire 不会失败
                let Ok(_permit) = sem.acquire().await else {
                    break;
                };
                match probe_once(&target, ip, timeout).await {
                    Ok(s) => res.samples.push(s),
                    Err(e) => {
                        res.failures += 1;
                        res.last_error = Some(format!("{e:#}"));
                    }
                }
            }
            tracing::trace!(group = %target.group, %ip, ok = res.samples.len(), fail = res.failures, "探测完成");
            (idx, res)
        });
    }
    let mut out: Vec<Option<ProbeResult>> = vec![None; ips.len()];
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((idx, res)) => out[idx] = Some(res),
            Err(e) => tracing::error!("探测任务异常退出：{e}"),
        }
    }
    out.into_iter()
        .zip(ips)
        .map(|(r, &ip)| {
            r.unwrap_or_else(|| ProbeResult {
                failures: 1,
                last_error: Some("探测任务异常退出".into()),
                ..ProbeResult::new(ip)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn stats() {
        let mut r = ProbeResult::new("1.2.3.4".parse().unwrap());
        assert_eq!(r.loss(), 1.0);
        assert_eq!(r.latency(), None);
        for (c, h) in [(10, 20), (30, 40), (5, 5)] {
            r.samples.push(Sample {
                connect: ms(c),
                handshake: ms(h),
            });
        }
        r.failures = 1;
        assert_eq!(r.attempts(), 4);
        assert_eq!(r.loss(), 0.25);
        assert_eq!(r.latency(), Some(ms(30)));
        r.samples.pop();
        assert_eq!(r.latency(), Some(ms(50)));
        assert_eq!(r.median_by(|s| s.connect), Some(ms(20)));
    }

    fn http_target(port: u16) -> Target {
        Target {
            group: "g".into(),
            host: "example.test".into(),
            port,
            tls: None,
        }
    }

    #[tokio::test]
    async fn http_probe_against_local_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0u8; 512];
                    let n = s.read(&mut buf).await.unwrap();
                    assert!(
                        std::str::from_utf8(&buf[..n])
                            .unwrap()
                            .contains("Host: example.test")
                    );
                    s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                });
            }
        });
        let cfg = ProbeConfig {
            timeout_ms: 2000,
            rounds: 3,
            concurrency: 2,
            ..ProbeConfig::default()
        };
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let res = probe_ips(&http_target(port), &[ip, ip], &cfg).await;
        assert_eq!(res.len(), 2);
        for r in res {
            assert_eq!(r.samples.len(), 3, "{:?}", r.last_error);
            assert_eq!(r.failures, 0);
        }
    }

    #[tokio::test]
    async fn refused_and_timeout_count_as_failures() {
        // 绑定后立即释放，得到一个大概率无人监听的端口
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        // Windows 对被拒绝的连接会重试约 2 秒，所以给足超时，让它以"连接失败"结束
        let err = probe_once(&http_target(port), ip, ms(5000))
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("TCP 连接失败"), "{err:#}");

        // 接受连接但从不响应 → 超时
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((s, _)) = listener.accept().await {
                held.push(s);
            }
        });
        let err = probe_once(&http_target(port), ip, ms(200))
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("超时"));
    }
}
