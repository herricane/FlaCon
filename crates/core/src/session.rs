//! A running acceleration session: the proxy listener, the probe scheduler and a throughput
//! sampler, started and stopped as one unit.
//!
//! The GUI starts and stops sessions many times in one process; the CLI runs one until Ctrl-C.
//! Stopping (or dropping) a session closes the listener and every open connection.

use std::fmt;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::config::Config;
use crate::engine::Engine;
use crate::netenv::{self, NetEnv};
use crate::proxy;

/// How often the throughput sampler runs. Once a second: the shown speed changes no faster than
/// people can read it.
const SAMPLE_EVERY: Duration = Duration::from_secs(1);
/// Weight of the newest sample in the smoothed download rate.
const RATE_SMOOTHING: f64 = 0.5;
/// While data flows, the average download rate is logged this often (in samples).
const LOG_EVERY: u32 = 30;

/// The proxy could not listen on its address (usually because another program uses the port).
#[derive(Debug)]
pub struct ListenError {
    pub listen: SocketAddr,
    pub source: io::Error,
}

impl ListenError {
    pub fn port_in_use(&self) -> bool {
        self.source.kind() == io::ErrorKind::AddrInUse
    }
}

impl fmt::Display for ListenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot listen on {}: {}", self.listen, self.source)
    }
}

impl std::error::Error for ListenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

pub struct Session {
    engine: Arc<Engine>,
    addr: SocketAddr,
    net: NetEnv,
    rate: Arc<Mutex<Rate>>,
    tasks: Vec<JoinHandle<()>>,
}

#[derive(Debug, Default)]
struct Rate {
    down: f64,
    peak: f64,
}

/// What a UI shows about a running session.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// The first probe round is still running (accelerated domains use system DNS meanwhile).
    pub probing: bool,
    /// Smoothed download rate through the proxy, bytes/second.
    pub down_rate: f64,
    /// Highest smoothed download rate in this session, bytes/second.
    pub peak_rate: f64,
    /// Bytes downloaded through the proxy in this session.
    pub bytes_down: u64,
    pub connections_active: u64,
    pub groups: Vec<GroupSnapshot>,
}

/// The selected node of one acceleration group.
#[derive(Debug, Clone, Serialize)]
pub struct GroupSnapshot {
    pub id: String,
    /// None until probing finishes, or if no node is usable (system DNS is used instead).
    pub primary: Option<IpAddr>,
    /// Probe score of the primary (latency with a loss penalty), milliseconds.
    pub latency_ms: Option<f64>,
}

