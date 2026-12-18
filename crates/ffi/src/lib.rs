//! FlaCon for Android: a `flacon-core` session behind the same commands the desktop app's Tauri
//! backend offers (crates/gui/src-tauri/src/lib.rs), exported to Kotlin through uniffi.
//!
//! The app's foreground service owns one [`FlaCon`]; the shared React UI reaches it through a
//! Capacitor plugin. Android-specific networking (going around a VPN) is done by the app through
//! [`install_socket_hook`].

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use flacon_core::config::Config;
use flacon_core::netenv;
use flacon_core::session::Session;
use tokio::sync::Mutex;

uniffi::setup_scaffolding!();

/// Kept next to flacon.toml, like the desktop app's log.
const LOG_FILE: &str = "flacon.log";
/// The log is rotated (one old file kept) when it grows past this at startup.
const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// How often the signed remote configuration is refreshed while the app runs.
const REMOTE_EVERY: Duration = Duration::from_secs(6 * 3600);
const REMOTE_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors a command can return; `code` picks the message shown in the UI.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    /// Another program uses the proxy port.
    #[error("port {port} is in use")]
    PortInUse { port: u16 },
    /// The listener could not bind, for another reason.
    #[error("cannot listen on port {port}: {detail}")]
    ListenFailed { port: u16, detail: String },
    /// Acceleration is running; stop it first.
    #[error("acceleration is running")]
    Running,
    /// A setting was rejected.
    #[error("{detail}")]
    Invalid { detail: String },
    /// The config file cannot be read or written.
    #[error("{detail}")]
    Config { detail: String },
    #[error("{detail}")]
    Other { detail: String },
}

impl From<anyhow::Error> for FfiError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast_ref::<flacon_core::session::ListenError>() {
            Some(l) if l.port_in_use() => Self::PortInUse {
                port: l.listen.port(),
            },
            Some(l) => Self::ListenFailed {
                port: l.listen.port(),
                detail: l.source.to_string(),
            },
            None => Self::Other {
                detail: format!("{e:#}"),
            },
        }
    }
}

/// One acceleration group's chosen node.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GroupNode {
    pub id: String,
    /// None until the first probe round finishes.
    pub primary: Option<String>,
    pub latency_ms: Option<f64>,
}

/// What the UI shows about a running session.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SessionSnapshot {
    pub probing: bool,
    pub down_rate: f64,
    pub peak_rate: f64,
    pub bytes_down: u64,
    pub connections_active: u64,
    pub groups: Vec<GroupNode>,
}

/// Settings the UI edits before starting. Fixed for the lifetime of a session.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettings {
    /// "switch", "ps" or "all".
    pub platform: String,
    pub port: u16,
    /// Whether to route around a VPN / proxy app (see [`flacon_core::netenv`]).
    pub bypass_tun: bool,
}

/// The state the UI polls while accelerating.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStatus {
    pub running: bool,
    /// The address consoles enter as their proxy server.
    pub host: Option<String>,
    pub port: u16,
    /// A VPN was detected when acceleration started.
    pub vpn_detected: bool,
    pub snapshot: Option<SessionSnapshot>,
}

/// The platform choices the UI offers.
#[derive(Debug, Clone, Copy)]
enum Platform {
    Switch,
    PlayStation,
    Both,
}

impl Platform {
    fn parse(s: &str) -> Result<Self, FfiError> {
        match s {
            "switch" => Ok(Self::Switch),
            "ps" => Ok(Self::PlayStation),
            "all" => Ok(Self::Both),
            other => Err(FfiError::Invalid {
                detail: format!("unknown platform {other:?}"),
            }),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::PlayStation => "ps",
            Self::Both => "all",
        }
    }
}

/// Per-call object doing the same work as the desktop app's Tauri commands: settings live in the
/// same flacon.toml, and a running session is owned here.
#[derive(uniffi::Object)]
pub struct FlaCon {
    /// Directory holding flacon.toml, the remote-config cache, the domain log and the log file.
    /// On Android this is the app's private files directory.
    dir: PathBuf,
    session: Mutex<Option<Session>>,
}

impl FlaCon {
    fn config_path(&self) -> PathBuf {
        self.dir.join("flacon.toml")
    }

    fn load(&self) -> Result<Config, FfiError> {
        Config::load(&self.config_path(), false).map_err(|e| FfiError::Config {
            detail: format!("{e:#}"),
        })
    }
}

