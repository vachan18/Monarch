//! System tray icon and menu.

use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use crate::actions::{self, ActionError, SettingsView};
use crate::windows;

const TRAY_ID: &str = "devpulse";
const OPEN_DASHBOARD: &str = "open-dashboard";
const TOGGLE_WIDGET: &str = "toggle-widget";
const TOGGLE_ALWAYS_ON_TOP: &str = "toggle-always-on-top";
const TOGGLE_NOTIFICATIONS: &str = "toggle-notifications";
const TOGGLE_LAUNCH_ON_STARTUP: &str = "toggle-launch-on-startup";
const EXIT: &str = "exit";

/// Check items whose state is re-synced from the settings after every change.
struct TrayChecks<R: Runtime> {
    widget: CheckMenuItem<R>,
    always_on_top: CheckMenuItem<R>,
    notifications: CheckMenuItem<R>,
    launch_on_startup: CheckMenuItem<R>,
}

pub fn create<R: Runtime>(app: &AppHandle<R>, view: &SettingsView) -> tauri::Result<()> {
    let check = |id: &str, text: &str, checked: bool| {
        CheckMenuItem::with_id(app, id, text, true, checked, None::<&str>)
    };
    let checks = TrayChecks {
        widget: check(TOGGLE_WIDGET, "Show floating widget", view.widget_visible)?,
        always_on_top: check(
            TOGGLE_ALWAYS_ON_TOP,
            "Widget always on top",
            view.widget_always_on_top,
        )?,
        notifications: check(
            TOGGLE_NOTIFICATIONS,
            "Enable notifications",
            view.notifications_enabled,
        )?,
        launch_on_startup: check(
            TOGGLE_LAUNCH_ON_STARTUP,
            "Launch on Windows startup",
            view.launch_on_startup,
        )?,
    };
    let open = MenuItem::with_id(app, OPEN_DASHBOARD, "Open dashboard", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, EXIT, "Exit DevPulse AI", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &checks.widget,
            &checks.always_on_top,
            &checks.notifications,
            &checks.launch_on_startup,
            &PredefinedMenuItem::separator(app)?,
            &exit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("DevPulse AI")
        .menu(&menu)
        // Left click opens the dashboard; right click opens the menu.
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(handle_tray_event);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    app.manage(checks);
    Ok(())
}

/// Updates the check marks to match `view`.
pub fn sync<R: Runtime>(app: &AppHandle<R>, view: &SettingsView) {
    let Some(checks) = app.try_state::<TrayChecks<R>>() else {
        return; // Tray not created yet (startup).
    };
    let results = [
        checks.widget.set_checked(view.widget_visible),
        checks.always_on_top.set_checked(view.widget_always_on_top),
        checks.notifications.set_checked(view.notifications_enabled),
        checks.launch_on_startup.set_checked(view.launch_on_startup),
    ];
    if let Some(error) = results.into_iter().find_map(Result::err) {
        tracing::warn!(%error, "could not update the tray menu");
    }
}

fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    // Toggles are computed from the stored settings, not from the menu item: Windows flips a
    // check item's state on click, and the settings are the single source of truth.
    let current = actions::settings_view(app);
    let result: Result<(), ActionError> = match event.id().0.as_str() {
        OPEN_DASHBOARD => {
            windows::show_dashboard(app);
            Ok(())
        }
        TOGGLE_WIDGET => actions::set_widget_visible(app, !current.widget_visible).map(drop),
        TOGGLE_ALWAYS_ON_TOP => {
            actions::set_widget_always_on_top(app, !current.widget_always_on_top).map(drop)
        }
        TOGGLE_NOTIFICATIONS => {
            actions::set_notifications_enabled(app, !current.notifications_enabled);
            Ok(())
        }
        TOGGLE_LAUNCH_ON_STARTUP => {
            actions::set_launch_on_startup(app, !current.launch_on_startup).map(drop)
        }
        EXIT => {
            tracing::info!("exit requested from the tray");
            app.exit(0);
            Ok(())
        }
        other => {
            tracing::debug!(id = other, "unknown tray menu item");
            Ok(())
        }
    };
    if let Err(error) = result {
        tracing::warn!(%error, "tray action failed");
        // Restore the check marks Windows already flipped.
        sync(app, &actions::settings_view(app));
    }
}

fn handle_tray_event<R: Runtime>(tray: &TrayIcon<R>, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        windows::show_dashboard(tray.app_handle());
    }
}
