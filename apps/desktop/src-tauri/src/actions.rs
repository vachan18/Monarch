//! User-facing actions shared by the tray menu and the frontend commands.
//!
//! Each action updates the persisted settings, applies the change to the windows, and then
//! re-syncs the tray check marks and notifies every window, so the tray, dashboard and widget
//! always show the same state no matter where a change came from.

use std::sync::Arc;

use monarch_insights::InsightPreferences;
use monarch_notify::NotificationPreferences;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt as _;

use crate::settings::{DesktopSettings, SettingsStore};
use crate::{tray, windows};

/// Event emitted to all windows whenever a setting changes.
pub const SETTINGS_CHANGED_EVENT: &str = "settings-changed";

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("window operation failed: {0}")]
    Window(#[from] tauri::Error),
    #[error("could not change the Windows startup setting: {0}")]
    Autostart(#[from] tauri_plugin_autostart::Error),
}

/// Settings as shown to the frontend (the widget position stays backend-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub widget_visible: bool,
    pub widget_always_on_top: bool,
    pub widget_expanded: bool,
    pub notifications_enabled: bool,
    pub launch_on_startup: bool,
    pub notifications: NotificationPreferences,
    pub insights: InsightPreferences,
}

impl SettingsView {
    fn new(settings: &DesktopSettings, launch_on_startup: bool) -> Self {
        Self {
            widget_visible: settings.widget_visible,
            widget_always_on_top: settings.widget_always_on_top,
            widget_expanded: settings.widget_expanded,
            notifications_enabled: settings.notifications_enabled,
            launch_on_startup,
            notifications: settings.notifications.clone(),
            insights: settings.insights.clone(),
        }
    }
}

pub fn settings_view<R: Runtime>(app: &AppHandle<R>) -> SettingsView {
    SettingsView::new(&store(app).snapshot(), launch_on_startup(app))
}

pub fn set_widget_visible<R: Runtime>(
    app: &AppHandle<R>,
    visible: bool,
) -> Result<SettingsView, ActionError> {
    windows::apply_widget_visible(app, visible)?;
    Ok(update(app, |s| s.widget_visible = visible))
}

pub fn set_widget_always_on_top<R: Runtime>(
    app: &AppHandle<R>,
    always_on_top: bool,
) -> Result<SettingsView, ActionError> {
    windows::apply_widget_always_on_top(app, always_on_top)?;
    Ok(update(app, |s| s.widget_always_on_top = always_on_top))
}

pub fn set_widget_expanded<R: Runtime>(
    app: &AppHandle<R>,
    expanded: bool,
) -> Result<SettingsView, ActionError> {
    windows::apply_widget_expanded(app, expanded)?;
    Ok(update(app, |s| s.widget_expanded = expanded))
}

pub fn set_notifications_enabled<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> SettingsView {
    update(app, |s| s.notifications_enabled = enabled)
}

/// Replaces the notification preferences. Values are clamped to their valid ranges.
pub fn set_notification_preferences<R: Runtime>(
    app: &AppHandle<R>,
    preferences: NotificationPreferences,
) -> SettingsView {
    let preferences = preferences.sanitized();
    update(app, |s| s.notifications = preferences)
}

/// Registers or removes Monarch in the per-user Windows startup list (`HKCU\...\Run`).
///
/// The OS is the source of truth, not the settings table: the user can also disable the entry
/// in Task Manager, and Monarch must reflect that.
pub fn set_launch_on_startup<R: Runtime>(
    app: &AppHandle<R>,
    enabled: bool,
) -> Result<SettingsView, ActionError> {
    let autostart = app.autolaunch();
    if enabled {
        autostart.enable()?;
    } else {
        autostart.disable()?;
    }
    Ok(update(app, |_| {}))
}

/// Applies `change`, then syncs the tray and broadcasts the result.
pub fn set_insight_preferences<R: Runtime>(
    app: &AppHandle<R>,
    preferences: InsightPreferences,
) -> SettingsView {
    let preferences = preferences.sanitized();
    update(app, |s| s.insights = preferences)
}

fn update<R: Runtime>(
    app: &AppHandle<R>,
    change: impl FnOnce(&mut DesktopSettings),
) -> SettingsView {
    let settings = store(app).update(change);
    let view = SettingsView::new(&settings, launch_on_startup(app));
    tray::sync(app, &view);
    if let Err(error) = app.emit(SETTINGS_CHANGED_EVENT, &view) {
        tracing::warn!(%error, "could not broadcast the settings change");
    }
    view
}

fn launch_on_startup<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.autolaunch().is_enabled().unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read the Windows startup setting");
        false
    })
}

fn store<R: Runtime>(app: &AppHandle<R>) -> tauri::State<'_, Arc<SettingsStore>> {
    app.state::<Arc<SettingsStore>>()
}
