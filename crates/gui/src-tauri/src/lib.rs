//! FlaCon desktop app: Tauri commands around a flacon-core [`Session`].
//!
//! Settings live in the same flacon.toml the CLI uses, so both share one configuration. The port,
//! platforms and TUN bypass take effect when acceleration starts, so they can't be changed while a
//! session runs.

mod tray;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use flacon_core::config::Config;
use flacon_core::config_file::ConfigFile;
use flacon_core::netenv;
use flacon_core::session::{ListenError, Session, Snapshot};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::Mutex;

struct AppState {
    config_path: PathBuf,
    session: Mutex<Option<Session>>,
    /// Set once the user has agreed to quit, so the exit that follows isn't questioned again.
    quitting: AtomicBool,
    /// Started at login: stay in the menu bar / tray (and the Dock) without showing the window.
    start_hidden: bool,
}

/// Passed by the login item, so the app knows it wasn't opened by the user.
const AUTOSTART_ARG: &str = "--autostart";

impl AppState {
    /// Whether acceleration is on (or being started: the lock is then held).
    fn accelerating(&self) -> bool {
        self.session.try_lock().map_or(true, |s| s.is_some())
    }
}

/// An error the UI can show in the user's language: `code` selects the message, `detail` is for logs.
#[derive(Clone, Debug, Serialize)]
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

/// Starts acceleration (from the main window, the panel or the tray menu) and tells every window.
async fn start_session(app: &AppHandle, state: &AppState) -> CmdResult<Status> {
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
        tray::set_running(app, true);
        let _ = app.emit("status-changed", ());
    }
    let port = session.as_ref().map_or(0, |s| s.local_addr().port());
    Ok(status_of(session.as_ref(), port))
}

async fn stop_session(app: &AppHandle, state: &AppState) {
    let session = state.session.lock().await.take();
    if let Some(s) = session {
        s.stop().await;
        tracing::info!("acceleration stopped");
        tray::set_running(app, false);
        let _ = app.emit("status-changed", ());
    }
}

#[tauri::command]
async fn start(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Status> {
    start_session(&app, &state).await
}

#[tauri::command]
async fn stop(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    stop_session(&app, &state).await;
    Ok(())
}

/// Keeps the remote configuration (catalog, seeds) fresh: at launch, then every 6 hours. A new
/// one takes effect the next time acceleration starts.
fn spawn_remote_refresh(config_path: &Path) {
    let Ok(config) = Config::load(config_path, false) else {
        return;
    };
    let Some(dir) = config.dir.filter(|_| config.remote_config) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        loop {
            match flacon_core::remote::refresh(&dir, std::time::Duration::from_secs(30)).await {
                Ok(Some(generated)) => {
                    tracing::info!(%generated, "updated the remote configuration")
                }
                Ok(None) => tracing::debug!("the remote configuration is up to date"),
                Err(e) => tracing::info!("could not fetch the remote configuration: {e:#}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
        }
    });
}

const QUIT_MENU_ID: &str = "quit";

/// Quits, or while accelerating lets the UI ask first.
fn request_quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.quitting.load(Ordering::Acquire) && state.accelerating() {
        let _ = app.emit("quit-requested", ());
    } else {
        app.exit(0);
    }
}

/// The standard macOS menu, except that Quit (Cmd+Q) goes through [`request_quit`]: the system's
/// own Quit item terminates the app at once, with no chance to ask.
#[cfg(target_os = "macos")]
fn macos_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    if let Some(app_menu) = menu.items()?.first().and_then(|m| m.as_submenu().cloned()) {
        let last = app_menu.items()?.len();
        if last > 0 {
            app_menu.remove_at(last - 1)?;
        }
        let quit = MenuItem::with_id(app, QUIT_MENU_ID, "Quit FlaCon", true, Some("CmdOrCtrl+Q"))?;
        app_menu.append(&quit)?;
    }
    Ok(menu)
}

/// Brings the main window back (tray menu, panel, Dock icon, opening the app a second time).
fn show_main(app: &AppHandle) {
    tray::hide_panel(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn open_main(app: AppHandle) {
    show_main(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    tray::hide_panel(&app);
    request_quit(&app);
}

#[tauri::command]
fn set_tray_labels(app: AppHandle, labels: tray::Labels) {
    tray::set_labels(&app, labels);
}

/// Desktop-app preferences the backend needs before the frontend loads, kept next to flacon.toml.
#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct GuiPrefs {
    /// macOS: menu bar icon only, no Dock icon.
    hide_dock: bool,
}

fn gui_prefs_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("gui.json")
}

fn load_gui_prefs(config_path: &Path) -> GuiPrefs {
    std::fs::read(gui_prefs_path(config_path))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn hide_dock(state: State<'_, AppState>) -> bool {
    load_gui_prefs(&state.config_path).hide_dock
}

#[tauri::command]
fn set_hide_dock(app: AppHandle, state: State<'_, AppState>, on: bool) -> CmdResult<()> {
    let mut prefs = load_gui_prefs(&state.config_path);
    prefs.hide_dock = on;
    let path = gui_prefs_path(&state.config_path);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CmdError::new("other", e))?;
    }
    let json = serde_json::to_vec_pretty(&prefs).map_err(|e| CmdError::new("other", e))?;
    std::fs::write(&path, json).map_err(|e| CmdError::new("other", e))?;
    #[cfg(target_os = "macos")]
    app.set_dock_visibility(!on)
        .map_err(|e| CmdError::new("other", e))?;
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    Ok(())
}

