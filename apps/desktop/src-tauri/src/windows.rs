//! Dashboard and floating widget windows.
//!
//! Both windows are created once at startup and then only shown or hidden, so the webviews and
//! background services keep running while the user works in other apps.

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::actions;
use crate::placement::{self, Point, Rect, Size};
use crate::settings::{DesktopSettings, SettingsStore, WidgetPosition};

/// Window labels. They must match `capabilities/*.json`.
pub const DASHBOARD: &str = "main";
pub const WIDGET: &str = "widget";

const WIDGET_WIDTH: f64 = 320.0;
const WIDGET_COLLAPSED_HEIGHT: f64 = 64.0;
const WIDGET_EXPANDED_HEIGHT: f64 = 380.0;
/// Gap between the widget and the screen edge when it is placed automatically (logical px).
const WIDGET_SCREEN_MARGIN: f64 = 16.0;

pub fn create_dashboard<R: Runtime>(app: &AppHandle<R>, visible: bool) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, DASHBOARD, WebviewUrl::App("index.html".into()))
        .title("Monarch")
        .inner_size(1100.0, 720.0)
        .min_inner_size(800.0, 500.0)
        .center()
        .visible(visible)
        .build()?;
    Ok(())
}

pub fn create_widget<R: Runtime>(
    app: &AppHandle<R>,
    settings: &DesktopSettings,
) -> tauri::Result<()> {
    // Built hidden, positioned in physical pixels, then shown: no flash at a default position,
    // and the saved position is exact even on monitors with different scale factors.
    let window = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::App("widget.html".into()))
        .title("Monarch widget")
        .inner_size(WIDGET_WIDTH, widget_height(settings.widget_expanded))
        .decorations(false)
        .transparent(true)
        // The Windows shadow draws a rectangular frame around the rounded widget.
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(settings.widget_always_on_top)
        .focused(false)
        .visible(false)
        .build()?;

    place_widget(&window, settings.widget_position.map(Point::from));
    if settings.widget_visible {
        window.show()?;
    }
    Ok(())
}

/// Event sent to the dashboard window only, asking it to open a session (see `show_session`).
pub const DASHBOARD_NAVIGATE_EVENT: &str = "dashboard-navigate";

/// Longest session key accepted from a webview. Keys are `<agent>:<agent session id>`.
const MAX_SESSION_KEY_LEN: usize = 512;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NavigateRequest<'a> {
    session_id: &'a str,
}

/// A session key from a webview is only forwarded if it is a short, printable string. The
/// dashboard looks it up among the sessions it knows; it is never used as a path or command.
pub fn is_valid_session_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_SESSION_KEY_LEN && !key.chars().any(char::is_control)
}

/// Shows the dashboard on one session (the widget's attention action).
pub fn show_session<R: Runtime>(app: &AppHandle<R>, session_id: &str) {
    // Sent before showing: the dashboard webview stays loaded while hidden, so it navigates
    // first and appears already on the session.
    if let Err(error) = app.emit_to(
        DASHBOARD,
        DASHBOARD_NAVIGATE_EVENT,
        NavigateRequest { session_id },
    ) {
        tracing::warn!(%error, "could not ask the dashboard to open a session");
    }
    show_dashboard(app);
}

/// Shows, restores and focuses the dashboard.
pub fn show_dashboard<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(DASHBOARD) else {
        tracing::error!("dashboard window is missing");
        return;
    };
    let result = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = result {
        tracing::warn!(%error, "could not show the dashboard");
    }
}

pub fn apply_widget_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(WIDGET) else {
        return Ok(());
    };
    if visible {
        // Re-validate the position: monitors may have changed while the widget was hidden.
        place_widget(&window, window.outer_position().ok().map(point_from));
        window.show()
    } else {
        window.hide()
    }
}

pub fn apply_widget_expanded<R: Runtime>(app: &AppHandle<R>, expanded: bool) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(WIDGET) else {
        return Ok(());
    };
    window.set_size(LogicalSize::new(WIDGET_WIDTH, widget_height(expanded)))?;
    // Expanding near a screen edge would push the panel off screen; pull it back.
    place_widget(&window, window.outer_position().ok().map(point_from));
    Ok(())
}

