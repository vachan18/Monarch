//! Tauri commands callable from the frontend.
//!
//! Every command must also be listed in `build.rs` (which generates its `allow-*` permission)
//! and granted to specific windows in `capabilities/`. Commands not granted to a window are
//! rejected by Tauri before they run.

use monarch_antigravity::status::ConnectorStatus as AntigravityStatus;
use monarch_claude_code::status::ConnectorStatus;
use monarch_engine::AuthToken;
use std::sync::Arc;

use monarch_insights::{
    AiProvider, AiStatus, Analytics, InsightPreferences, InsightsError, SummaryReport, SummaryScope,
};
use monarch_notify::{NotificationPreferences, Priority};
use monarch_storage::{Database, NotificationRecord, StorageError};
use serde::{Serialize, Serializer};
use tauri::{AppHandle, State};

use crate::actions::{self, ActionError, SettingsView};
use crate::connectors::{AntigravityConnector, ClaudeCodeConnector, ConnectorError, Connectors};
use crate::insights::{self, Intelligence};
use crate::notifications::elevenlabs::{CloudStatus, KeyError};
use crate::notifications::{self, NotificationService, SystemStatus, VoiceInfo};
use crate::settings::SettingsStore;
use crate::windows;

/// Errors cross the IPC boundary as plain messages.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Action(#[from] ActionError),
    #[error(transparent)]
    Connector(#[from] ConnectorError),
    #[error("could not update the notification history: {0}")]
    Storage(#[from] StorageError),
    #[error("could not save the ElevenLabs API key: {0}")]
    Voice(#[from] KeyError),
    #[error("could not read activity data: {0}")]
    Insights(#[from] InsightsError),
    #[error("could not save the AI API key: {0}")]
    AiKey(#[from] monarch_insights::KeyError),
    #[error("background task failed: {0}")]
    Task(String),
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

/// Shows the dashboard, on `session_id` when given (a session key such as
/// `claude_code:<id>`). An invalid key is ignored and the dashboard still opens.
#[tauri::command]
pub fn show_dashboard(app: AppHandle, session_id: Option<String>) {
    match session_id.as_deref() {
        Some(key) if windows::is_valid_session_key(key) => windows::show_session(&app, key),
        Some(_) => {
            tracing::warn!("ignoring an invalid session key from a webview");
            windows::show_dashboard(&app);
        }
        None => windows::show_dashboard(&app),
    }
}

fn no_home_dir(agent: &'static str) -> CommandError {
    ConnectorError::Unavailable {
        agent,
        message: "the home directory could not be found".to_owned(),
    }
    .into()
}

fn claude_code(
    connectors: &Connectors,
) -> Result<&std::sync::Arc<ClaudeCodeConnector>, CommandError> {
    connectors
        .claude_code
        .as_ref()
        .ok_or_else(|| no_home_dir("Claude Code"))
}

fn antigravity(
    connectors: &Connectors,
) -> Result<&std::sync::Arc<AntigravityConnector>, CommandError> {
    connectors
        .antigravity
        .as_ref()
        .ok_or_else(|| no_home_dir("Antigravity"))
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

#[tauri::command]
pub async fn get_antigravity_status(
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<AntigravityStatus, CommandError> {
    Ok(antigravity(&connectors)?.status(&db).await?)
}

/// Installs Monarch's hooks in Antigravity's global `hooks.json` (also repairs outdated ones)
/// or removes them.
#[tauri::command]
pub async fn set_antigravity_enabled(
    enabled: bool,
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<AntigravityStatus, CommandError> {
    let connector = antigravity(&connectors)?;
    connector.set_enabled(enabled).await?;
    Ok(connector.status(&db).await?)
}

/// Installs (or repairs) Monarch's hooks in `<workspace>/.agents/hooks.json`. The path is
/// validated in the backend: it must be an absolute path to an existing folder.
#[tauri::command]
pub async fn add_antigravity_workspace(
    workspace: String,
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<AntigravityStatus, CommandError> {
    let connector = antigravity(&connectors)?;
    connector.add_workspace(workspace).await?;
    Ok(connector.status(&db).await?)
}

/// Removes Monarch's hooks from a workspace Monarch configured. Other paths are ignored.
#[tauri::command]
pub async fn remove_antigravity_workspace(
    workspace: String,
    connectors: State<'_, Connectors>,
    db: State<'_, Database>,
) -> Result<AntigravityStatus, CommandError> {
    let connector = antigravity(&connectors)?;
    connector.remove_workspace(workspace).await?;
    Ok(connector.status(&db).await?)
}

/// Replaces the notification preferences (priorities, sound, voice, quiet hours, agents).
#[tauri::command]
pub fn set_notification_preferences(
    app: AppHandle,
    preferences: NotificationPreferences,
) -> SettingsView {
    actions::set_notification_preferences(&app, preferences)
}

/// The most recent notifications, newest first.
#[tauri::command]
pub async fn get_notification_history(
    db: State<'_, Database>,
) -> Result<Vec<NotificationRecord>, CommandError> {
    Ok(db.recent_notifications(notifications::LIST_LIMIT).await?)
}

#[tauri::command]
pub async fn set_notification_read(
    app: AppHandle,
    db: State<'_, Database>,
    id: i64,
    read: bool,
) -> Result<(), CommandError> {
    if db
        .set_notification_read(id, read, notifications::now_ms())
        .await?
    {
        notifications::emit_changed(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn mark_all_notifications_read(
    app: AppHandle,
    db: State<'_, Database>,
) -> Result<(), CommandError> {
    if db
        .mark_all_notifications_read(notifications::now_ms())
        .await?
        > 0
    {
        notifications::emit_changed(&app);
    }
    Ok(())
}

/// Removes one notification from the history. It does not answer the agent.
#[tauri::command]
pub async fn dismiss_notification(
    app: AppHandle,
    db: State<'_, Database>,
    id: i64,
) -> Result<(), CommandError> {
    if db.delete_notification(id).await? {
        notifications::emit_changed(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn clear_notifications(
    app: AppHandle,
    db: State<'_, Database>,
) -> Result<(), CommandError> {
    if db.clear_notifications().await? > 0 {
        notifications::emit_changed(&app);
    }
    Ok(())
}

/// Whether Windows currently allows Monarch's notifications and sounds.
#[tauri::command]
pub fn get_notification_system_status(service: State<'_, NotificationService>) -> SystemStatus {
    notifications::system_status(service.app_id())
}

/// Installed Windows speech voices.
#[tauri::command]
pub async fn list_voices() -> Vec<VoiceInfo> {
    tauri::async_runtime::spawn_blocking(notifications::voices)
        .await
        .unwrap_or_default()
}

/// Plays a sample alert for `priority` with the current sound and voice settings.
#[tauri::command]
pub fn test_announcement(
    service: State<'_, NotificationService>,
    store: State<'_, Arc<SettingsStore>>,
    priority: Priority,
) {
    notifications::test_announcement(service.audio(), &store.snapshot().notifications, priority);
}

/// Runs a short blocking call (Credential Manager) off the async runtime.
async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(call)
        .await
        .map_err(|error| CommandError::Task(error.to_string()))
}

/// ElevenLabs status: whether a key is saved (never the key itself) and the last error.
#[tauri::command]
pub async fn get_voice_service_status(
    service: State<'_, NotificationService>,
) -> Result<CloudStatus, CommandError> {
    let cloud = Arc::clone(service.cloud());
    blocking(move || cloud.status()).await
}

/// Saves the ElevenLabs API key in Windows Credential Manager.
#[tauri::command]
pub async fn set_elevenlabs_api_key(
    service: State<'_, NotificationService>,
    api_key: String,
) -> Result<CloudStatus, CommandError> {
    let cloud = Arc::clone(service.cloud());
    Ok(blocking(move || cloud.set_key(&api_key).map(|()| cloud.status())).await??)
}

/// Deletes the ElevenLabs API key from Windows Credential Manager.
#[tauri::command]
pub async fn remove_elevenlabs_api_key(
    service: State<'_, NotificationService>,
) -> Result<CloudStatus, CommandError> {
    let cloud = Arc::clone(service.cloud());
    Ok(blocking(move || cloud.remove_key().map(|()| cloud.status())).await??)
}

/// Saves AI summary preferences (provider, models, limits, what is shared).
#[tauri::command]
pub fn set_insight_preferences(app: AppHandle, preferences: InsightPreferences) -> SettingsView {
    actions::set_insight_preferences(&app, preferences)
}

/// AI status: which providers have a key (never the keys), usage and the last error.
#[tauri::command]
pub async fn get_ai_status(
    intelligence: State<'_, Intelligence>,
    store: State<'_, Arc<SettingsStore>>,
) -> Result<AiStatus, CommandError> {
    let service = Arc::clone(intelligence.service());
    let prefs = store.snapshot().insights;
    blocking(move || service.status(&prefs, insights::clock())).await
}

/// Saves the API key for `provider` in Windows Credential Manager.
#[tauri::command]
pub async fn set_ai_api_key(
    intelligence: State<'_, Intelligence>,
    store: State<'_, Arc<SettingsStore>>,
    provider: AiProvider,
    api_key: String,
) -> Result<AiStatus, CommandError> {
    let service = Arc::clone(intelligence.service());
    let prefs = store.snapshot().insights;
    Ok(blocking(move || {
        service
            .set_key(provider, &api_key)
            .map(|()| service.status(&prefs, insights::clock()))
    })
    .await??)
}

#[tauri::command]
pub async fn remove_ai_api_key(
    intelligence: State<'_, Intelligence>,
    store: State<'_, Arc<SettingsStore>>,
    provider: AiProvider,
) -> Result<AiStatus, CommandError> {
    let service = Arc::clone(intelligence.service());
    let prefs = store.snapshot().insights;
    Ok(blocking(move || {
        service
            .remove_key(provider)
            .map(|()| service.status(&prefs, insights::clock()))
    })
    .await??)
}

/// Local analytics for the `days` days ending today.
#[tauri::command]
pub async fn get_analytics(
    intelligence: State<'_, Intelligence>,
    days: u32,
) -> Result<Analytics, CommandError> {
    Ok(intelligence
        .service()
        .analytics(days, insights::clock())
        .await?)
}

/// Observed facts for `scope`, and an AI summary when `use_ai` and AI is set up.
#[tauri::command]
pub async fn get_summary(
    intelligence: State<'_, Intelligence>,
    store: State<'_, Arc<SettingsStore>>,
    scope: SummaryScope,
    use_ai: bool,
) -> Result<SummaryReport, CommandError> {
    let prefs = store.snapshot().insights;
    Ok(intelligence
        .service()
        .summary(scope, use_ai, &prefs, insights::clock())
        .await?)
}

/// Deletes cached AI summaries. Returns how many were deleted.
#[tauri::command]
pub async fn clear_ai_cache(intelligence: State<'_, Intelligence>) -> Result<u64, CommandError> {
    Ok(intelligence.service().clear_cache().await?)
}

/// Where the running event engine listens. Managed at startup, after the engine is bound.
pub struct EventServiceEndpoint {
    pub port: u16,
    pub token: AuthToken,
}

/// What the UI needs to open the live activity stream (`GET /v1/ws`).
///
/// The token is the same per-install secret adapters read from `event-service.json`; the
/// webview presents it as a WebSocket subprotocol, never in the URL. No `Debug` derive, so it
/// cannot reach a log by accident.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventServiceConnection {
    url: String,
    token: String,
}

impl EventServiceEndpoint {
    pub fn connection(&self) -> EventServiceConnection {
        EventServiceConnection {
            url: format!("ws://127.0.0.1:{}/v1/ws", self.port),
            token: self.token.expose().to_owned(),
        }
    }
}

/// Connection details for the live activity stream (dashboard and widget).
#[tauri::command]
pub fn get_event_service(endpoint: State<'_, EventServiceEndpoint>) -> EventServiceConnection {
    endpoint.connection()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_service_connection_points_at_the_loopback_websocket() {
        let token = AuthToken::generate().expect("token");
        let endpoint = EventServiceEndpoint {
            port: 47821,
            token: token.clone(),
        };
        let json = serde_json::to_value(endpoint.connection()).expect("serialize");
        assert_eq!(json["url"], "ws://127.0.0.1:47821/v1/ws");
        assert_eq!(json["token"], token.expose());
        assert_eq!(json.as_object().map(serde_json::Map::len), Some(2));
    }
}
