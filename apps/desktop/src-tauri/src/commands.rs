//! Tauri commands callable from the frontend.
//!
//! Every command must also be listed in `build.rs` (which generates its `allow-*` permission)
//! and granted to specific windows in `capabilities/`. Commands not granted to a window are
//! rejected by Tauri before they run.

use serde::{Serialize, Serializer};
use tauri::AppHandle;

use crate::actions::{self, ActionError, SettingsView};
use crate::windows;

/// Errors cross the IPC boundary as plain messages.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct CommandError(#[from] ActionError);

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

type CommandResult = Result<SettingsView, CommandError>;

#[tauri::command]
pub fn get_settings(app: AppHandle) -> SettingsView {
    actions::settings_view(&app)
}

#[tauri::command]
pub fn set_widget_visible(app: AppHandle, visible: bool) -> CommandResult {
    Ok(actions::set_widget_visible(&app, visible)?)
}

#[tauri::command]
pub fn set_widget_expanded(app: AppHandle, expanded: bool) -> CommandResult {
    Ok(actions::set_widget_expanded(&app, expanded)?)
}

#[tauri::command]
pub fn set_widget_always_on_top(app: AppHandle, enabled: bool) -> CommandResult {
    Ok(actions::set_widget_always_on_top(&app, enabled)?)
}

#[tauri::command]
pub fn set_notifications_enabled(app: AppHandle, enabled: bool) -> SettingsView {
    actions::set_notifications_enabled(&app, enabled)
}

#[tauri::command]
pub fn set_launch_on_startup(app: AppHandle, enabled: bool) -> CommandResult {
    Ok(actions::set_launch_on_startup(&app, enabled)?)
}

#[tauri::command]
pub fn show_dashboard(app: AppHandle) {
    windows::show_dashboard(&app);
}