pub fn apply_widget_always_on_top<R: Runtime>(
    app: &AppHandle<R>,
    always_on_top: bool,
) -> tauri::Result<()> {
    match app.get_webview_window(WIDGET) {
        Some(window) => window.set_always_on_top(always_on_top),
        None => Ok(()),
    }
}

/// Global window event handler (registered on the Tauri builder).
pub fn handle_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    match (window.label(), event) {
        // Closing or minimizing the dashboard sends it to the tray; the app keeps running.
        (DASHBOARD, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            hide(window);
        }
        (DASHBOARD, WindowEvent::Resized(_)) if window.is_minimized().unwrap_or(false) => {
            hide(window);
        }
        // Alt+F4 on the widget hides it, exactly like the tray toggle.
        (WIDGET, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            if let Err(error) = actions::set_widget_visible(window.app_handle(), false) {
                tracing::warn!(%error, "could not hide the widget");
            }
        }
        (WIDGET, WindowEvent::Moved(position)) => remember_widget_position(window, *position),
        _ => {}
    }
}

fn remember_widget_position<R: Runtime>(window: &Window<R>, position: PhysicalPosition<i32>) {
    // Ignore moves caused by hiding/minimizing (Windows parks minimized windows at -32000) and
    // by positioning a hidden widget before it is shown.
    let visible = window.is_visible().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(true);
    if !visible || minimized {
        return;
    }
    let store = window.state::<std::sync::Arc<SettingsStore>>();
    store.update(|settings| {
        settings.widget_position = Some(WidgetPosition {
            x: position.x,
            y: position.y,
        });
    });
}

/// Moves the widget to `requested` (or a default corner), keeping it fully on one monitor.
fn place_widget<R: Runtime>(window: &WebviewWindow<R>, requested: Option<Point>) {
    let (Ok(size), Ok(monitors)) = (window.outer_size(), window.available_monitors()) else {
        tracing::warn!("could not read widget size or monitors; keeping the OS position");
        return;
    };
    let primary = window.primary_monitor().ok().flatten();
    let work_areas: Vec<Rect> = monitors.iter().map(|m| rect_from(m.work_area())).collect();
    let scale = primary.as_ref().map_or(1.0, tauri::Monitor::scale_factor);
    let primary_area = primary.as_ref().map(|m| rect_from(m.work_area()));
    // Rounded, non-negative logical-to-physical conversion of a small constant.
    let margin = (WIDGET_SCREEN_MARGIN * scale).round().clamp(0.0, 1024.0) as u32;

    let widget = Size {
        width: size.width,
        height: size.height,
    };
    if let Some(target) =
        placement::resolve_widget_position(requested, widget, &work_areas, primary_area, margin)
        && let Err(error) = window.set_position(PhysicalPosition::new(target.x, target.y))
    {
        tracing::warn!(%error, "could not position the widget");
    }
}

fn hide<R: Runtime>(window: &Window<R>) {
    if let Err(error) = window.hide() {
        tracing::warn!(%error, label = window.label(), "could not hide window");
    }
}

fn widget_height(expanded: bool) -> f64 {
    if expanded {
        WIDGET_EXPANDED_HEIGHT
    } else {
        WIDGET_COLLAPSED_HEIGHT
    }
}

fn point_from(position: PhysicalPosition<i32>) -> Point {
    Point {
        x: position.x,
        y: position.y,
    }
}

fn rect_from(area: &tauri::PhysicalRect<i32, u32>) -> Rect {
    Rect {
        origin: point_from(area.position),
        size: Size {
            width: area.size.width,
            height: area.size.height,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::is_valid_session_key;

    #[test]
    fn accepts_session_keys_built_by_the_dashboard() {
        assert!(is_valid_session_key("claude_code:5f1c-22aa"));
        assert!(is_valid_session_key("vscode:workspace/π"));
    }

    #[test]
    fn rejects_empty_oversized_or_control_character_keys() {
        assert!(!is_valid_session_key(""));
        assert!(!is_valid_session_key(&"a".repeat(513)));
        assert!(!is_valid_session_key("claude_code:abc\n"));
        assert!(!is_valid_session_key("claude_code:\u{0}"));
    }
}