/// Whether to keep the window hidden at launch (opened at login).
#[tauri::command]
fn start_hidden(state: State<'_, AppState>) -> bool {
    state.start_hidden
}

/// Stops acceleration, then quits. The UI calls this once the user has confirmed.
#[tauri::command]
async fn quit(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    state.quitting.store(true, Ordering::Release);
    let session = state.session.lock().await.take();
    if let Some(s) = session {
        s.stop().await;
        tracing::info!("acceleration stopped before quitting");
    }
    app.exit(0);
    Ok(())
}

/// The log file, next to flacon.toml. Launched from the Dock or Start menu there is no terminal,
/// so this is where the selected nodes and download rates can be read afterwards.
const LOG_FILE: &str = "flacon.log";
/// Beyond this the log is moved to `flacon.log.old` at launch, so at most two files are kept.
const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Logs to stderr and, if it can be opened, to the log file.
fn init_logging(config_path: &Path) {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "flacon_core=info,flacon_gui=info".into());
    let path = config_path.with_file_name(LOG_FILE);
    let file = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_MAX_BYTES) {
            std::fs::rename(&path, path.with_extension("log.old"))?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
    })();
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);
    match file {
        Ok(f) => builder
            .with_writer(std::io::stderr.and(std::sync::Mutex::new(f)))
            .init(),
        Err(e) => {
            builder.with_writer(std::io::stderr).init();
            tracing::warn!(path = %path.display(), "cannot open the log file: {e}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging(&Config::default_path());
    tracing::info!(version = flacon_core::VERSION, "FlaCon started");

    tauri::Builder::default()
        // Opening the app again (Start menu, launcher) brings back the running one; must be first
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_menu(macos_menu(app.handle())?)?;
            let config_path = Config::default_path();
            #[cfg(target_os = "macos")]
            if load_gui_prefs(&config_path).hide_dock {
                app.set_dock_visibility(false);
            }
            app.manage(AppState {
                config_path,
                session: Mutex::new(None),
                quitting: AtomicBool::new(false),
                start_hidden: std::env::args().any(|a| a == AUTOSTART_ARG),
            });
            tray::create(app.handle())?;
            // The window starts hidden; the frontend shows it once it has sized it to the content
            // (fit-window.ts). Should that never happen, show it anyway.
            spawn_remote_refresh(&app.state::<AppState>().config_path);
            let handle = app.handle().clone();
            let start_hidden = app.state::<AppState>().start_hidden;
            std::thread::spawn(move || {
                if start_hidden {
                    return;
                }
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
        .on_menu_event(|app, event| {
            if event.id() == QUIT_MENU_ID {
                request_quit(app);
            }
        })
        .on_window_event(|window, event| {
            // The main window is gone only when closing it quits ("Run in background" off). The
            // hidden tray panel would otherwise keep the app alive with no way to reopen it.
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
            tray::on_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            set_platform,
            set_port,
            set_bypass_tun,
            console_host,
            status,
            start,
            stop,
            quit,
            start_hidden,
            open_main,
            quit_app,
            set_tray_labels,
            hide_dock,
            set_hide_dock
        ])
        .build(tauri::generate_context!())
        .expect("error while building the FlaCon app")
        .run(|app, event| {
            // Any other exit request while accelerating (closing the window is handled in the UI,
            // Cmd+Q by the menu above): let the UI ask first. Quitting from the Dock terminates
            // the app directly; that's harmless, as acceleration changes nothing on the system.
            match event {
                RunEvent::ExitRequested { api, .. } => {
                    let state = app.state::<AppState>();
                    if !state.quitting.load(Ordering::Acquire) && state.accelerating() {
                        api.prevent_exit();
                        let _ = app.emit("quit-requested", ());
                    }
                }
                // Clicking the Dock icon (or opening the app again) brings a closed window back
                #[cfg(target_os = "macos")]
                RunEvent::Reopen {
                    has_visible_windows: false,
                    ..
                } => show_main(app),
                _ => {}
            }
        });
}
