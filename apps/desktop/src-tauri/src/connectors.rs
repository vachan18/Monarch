//! Agent connectors managed from the desktop app: turning the Claude Code integration on and
//! off, reporting its health, and delivering events buffered while Monarch was not running.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use monarch_claude_code::install::{self, HookCommand};
use monarch_claude_code::spool::{DrainStep, Spool};
use monarch_claude_code::status::{self, ConnectorStatus, StatusInputs};
use monarch_engine::{EngineHandle, SubmitError};
use monarch_events::AgentKind;
use monarch_storage::Database;

/// Lets Claude Code's configuration directory be relocated, as Claude Code itself does.
const CLAUDE_CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

#[derive(Debug, thiserror::Error)]
pub enum ConnectorError {
    #[error("the Claude Code integration is unavailable: {0}")]
    Unavailable(String),
    #[error(transparent)]
    Install(#[from] install::InstallError),
    #[error("the connector task failed: {0}")]
    Task(String),
}

/// The Claude Code connector of this installation.
#[derive(Debug)]
pub struct ClaudeCodeConnector {
    settings_path: PathBuf,
    connector_dir: PathBuf,
    /// The hook command pointing at this executable, or why it cannot be built.
    command: Result<HookCommand, String>,
}

/// Managed state: `None` if the home directory could not be resolved.
pub struct Connectors {
    pub claude_code: Option<Arc<ClaudeCodeConnector>>,
}

impl ClaudeCodeConnector {
    /// `data_dir` is the Monarch data directory; `home_dir` the user's home directory.
    pub fn new(data_dir: &Path, home_dir: &Path) -> Self {
        let config_dir = std::env::var_os(CLAUDE_CONFIG_DIR_VAR)
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute());
        let command = std::env::current_exe()
            .map_err(|error| format!("the Monarch executable could not be located: {error}"))
            .and_then(|exe| HookCommand::new(&exe, data_dir).map_err(|error| error.to_string()));
        Self {
            settings_path: install::settings_path(config_dir.as_deref(), home_dir),
            connector_dir: monarch_claude_code::connector_dir(data_dir),
            command,
        }
    }

    fn command(&self) -> Result<&HookCommand, ConnectorError> {
        self.command
            .as_ref()
            .map_err(|message| ConnectorError::Unavailable(message.clone()))
    }

    /// Current health. File access runs on a blocking thread.
    pub async fn status(
        self: &Arc<Self>,
        db: &Database,
    ) -> Result<ConnectorStatus, ConnectorError> {
        let last_event_at_ms = match db.last_agent_event_at_ms(AgentKind::ClaudeCode).await {
            Ok(at) => at,
            Err(error) => {
                tracing::warn!(%error, "could not read the last Claude Code event time");
                None
            }
        };
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let install = match this.command() {
                Ok(command) => {
                    install::inspect(&this.settings_path, command).map_err(|e| e.to_string())
                }
                Err(error) => Err(error.to_string()),
            };
            let (buffered_events, last_error) = status::read_local_state(&this.connector_dir);
            ConnectorStatus::new(StatusInputs {
                settings_path: this.settings_path.display().to_string(),
                install,
                buffered_events,
                last_event_at_ms,
                last_error,
            })
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))
    }

    /// Installs (or repairs) or removes Monarch's hooks in Claude Code's settings.
    pub async fn set_enabled(self: &Arc<Self>, enabled: bool) -> Result<(), ConnectorError> {
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let changed = if enabled {
                install::install(&this.settings_path, this.command()?)?
            } else {
                install::uninstall(&this.settings_path)?
            };
            tracing::info!(
                enabled,
                changed,
                settings = %this.settings_path.display(),
                "updated the Claude Code integration"
            );
            Ok(())
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))?
    }

    /// Delivers events buffered by hooks while Monarch was not running, in the background.
    pub fn deliver_buffered_events(self: &Arc<Self>, engine: EngineHandle) {
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let spool = Spool::new(&this.connector_dir);
            if spool.is_empty() {
                return;
            }
            let result = spool.drain(usize::MAX, true, |event| {
                match tauri::async_runtime::block_on(engine.submit(event.clone())) {
                    // Stored, or can never be stored: either way it leaves the buffer.
                    Ok(_) | Err(SubmitError::Invalid(_)) => DrainStep::Remove,
                    Err(_) => DrainStep::Stop,
                }
            });
            match result {
                Ok(Some(summary)) => {
                    if summary.remaining == 0 {
                        status::clear_error(&this.connector_dir);
                    }
                    tracing::info!(
                        delivered = summary.removed,
                        remaining = summary.remaining,
                        "delivered buffered Claude Code events"
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, "could not deliver buffered Claude Code events");
                }
            }
        });
    }
}
