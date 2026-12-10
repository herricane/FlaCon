//! The menu bar (macOS) / notification area (Windows) / AppIndicator (Linux) icon.
//!
//! Left click opens a small panel next to the icon (the "mini" window: same frontend, compact
//! view) with the start/stop ring and the proxy address. Right click opens a menu: open the main
//! window, start/stop, quit. Linux trays only report menu use, so there the menu is everything.
//!
//! The icon shows whether acceleration is on. Menu labels come from the frontend, in the language
//! the user picked there.

use std::sync::Mutex;
#[cfg(not(target_os = "linux"))]
use std::time::Duration;
use std::time::Instant;

use serde::Deserialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Window, WindowEvent, Wry};

/// Label of the panel window.
pub const MINI: &str = "mini";
const OPEN_ID: &str = "tray-open";
const TOGGLE_ID: &str = "tray-toggle";
const QUIT_ID: &str = "tray-quit";
/// Panel size, logical pixels (keep in step with the mini view's layout).
#[cfg(not(target_os = "linux"))]
const PANEL: (f64, f64) = (300.0, 380.0);
/// A click on the icon right after the panel hid itself (it lost focus to that very click) closes
/// it rather than opening it again.
#[cfg(not(target_os = "linux"))]
const REOPEN_GUARD: Duration = Duration::from_millis(300);

/// Menu texts in the UI language.
#[derive(Clone, Deserialize)]
pub struct Labels {
    open: String,
    start: String,
    stop: String,
    quit: String,
    /// Tooltip while accelerating.
    on: String,
}

impl Default for Labels {
    fn default() -> Self {
        Self {
            open: "Open FlaCon".into(),
            start: "Start accelerating".into(),
            stop: "Stop accelerating".into(),
            quit: "Quit FlaCon".into(),
            on: "FlaCon: accelerating".into(),
        }
    }
}

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem<Wry>,
    toggle: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    labels: Mutex<Labels>,
    running: Mutex<bool>,
    panel_hidden_at: Mutex<Option<Instant>>,
}

struct Icons;

impl Icons {
    /// macOS draws these as templates, in the menu bar's own colours; elsewhere the app icon is
    /// used, greyed out while acceleration is off.
    fn get(running: bool) -> Image<'static> {
        let bytes: &'static [u8] = match (cfg!(target_os = "macos"), running) {
            (true, false) => include_bytes!("../icons/tray/template-off.png"),
            (true, true) => include_bytes!("../icons/tray/template-on.png"),
            (false, false) => include_bytes!("../icons/tray/color-off.png"),
            (false, true) => include_bytes!("../icons/tray/color-on.png"),
        };
        Image::from_bytes(bytes).expect("tray icons are valid PNGs")
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let labels = Labels::default();
    let open = MenuItem::with_id(app, OPEN_ID, &labels.open, true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, TOGGLE_ID, &labels.start, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT_ID, &labels.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let icon = TrayIconBuilder::with_id("main")
        .icon_templated(Icons::get(false))
        .tooltip("FlaCon")
        .menu(&menu)
        // Left click opens the panel, right click the menu (Linux: always the menu)
        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN_ID => crate::show_main(app),
            TOGGLE_ID => toggle_acceleration(app),
            QUIT_ID => crate::request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button,
                button_state,
                rect,
                ..
            } = event
            else {
                return;
            };
            #[cfg(not(target_os = "linux"))]
            if matches!(button, tauri::tray::MouseButton::Left) {
                if button_state == MouseButtonState::Up {
                    toggle_panel(tray.app_handle(), rect);
                }
                return;
            }
            // The menu opens (on mouse down, swallowing the mouse up). That doesn't take focus
            // from the panel, so close the panel here.
            let _ = (button, button_state, rect);
            hide_panel(tray.app_handle());
        })
        .build(app)?;

    #[cfg(not(target_os = "linux"))]
    create_panel(app)?;

    app.manage(Tray {
        icon,
        open,
        toggle,
        quit,
        labels: Mutex::new(labels),
        running: Mutex::new(false),
        panel_hidden_at: Mutex::new(None),
    });
    Ok(())
}

/// Updates the icon and the start/stop item. Called whenever acceleration starts or stops.
pub fn set_running(app: &AppHandle, running: bool) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    *tray.running.lock().unwrap() = running;
    let _ = tray.icon.set_icon_templated(Some(Icons::get(running)));
    apply_labels(&tray);
}

pub fn set_labels(app: &AppHandle, labels: Labels) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    *tray.labels.lock().unwrap() = labels;
    apply_labels(&tray);
}