impl Session {
    /// Applies the network setup, builds the engine, binds the listener and starts serving and
    /// probing. A listen failure is returned as a [`ListenError`].
    pub async fn start(config: Config, net: NetEnv) -> Result<Self> {
        netenv::install(&net);
        let engine = Engine::new(config)?;
        let listen = engine.config().listen;
        let listener = TcpListener::bind(listen)
            .await
            .map_err(|source| ListenError { listen, source })?;
        let addr = listener.local_addr()?;
        let rate = Arc::new(Mutex::new(Rate::default()));
        let serve = {
            let engine = engine.clone();
            async move {
                if let Err(e) = proxy::serve(engine, listener).await {
                    tracing::error!("proxy stopped: {e:#}");
                }
            }
        };
        let tasks = vec![
            tokio::spawn(serve),
            // Scheduler: probe → discovery → periodic re-probe / early re-probe on failure
            tokio::spawn(engine.clone().run()),
            tokio::spawn(sample(engine.clone(), rate.clone())),
        ];
        Ok(Self {
            engine,
            addr,
            net,
            rate,
            tasks,
        })
    }

    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// The address the proxy listens on.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn net(&self) -> &NetEnv {
        &self.net
    }

    /// The address consoles should enter as their proxy server.
    pub fn console_addr(&self) -> Option<SocketAddr> {
        if self.addr.ip().is_unspecified() {
            netenv::console_ip(&self.net).map(|ip| SocketAddr::new(ip, self.addr.port()))
        } else {
            Some(self.addr)
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let status = self.engine.status();
        let rate = lock(&self.rate);
        Snapshot {
            probing: !self.engine.probed(),
            down_rate: rate.down,
            peak_rate: rate.peak,
            bytes_down: status.counters.bytes_down,
            connections_active: status.counters.connections_active,
            groups: status
                .groups
                .into_iter()
                .map(|g| GroupSnapshot {
                    id: g.id,
                    primary: g.primary,
                    latency_ms: g.score_ms,
                })
                .collect(),
        }
    }

    /// Stops serving and probing, and waits until the listener and all connections are closed,
    /// so the port can be reused right away.
    pub async fn stop(mut self) {
        let tasks = std::mem::take(&mut self.tasks);
        for t in &tasks {
            t.abort();
        }
        for t in tasks {
            let _ = t.await;
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

/// Samples the download counter and keeps a smoothed rate and its peak.
async fn sample(engine: Arc<Engine>, rate: Arc<Mutex<Rate>>) {
    let mut tick = tokio::time::interval(SAMPLE_EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    tick.tick().await;
    let mut prev = engine.stats.counters().bytes_down;
    let mut at = Instant::now();
    let mut idle_ticks = 0u32;
    let (mut log_from, mut log_at, mut ticks) = (prev, at, 0u32);
    loop {
        tick.tick().await;
        let now = engine.stats.counters().bytes_down;
        ticks += 1;
        if ticks >= LOG_EVERY {
            if now > log_from {
                let c = engine.stats.counters();
                tracing::info!(
                    rate = format_args!(
                        "{:.1} MB/s",
                        (now - log_from) as f64
                            / log_at.elapsed().as_secs_f64()
                            / (1024.0 * 1024.0)
                    ),
                    active = c.connections_active,
                    "download rate over the last {}s",
                    log_at.elapsed().as_secs()
                );
            }
            (log_from, log_at, ticks) = (now, Instant::now(), 0);
        }
        let secs = at.elapsed().as_secs_f64().max(1e-3);
        at = Instant::now();
        let instant = now.saturating_sub(prev) as f64 / secs;
        prev = now;
        idle_ticks = if instant == 0.0 { idle_ticks + 1 } else { 0 };
        let mut r = lock(&rate);
        // Smooth while data flows, but drop to zero promptly once it stops
        r.down = if idle_ticks >= 2 {
            0.0
        } else {
            r.down + (instant - r.down) * RATE_SMOOTHING
        };
        r.peak = r.peak.max(r.down);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    /// A config with no platforms, so nothing is probed over the network.
    fn offline_config(listen: SocketAddr) -> Config {
        let mut c = Config {
            listen,
            platforms: vec![],
            ..Config::default()
        };
        c.discovery.enabled = false;
        c.domain_log = None;
        c
    }

    #[tokio::test]
    async fn start_stop_and_restart_on_the_same_port() {
        let s = Session::start(
            offline_config("127.0.0.1:0".parse().unwrap()),
            NetEnv::default(),
        )
        .await
        .unwrap();
        let addr = s.local_addr();
        assert_eq!(s.console_addr(), Some(addr));

        // An open connection is closed when the session stops
        let mut client = TcpStream::connect(addr).await.unwrap();
        client.write_all(b"GET ").await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = s.snapshot();
        assert_eq!(snap.bytes_down, 0);
        assert!(snap.groups.is_empty());

        s.stop().await;
        let mut buf = [0u8; 16];
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .expect("connection should be closed on stop")
            .unwrap_or(0);
        assert_eq!(n, 0);
        assert!(
            TcpStream::connect(addr).await.is_err(),
            "listener still open"
        );

        // The port can be reused immediately
        let again = Session::start(offline_config(addr), NetEnv::default())
            .await
            .unwrap();
        assert_eq!(again.local_addr(), addr);
        again.stop().await;
    }

    #[tokio::test]
    async fn port_in_use_is_reported() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = taken.local_addr().unwrap();
        let err = match Session::start(offline_config(addr), NetEnv::default()).await {
            Ok(_) => panic!("should fail"),
            Err(e) => e,
        };
        let listen = err.downcast_ref::<ListenError>().expect("a ListenError");
        assert!(listen.port_in_use());
    }
}
