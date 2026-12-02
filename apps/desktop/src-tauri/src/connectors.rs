//! Agent connectors managed from the desktop app: turning the Claude Code and Antigravity
//! integrations on and off, reporting their health, and delivering events buffered while
//! Monarch was not running.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use monarch_antigravity::install as antigravity_install;
use monarch_antigravity::status as antigravity_status;
use monarch_antigravity::workspaces;
use monarch_claude_code::install::{self, HookCommand};
use monarch_claude_code::status::{self, ConnectorStatus, StatusInputs};
use monarch_engine::{EngineHandle, SubmitError};
use monarch_events::AgentKind;
use monarch_hook_runtime::local_state;
use monarch_hook_runtime::spool::{DrainStep, Spool};
use monarch_storage::Database;

/// Lets Claude Code's configuration directory be relocated, as Claude Code itself does.
const CLAUDE_CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

#[derive(Debug, thiserror::Error)]
pub enum ConnectorError {
    #[error("the {agent} integration is unavailable: {message}")]
    Unavailable {
        agent: &'static str,
        message: String,
    },
    #[error(transparent)]
    Install(#[from] install::InstallError),
    #[error(transparent)]
    AntigravityInstall(#[from] antigravity_install::InstallError),
    #[error(transparent)]
    Workspace(#[from] workspaces::WorkspaceError),
    #[error("the connector task failed: {0}")]
    Task(String),
}

/// Managed state: a connector is `None` if the home directory could not be resolved.
pub struct Connectors {
    pub claude_code: Option<Arc<ClaudeCodeConnector>>,
    pub antigravity: Option<Arc<AntigravityConnector>>,
}

/// The hook command target: this executable.
fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("the Monarch executable could not be located: {error}"))
}

/// When the agent's last event arrived, or `None` (logged) if it cannot be read.
async fn last_event_at_ms(db: &Database, agent: AgentKind) -> Option<i64> {
    match db.last_agent_event_at_ms(agent).await {
        Ok(at) => at,
        Err(error) => {
            tracing::warn!(%error, agent = agent.as_str(), "could not read the last event time");
            None
        }
    }
}

/// Delivers events a connector's hooks buffered while Monarch was not running, in the
/// background.
fn deliver_buffered_events(connector_dir: PathBuf, agent: AgentKind, engine: EngineHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let spool = Spool::new(&connector_dir);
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
                    local_state::clear_error(&connector_dir);
                }
                tracing::info!(
                    agent = agent.as_str(),
                    delivered = summary.removed,
                    remaining = summary.remaining,
                    "delivered buffered events"
                );
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, agent = agent.as_str(), "could not deliver buffered events");
            }
        }
    });
}

/// The Claude Code connector of this installation.
#[derive(Debug)]
pub struct ClaudeCodeConnector {
    settings_path: PathBuf,
    connector_dir: PathBuf,
    /// The hook command pointing at this executable, or why it cannot be built.
    command: Result<HookCommand, String>,
}

impl ClaudeCodeConnector {
    /// `data_dir` is the Monarch data directory; `home_dir` the user's home directory.
    pub fn new(data_dir: &Path, home_dir: &Path) -> Self {
        let config_dir = std::env::var_os(CLAUDE_CONFIG_DIR_VAR)
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute());
        let command = current_exe()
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
            .map_err(|message| ConnectorError::Unavailable {
                agent: "Claude Code",
                message: message.clone(),
            })
    }

    /// Current health. File access runs on a blocking thread.
    pub async fn status(
        self: &Arc<Self>,
        db: &Database,
    ) -> Result<ConnectorStatus, ConnectorError> {
        let last_event_at_ms = last_event_at_ms(db, AgentKind::ClaudeCode).await;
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
    pub fn deliver_buffered_events(&self, engine: EngineHandle) {
        deliver_buffered_events(self.connector_dir.clone(), AgentKind::ClaudeCode, engine);
    }
}

/// The Antigravity connector of this installation.
#[derive(Debug)]
pub struct AntigravityConnector {
    global_path: PathBuf,
    connector_dir: PathBuf,
    /// The hook command pointing at this executable, or why it cannot be built.
    command: Result<antigravity_install::HookCommand, String>,
}

