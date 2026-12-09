//! FlaCon desktop app: Tauri commands around a flacon-core [`Session`].
//!
//! Settings live in the same flacon.toml the CLI uses, so both share one configuration. The port,
//! platforms and TUN bypass take effect when acceleration starts, so they can't be changed while a
//! session runs.

use std::path::{Path, PathBuf};

use flacon_core::config::Config;
use flacon_core::config_file::ConfigFile;
use flacon_core::netenv;
use flacon_core::session::{ListenError, Session, Snapshot};
use serde::Serialize;
use tauri::{Manager, State};
use tokio::sync::Mutex;

struct AppState {
    config_path: PathBuf,
    session: Mutex<Option<Session>>,
}

/// An error the UI can show in the user's language: `code` selects the message, `detail` is for logs.
#[derive(Debug, Serialize)]
struct CmdError {
    code: &'static str,
    detail: String,
}

impl CmdError {
    fn new(code: &'static str, err: impl std::fmt::Display) -> Self {
        Self {
            code,
            detail: err.to_string(),
        }
    }
}

impl From<anyhow::Error> for CmdError {
    fn from(e: anyhow::Error) -> Self {
        Self::new("other", format!("{e:#}"))
    }
}

type CmdResult<T> = Result<T, CmdError>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    /// "switch", "ps" or "all".
    platform: String,
    port: u16,
    bypass_tun: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    running: bool,
    /// The address consoles should enter as their proxy server, if known.
    host: Option<String>,
    port: u16,
    /// Proxy software in TUN / VPN mode was detected when acceleration started.
    tun_detected: bool,
    /// The physical interface downloads leave through when bypassing TUN.
    bypass_interface: Option<String>,
    snapshot: Option<Snapshot>,
}

fn load_config(path: &Path) -> CmdResult<Config> {
    Config::load(path, false).map_err(|e| CmdError::new("config", format!("{e:#}")))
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

#[tauri::command]
async fn settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    let config = load_config(&state.config_path)?;
    Ok(Settings {
        platform: platform_of(&config).to_owned(),
        port: config.listen.port(),
        bypass_tun: config.network.bypass_tun,
    })
}

/// Changes one setting in flacon.toml. Refused while accelerating, since it would only apply on
/// the next start (and changing the port would cut off the console).
async fn set(state: &AppState, key: &str, value: &str) -> CmdResult<()> {
    if state.session.lock().await.is_some() {
        return Err(CmdError::new(
            "running",
            "stop acceleration before changing this",
        ));
    }
    let mut file = ConfigFile::open(&state.config_path)?;
    file.set(key, value)
        .map_err(|e| CmdError::new("invalid", format!("{e:#}")))?;
    file.save()?;
    Ok(())
}

#[tauri::command]
async fn set_platform(state: State<'_, AppState>, platform: String) -> CmdResult<()> {
    if !matches!(platform.as_str(), "switch" | "ps" | "all") {
        return Err(CmdError::new(
            "invalid",
            format!("unknown platform {platform:?}"),
        ));
    }
    set(&state, "platforms", &platform).await
}

#[tauri::command]
async fn set_port(state: State<'_, AppState>, port: u16) -> CmdResult<()> {
    set(&state, "port", &port.to_string()).await
}

#[tauri::command]
async fn set_bypass_tun(state: State<'_, AppState>, on: bool) -> CmdResult<()> {
    set(&state, "network.bypass_tun", if on { "on" } else { "off" }).await
}

/// The address to show for the console while acceleration is off.
#[tauri::command]
async fn console_host(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    let config = load_config(&state.config_path)?;
    let net = netenv::detect(&config.network);
    Ok(netenv::console_ip(&net).map(|ip| ip.to_string()))
}

fn status_of(session: Option<&Session>, port: u16) -> Status {
    match session {
        Some(s) => {
            let console = s.console_addr();
            Status {
                running: true,
                host: console.map(|a| a.ip().to_string()),
                port: console.map_or(port, |a| a.port()),
                tun_detected: s.net().tun_detected(),
                bypass_interface: s.net().bypass.as_ref().map(|i| i.name.clone()),
                snapshot: Some(s.snapshot()),
            }
        }
        None => Status {
            running: false,
            host: None,
            port,
            tun_detected: false,
            bypass_interface: None,
            snapshot: None,
        },
    }
}

#[tauri::command]
async fn status(state: State<'_, AppState>) -> CmdResult<Status> {
    let session = state.session.lock().await;
    let port = match session.as_ref() {
        Some(s) => s.local_addr().port(),
        None => load_config(&state.config_path)?.listen.port(),
    };
    Ok(status_of(session.as_ref(), port))
}

#[tauri::command]
async fn start(state: State<'_, AppState>) -> CmdResult<Status> {
    let mut session = state.session.lock().await;
    if session.is_none() {
        let config = load_config(&state.config_path)?;
        let net = netenv::detect(&config.network);
        let s = Session::start(config, net).await.map_err(|e| {
            match e.downcast_ref::<ListenError>() {
                Some(l) if l.port_in_use() => CmdError::new("port_in_use", l),
                Some(l) => CmdError::new("listen_failed", l),
                None => CmdError::from(e),
            }
        })?;
        tracing::info!(listen = %s.local_addr(), "acceleration started");
        *session = Some(s);
    }
    let port = session.as_ref().map_or(0, |s| s.local_addr().port());
    Ok(status_of(session.as_ref(), port))
}

#[tauri::command]
async fn stop(state: State<'_, AppState>) -> CmdResult<()> {
    let session = state.session.lock().await.take();
    if let Some(s) = session {
        s.stop().await;
        tracing::info!("acceleration stopped");
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "flacon_core=info,flacon_gui=info".into()),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            app.manage(AppState {
                config_path: Config::default_path(),
                session: Mutex::new(None),
            });
            // The window starts hidden; the frontend shows it once it has sized it to the content
            // (fit-window.ts). Should that never happen, show it anyway.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                if let Some(window) = handle.get_webview_window("main")
                    && !window.is_visible().unwrap_or(true)
                {
                    tracing::warn!("the frontend did not show the window; showing it");
                    let _ = window.show();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            set_platform,
            set_port,
            set_bypass_tun,
            console_host,
            status,
            start,
            stop
        ])
        .run(tauri::generate_context!())
        .expect("error while running the FlaCon app");
}