#[uniffi::export]
impl FlaCon {
    /// Opens the app's state in `dir`, creating it if needed.
    #[uniffi::constructor]
    pub fn new(dir: String) -> Result<Self, FfiError> {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).map_err(|e| FfiError::Other {
            detail: format!("cannot create {}: {e}", dir.display()),
        })?;
        // The signed remote configuration is fetched in the background, so a start right after the
        // app opens still uses the cached catalog from the last run.
        let _guard = runtime().enter();
        spawn_remote_refresh(dir.clone());
        Ok(Self {
            dir,
            session: Mutex::new(None),
        })
    }

    pub async fn settings(self: Arc<Self>) -> Result<FfiSettings, FfiError> {
        run(async move {
            let config = self.load()?;
            Ok(FfiSettings {
                platform: platform_of(&config).to_owned(),
                port: config.listen.port(),
                bypass_tun: config.network.bypass_tun,
            })
        })
        .await
    }

    /// Saves a setting. Refused while accelerating, since it only applies on the next start.
    pub async fn set_platform(self: Arc<Self>, platform: String) -> Result<(), FfiError> {
        let platform = Platform::parse(&platform)?.id();
        run(async move { self.set("platforms", platform).await }).await
    }

    pub async fn set_port(self: Arc<Self>, port: u16) -> Result<(), FfiError> {
        run(async move { self.set("port", &port.to_string()).await }).await
    }

    pub async fn set_bypass_tun(self: Arc<Self>, on: bool) -> Result<(), FfiError> {
        let value = if on { "on" } else { "off" };
        run(async move { self.set("network.bypass_tun", value).await }).await
    }

    /// The address to show for the console while acceleration is off.
    pub async fn console_host(self: Arc<Self>) -> Result<Option<String>, FfiError> {
        run(async move {
            let config = self.load()?;
            let net = netenv::detect(&config.network);
            Ok(netenv::console_ip(&net).map(|ip| ip.to_string()))
        })
        .await
    }

    pub fn version(&self) -> String {
        flacon_core::VERSION.to_owned()
    }

    pub async fn status(self: Arc<Self>) -> Result<FfiStatus, FfiError> {
        run(async move {
            let session = self.session.lock().await;
            let port = match session.as_ref() {
                Some(s) => s.local_addr().port(),
                None => self.load()?.listen.port(),
            };
            Ok(status_of(session.as_ref(), port))
        })
        .await
    }

    /// Starts acceleration, or returns the current status if it is already running.
    pub async fn start(self: Arc<Self>) -> Result<FfiStatus, FfiError> {
        run(async move {
            let mut session = self.session.lock().await;
            if session.is_none() {
                let config = self.load()?;
                let net = netenv::detect(&config.network);
                let s = Session::start(config, net).await?;
                tracing::info!(listen = %s.local_addr(), "acceleration started");
                *session = Some(s);
            }
            let port = session.as_ref().map_or(0, |s| s.local_addr().port());
            Ok(status_of(session.as_ref(), port))
        })
        .await
    }

    pub async fn stop(self: Arc<Self>) {
        run(async move {
            let session = self.session.lock().await.take();
            if let Some(s) = session {
                s.stop().await;
                tracing::info!("acceleration stopped");
            }
        })
        .await
    }
}

/// The runtime sessions run on: multi-threaded, as in the desktop app and the CLI.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("flacon")
            .build()
            .expect("cannot start the async runtime")
    });
    &RUNTIME
}