fn apply_labels(tray: &Tray) {
    let labels = tray.labels.lock().unwrap().clone();
    let running = *tray.running.lock().unwrap();
    let _ = tray.open.set_text(&labels.open);
    let _ = tray
        .toggle
        .set_text(if running { &labels.stop } else { &labels.start });
    let _ = tray.quit.set_text(&labels.quit);
    let _ = tray.icon.set_tooltip(Some(if running {
        labels.on.as_str()
    } else {
        "FlaCon"
    }));
}

/// Start/stop from the menu. A failed start is shown in the main window.
fn toggle_acceleration(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<crate::AppState>();
        if state.accelerating() {
            crate::stop_session(&app, &state).await;
        } else if let Err(e) = crate::start_session(&app, &state).await {
            crate::show_main(&app);
            let _ = app.emit("start-failed", e);
        }
    });
}

/// Hides the panel when it loses focus, the way menu bar panels do, and keeps it from closing for
/// good (Alt+F4).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MINI {
        return;
    }
    match event {
        WindowEvent::Focused(false) => hide_panel(window.app_handle()),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_panel(window.app_handle());
        }
        _ => {}
    }
}

pub fn hide_panel(app: &AppHandle) {
    let Some(panel) = app.get_webview_window(MINI) else {
        return;
    };
    if panel.is_visible().unwrap_or(false) {
        let _ = panel.hide();
        if let Some(tray) = app.try_state::<Tray>() {
            *tray.panel_hidden_at.lock().unwrap() = Some(Instant::now());
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn create_panel(app: &AppHandle) -> tauri::Result<()> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let builder = WebviewWindowBuilder::new(app, MINI, WebviewUrl::default())
        .title("FlaCon")
        .inner_size(PANEL.0, PANEL.1)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .shadow(true)
        .visible(false)
        .focused(false);
    // A translucent popover with rounded corners, like the system's own menu bar panels
    #[cfg(target_os = "macos")]
    let builder = {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        builder.transparent(true).effects(
            EffectsBuilder::new()
                .effect(Effect::Popover)
                .state(EffectState::Active)
                .radius(12.0)
                .build(),
        )
    };
    builder.build()?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn toggle_panel(app: &AppHandle, icon: tauri::Rect) {
    let Some(panel) = app.get_webview_window(MINI) else {
        return;
    };
    if panel.is_visible().unwrap_or(false) {
        hide_panel(app);
        return;
    }
    if let Some(tray) = app.try_state::<Tray>()
        && tray
            .panel_hidden_at
            .lock()
            .unwrap()
            .is_some_and(|t| t.elapsed() < REOPEN_GUARD)
    {
        return;
    }
    place_panel(app, &panel, icon);
    let _ = panel.show();
    let _ = panel.set_focus();
    let _ = app.emit_to(MINI, "panel-shown", ());
}

/// Puts the panel next to the icon: below it when the icon is at the top of the screen (macOS
/// menu bar), above it when at the bottom (Windows taskbar), kept inside the screen's work area.
#[cfg(not(target_os = "linux"))]
fn place_panel(app: &AppHandle, panel: &tauri::WebviewWindow, icon: tauri::Rect) {
    let scale = panel.scale_factor().unwrap_or(1.0);
    let pos = icon.position.to_physical::<f64>(scale);
    let size = icon.size.to_physical::<f64>(scale);
    let (cx, cy) = (pos.x + size.width / 2.0, pos.y + size.height / 2.0);
    let monitor = app.monitor_from_point(cx, cy).ok().flatten();
    let scale = monitor.as_ref().map_or(scale, |m| m.scale_factor());
    let (w, h) = (PANEL.0 * scale, PANEL.1 * scale);
    let gap = 6.0 * scale;
    let mut x = cx - w / 2.0;
    let mut y = pos.y + size.height + gap;
    if let Some(m) = monitor {
        let area = m.work_area();
        let (ax, ay) = (area.position.x as f64, area.position.y as f64);
        let (aw, ah) = (area.size.width as f64, area.size.height as f64);
        if cy > ay + ah / 2.0 {
            y = pos.y - h - gap;
        }
        x = x.clamp(ax + gap, (ax + aw - w - gap).max(ax + gap));
        y = y.clamp(ay + gap, (ay + ah - h - gap).max(ay + gap));
    }
    let _ = panel.set_position(tauri::PhysicalPosition::new(
        x.round() as i32,
        y.round() as i32,
    ));
}
