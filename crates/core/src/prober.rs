//! Probing: TCP connect + TLS handshake (or a plain HTTP HEAD) against candidate IPs,
//! recording timings and failures.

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

/// The probe target of a group.
#[derive(Clone)]
pub struct Target {
    pub group: String,
    /// SNI / Host。
    pub host: String,
    pub port: u16,
    /// Some: do a TLS handshake and verify the certificate; None: plain HTTP, send a HEAD request.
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

/// Timings of one successful probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// TCP connect time.
    pub connect: Duration,
    /// TLS handshake time; for plain HTTP, the time until the response's first bytes.
    pub handshake: Duration,
}

impl Sample {
    pub fn total(&self) -> Duration {
        self.connect + self.handshake
    }
}

/// Results of several probe rounds against one IP.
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

    /// Failure rate (0.0 to 1.0); 1.0 if never probed.
    pub fn loss(&self) -> f64 {
        match self.attempts() {
            0 => 1.0,
            n => f64::from(self.failures) / f64::from(n),
        }
    }

    /// Median of a timing; None without successful samples.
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

    /// Main latency metric: median of connect + handshake time.
    pub fn latency(&self) -> Option<Duration> {
        self.median_by(Sample::total)
    }
}

/// Probes one IP once; the whole probe is bounded by `timeout`.
pub async fn probe_once(target: &Target, ip: IpAddr, timeout: Duration) -> Result<Sample> {
    tokio::time::timeout(timeout, probe_inner(target, ip))
        .await
        .map_err(|_| anyhow!("timed out ({} ms)", timeout.as_millis()))?
}

async fn probe_inner(target: &Target, ip: IpAddr) -> Result<Sample> {
    let addr = SocketAddr::new(ip, target.port);
    let start = Instant::now();
    let mut tcp = TcpStream::connect(addr)
        .await
        .context("TCP connect failed")?;
    let connect = start.elapsed();
    tcp.set_nodelay(true).ok();

    let start = Instant::now();
    match &target.tls {
        Some(config) => {
            let name = ServerName::try_from(target.host.clone())
                .with_context(|| format!("invalid SNI {:?}", target.host))?;
            TlsConnector::from(config.clone())
                .connect(name, tcp)
                .await
                .context("TLS handshake failed")?;
        }
        None => {
            let req = format!(
                "HEAD / HTTP/1.1\r\nHost: {}\r\nUser-Agent: flacon/{}\r\nConnection: close\r\n\r\n",
                target.host,
                crate::VERSION
            );
            tcp.write_all(req.as_bytes())
                .await
                .context("failed to send HEAD")?;
            let mut buf = [0u8; 16];
            let mut got = 0;
            while got < 5 {
                let n = tcp
                    .read(&mut buf[got..])
                    .await
                    .context("failed to read response")?;
                if n == 0 {
                    bail!("connection closed before an HTTP response");
                }
                got += n;
            }
            if !buf.starts_with(b"HTTP/") {
                bail!("response is not HTTP");
            }
        }
    }
    Ok(Sample {
        connect,
        handshake: start.elapsed(),
    })
}

/// Probes each IP `rounds` times, with at most `concurrency` probes in flight. Results are in
/// input order.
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
                // The semaphore is never closed, so acquire cannot fail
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
            tracing::trace!(group = %target.group, %ip, ok = res.samples.len(), fail = res.failures, "probe done");
            (idx, res)
        });
    }
    let mut out: Vec<Option<ProbeResult>> = vec![None; ips.len()];
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((idx, res)) => out[idx] = Some(res),
            Err(e) => tracing::error!("probe task died: {e}"),
        }
    }
    out.into_iter()
        .zip(ips)
        .map(|(r, &ip)| {
            r.unwrap_or_else(|| ProbeResult {
                failures: 1,
                last_error: Some("probe task died".into()),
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
        // Bind and release immediately to get a port that is most likely unused
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        // Windows retries refused connections for about 2s, so allow enough time to end in "connect failed"
        let err = probe_once(&http_target(port), ip, ms(5000))
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("TCP connect failed"), "{err:#}");

        // Accepts but never responds → timeout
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
        assert!(format!("{err:#}").contains("timed out"));
    }
}