/// Runs `fut` on [`runtime`]; the caller (Kotlin's coroutine executor) just waits for the result.
async fn run<T: Send + 'static>(fut: impl Future<Output = T> + Send + 'static) -> T {
    match runtime().spawn(fut).await {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

impl FlaCon {
    async fn set(&self, key: &str, value: &str) -> Result<(), FfiError> {
        if self.session.lock().await.is_some() {
            return Err(FfiError::Running);
        }
        let path = self.config_path();
        let mut file =
            flacon_core::config_file::ConfigFile::open(&path).map_err(|e| FfiError::Config {
                detail: format!("{e:#}"),
            })?;
        file.set(key, value).map_err(|e| FfiError::Invalid {
            detail: format!("{e:#}"),
        })?;
        file.save().map_err(|e| FfiError::Config {
            detail: format!("{e:#}"),
        })
    }
}

fn platform_of(config: &Config) -> &'static str {
    let has = |id: &str| config.platforms.iter().any(|p| p == id);
    if has(flacon_core::catalog::ALL) || (has("switch") && has("ps")) {
        "all"
    } else if has("ps") {
        "ps"
    } else {
        "switch"
    }
}

fn status_of(session: Option<&Session>, port: u16) -> FfiStatus {
    match session {
        Some(s) => {
            let console = s.console_addr();
            let snapshot = s.snapshot();
            FfiStatus {
                running: true,
                host: console.map(|a| a.ip().to_string()),
                port: console.map_or(port, |a| a.port()),
                vpn_detected: s.net().tun_detected(),
                snapshot: Some(SessionSnapshot {
                    probing: snapshot.probing,
                    down_rate: snapshot.down_rate,
                    peak_rate: snapshot.peak_rate,
                    bytes_down: snapshot.bytes_down,
                    connections_active: snapshot.connections_active,
                    groups: snapshot
                        .groups
                        .into_iter()
                        .map(|g| GroupNode {
                            id: g.id,
                            primary: g.primary.map(|ip| ip.to_string()),
                            latency_ms: g.latency_ms,
                        })
                        .collect(),
                }),
            }
        }
        None => FfiStatus {
            running: false,
            host: None,
            port,
            vpn_detected: false,
            snapshot: None,
        },
    }
}

/// Lets the app route CDN connections through the underlying network instead of a VPN.
///
/// Proxy apps on Android run as a VPN and ordinary apps can't bind sockets to an interface, so the
/// app installs this once at startup: it receives each socket to be connected, and the app calls
/// `Network.bindSocket` on the Wi-Fi/5G network under the VPN. `socket_fd` is borrowed; the app
/// must not take ownership of it or close it.
#[uniffi::export]
pub fn install_socket_hook(listener: std::sync::Arc<dyn SocketHookListener>) {
    // Only Android uses this; the socket fd is a Unix file descriptor. Other platforms have no
    // fd to hand over, so the hook is a no-op there (and the crate still builds in workspace
    // tests on Windows).
    #[cfg(unix)]
    netenv::install_socket_hook(Box::new(move |socket| {
        use std::os::fd::AsRawFd;
        // The app decides whether to bind (it knows whether a VPN is running) and reports the
        // result only for logging: a socket that isn't bound connects normally, as the desktop
        // path does when binding to an interface fails. An error here would fail the connection.
        listener.bind_socket(socket.as_raw_fd());
        Ok(())
    }));
    #[cfg(not(unix))]
    {
        let _ = listener;
    }
}

/// Installed by [`install_socket_hook`].
#[uniffi::export(with_foreign)]
pub trait SocketHookListener: Send + Sync {
    /// Returns whether the socket was bound to the underlying network.
    fn bind_socket(&self, socket_fd: i32) -> bool;
}

/// Logs to logcat (the app's own output) and to flacon.log beside flacon.toml, like the desktop
/// app. Call once, before creating [`FlaCon`]; later calls do nothing.
#[uniffi::export]
pub fn init_logging(dir: String) {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "flacon_core=info,flacon_ffi=info".into());
    let path = Path::new(&dir).join(LOG_FILE);
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);
    // Android drops a native library's stderr; it is kept for running on a desktop
    match open_log_file(&path) {
        Ok(f) => {
            let _ = builder
                .with_writer(std::io::stderr.and(std::sync::Mutex::new(f)))
                .try_init();
        }
        Err(e) => {
            let _ = builder.with_writer(std::io::stderr).try_init();
            tracing::warn!(path = %path.display(), "cannot open the log file: {e}");
        }
    }
}

/// Opens the log for appending, rotating a full one first (the desktop app does the same).
fn open_log_file(path: &Path) -> io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_MAX_BYTES) {
        std::fs::rename(path, path.with_extension("log.old"))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
}

/// Refreshes the remote configuration now, then every [`REMOTE_EVERY`] while this runs.
///
/// Signed with the project's key (see [`flacon_core::remote`]); failures are logged and retried on
/// the next round, since the previous cache stays usable.
fn spawn_remote_refresh(dir: PathBuf) {
    tokio::spawn(async move {
        loop {
            match flacon_core::remote::refresh(&dir, REMOTE_TIMEOUT).await {
                Ok(Some(generated)) => {
                    tracing::info!(%generated, "updated the remote configuration")
                }
                Ok(None) => tracing::debug!("the remote configuration is up to date"),
                Err(e) => tracing::info!("could not fetch the remote configuration: {e:#}"),
            }
            tokio::time::sleep(REMOTE_EVERY).await;
        }
    });
}