impl AntigravityConnector {
    /// `data_dir` is the Monarch data directory; `home_dir` the user's home directory.
    pub fn new(data_dir: &Path, home_dir: &Path) -> Self {
        let command = current_exe().and_then(|exe| {
            antigravity_install::HookCommand::new(&exe, data_dir).map_err(|error| error.to_string())
        });
        Self {
            global_path: antigravity_install::global_hooks_path(home_dir),
            connector_dir: monarch_antigravity::connector_dir(data_dir),
            command,
        }
    }

    fn command(&self) -> Result<&antigravity_install::HookCommand, ConnectorError> {
        self.command
            .as_ref()
            .map_err(|message| ConnectorError::Unavailable {
                agent: "Antigravity",
                message: message.clone(),
            })
    }

    fn inspect(&self, path: &Path) -> antigravity_status::ConfigStatus {
        let inspection = match self.command() {
            Ok(command) => antigravity_install::inspect(path, command).map_err(|e| e.to_string()),
            Err(error) => Err(error.to_string()),
        };
        antigravity_status::ConfigStatus::new(path.display().to_string(), inspection)
    }

    /// Current health of the global file and every configured workspace. File access runs on
    /// a blocking thread.
    pub async fn status(
        self: &Arc<Self>,
        db: &Database,
    ) -> Result<antigravity_status::ConnectorStatus, ConnectorError> {
        let last_event_at_ms = last_event_at_ms(db, AgentKind::Antigravity).await;
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let workspaces = workspaces::load(&this.connector_dir)
                .into_iter()
                .map(|workspace| antigravity_status::WorkspaceStatus {
                    hooks: this.inspect(&antigravity_install::workspace_hooks_path(&workspace)),
                    workspace: workspace.display().to_string(),
                })
                .collect();
            let (buffered_events, last_error) =
                antigravity_status::read_local_state(&this.connector_dir);
            antigravity_status::ConnectorStatus::new(antigravity_status::StatusInputs {
                global: this.inspect(&this.global_path),
                workspaces,
                buffered_events,
                last_event_at_ms,
                last_error,
            })
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))
    }

    /// Installs (or repairs) or removes Monarch's hooks in the global `hooks.json`.
    pub async fn set_enabled(self: &Arc<Self>, enabled: bool) -> Result<(), ConnectorError> {
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let changed = if enabled {
                antigravity_install::install(&this.global_path, this.command()?)?
            } else {
                antigravity_install::uninstall(&this.global_path)?
            };
            tracing::info!(
                enabled,
                changed,
                hooks = %this.global_path.display(),
                "updated the Antigravity integration"
            );
            Ok(())
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))?
    }

    /// Installs (or repairs) Monarch's hooks in a workspace's `.agents/hooks.json` and
    /// remembers the workspace.
    pub async fn add_workspace(self: &Arc<Self>, workspace: String) -> Result<(), ConnectorError> {
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let workspace = workspaces::validate(&workspace)?;
            let path = antigravity_install::workspace_hooks_path(&workspace);
            // Remember first, so a later failure still leaves a diagnosable entry; forget it
            // again if installing fails.
            let added = workspaces::add(&this.connector_dir, &workspace)?;
            if let Err(error) = antigravity_install::install(&path, this.command()?) {
                if added {
                    let _ = workspaces::remove(&this.connector_dir, &workspace);
                }
                return Err(error.into());
            }
            tracing::info!(hooks = %path.display(), "added Antigravity workspace hooks");
            Ok(())
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))?
    }

    /// Removes Monarch's hooks from a configured workspace and forgets it. A workspace whose
    /// folder no longer exists is simply forgotten.
    pub async fn remove_workspace(
        self: &Arc<Self>,
        workspace: String,
    ) -> Result<(), ConnectorError> {
        let this = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            // Only workspaces Monarch configured can be removed through this command.
            let Some(known) = workspaces::load(&this.connector_dir)
                .into_iter()
                .find(|known| workspaces::same_path(known, Path::new(&workspace)))
            else {
                return Ok(());
            };
            if known.is_dir() {
                antigravity_install::uninstall(&antigravity_install::workspace_hooks_path(&known))?;
            }
            workspaces::remove(&this.connector_dir, &known)?;
            tracing::info!(workspace = %known.display(), "removed Antigravity workspace hooks");
            Ok(())
        })
        .await
        .map_err(|error| ConnectorError::Task(error.to_string()))?
    }

    /// Delivers events buffered by hooks while Monarch was not running, in the background.
    pub fn deliver_buffered_events(&self, engine: EngineHandle) {
        deliver_buffered_events(self.connector_dir.clone(), AgentKind::Antigravity, engine);
    }
}
