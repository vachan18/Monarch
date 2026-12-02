//! Tauri commands callable from the frontend.
//!
//! Every command must also be listed in `build.rs` (which generates its `allow-*` permission)
//! and granted to specific windows in `capabilities/`. Commands not granted to a window are
//! rejected by Tauri before they run.

use monarch_claude_code::status::ConnectorStatus;
use monarch_storage::Database;
use serde::{Serialize, Serializer};
use tauri::{AppHandle, State};

use crate::actions::{self, ActionError, SettingsView};
use crate::connectors::{ClaudeCodeConnector, ConnectorError, Connectors};
use crate::windows;

/// Errors cross the IPC boundary as plain messages.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Action(#[from] ActionError),
    #[error(transparent)]
    Connector(#[from] ConnectorError),
}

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

fn claude_code(
    connectors: &Connectors,
) -> Result<&std::sync::Arc<ClaudeCodeConnector>, CommandError> {
    connectors.claude_code.as_ref().ok_or_else(|| {
        ConnectorError::Unavailable("the home directory could not be found".to_owned()).into()
    })
}

#[tauri::command]
pub async fn get_claude_code_status(
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<ConnectorStatus, CommandError> {
    Ok(claude_code(&connectors)?.status(&db).await?)
}

/// Installs Monarch's Claude Code hooks (also repairs outdated ones) or removes them.
#[tauri::command]
pub async fn set_claude_code_enabled(
    enabled: bool,
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<ConnectorStatus, CommandError> {
    let connector = claude_code(&connectors)?;
    connector.set_enabled(enabled).await?;
    Ok(connector.status(&db).await?)
}
