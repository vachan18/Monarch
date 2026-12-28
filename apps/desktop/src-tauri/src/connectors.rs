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

use crate::config::AppConfig;

/// Lets Claude Code's configuration directory be relocated, as Claude Code itself does.
const CLAUDE_CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

/// `identifier` in `tauri.conf.json`: the name of the default data directory. Inside the app
/// Tauri resolves that directory; the uninstall mode runs without Tauri.
const APP_IDENTIFIER: &str = "com.monarch.desktop";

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

fn claude_settings_path(home_dir: &Path) -> PathBuf {
    let config_dir = std::env::var_os(CLAUDE_CONFIG_DIR_VAR)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute());
    install::settings_path(config_dir.as_deref(), home_dir)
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
        let command = current_exe()
            .and_then(|exe| HookCommand::new(&exe, data_dir).map_err(|error| error.to_string()));
        Self {
            settings_path: claude_settings_path(home_dir),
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
            tracing::info!("added Antigravity workspace hooks");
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
            remove_workspace_hooks(&this.connector_dir, &known)?;
            tracing::info!("removed Antigravity workspace hooks");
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

/// Turns every integration off for the uninstaller, without starting the app. Returns whether
/// all hooks could be removed.
pub fn disconnect_for_uninstall() -> bool {
    let Some(home_dir) = std::env::home_dir() else {
        return false;
    };
    let default_data_dir = std::env::var_os("APPDATA")
        .map(|dir| PathBuf::from(dir).join(APP_IDENTIFIER))
        .unwrap_or_default();
    let data_dir = AppConfig::from_env(default_data_dir.clone())
        .map_or(default_data_dir, |config| config.data_dir);
    remove_all_hooks(
        &claude_settings_path(&home_dir),
        &antigravity_install::global_hooks_path(&home_dir),
        &monarch_antigravity::connector_dir(&data_dir),
    )
    .is_empty()
}

/// Removes Monarch's hooks from Claude Code's settings and from Antigravity's global and
/// workspace files. One failure does not stop the others; the errors are returned.
fn remove_all_hooks(
    claude_settings: &Path,
    antigravity_hooks: &Path,
    antigravity_dir: &Path,
) -> Vec<ConnectorError> {
    let mut errors = Vec::new();
    if let Err(error) = install::uninstall(claude_settings) {
        errors.push(error.into());
    }
    if let Err(error) = antigravity_install::uninstall(antigravity_hooks) {
        errors.push(error.into());
    }
    for workspace in workspaces::load(antigravity_dir) {
        if let Err(error) = remove_workspace_hooks(antigravity_dir, &workspace) {
            errors.push(error);
        }
    }
    errors
}

/// Removes Monarch's hooks from a remembered workspace and forgets it. A workspace whose
/// folder no longer exists is simply forgotten.
fn remove_workspace_hooks(connector_dir: &Path, workspace: &Path) -> Result<(), ConnectorError> {
    if workspace.is_dir() {
        antigravity_install::uninstall(&antigravity_install::workspace_hooks_path(workspace))?;
    }
    workspaces::remove(connector_dir, workspace)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::*;

    struct Setup {
        _temp: tempfile::TempDir,
        claude: PathBuf,
        global: PathBuf,
        connector_dir: PathBuf,
        workspace: PathBuf,
    }

    fn read(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).expect("read")).expect("json")
    }

    /// Both integrations on, each next to a setting or hook of the user's own.
    fn connected() -> Setup {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path();
        let exe = root.join("monarch-desktop.exe");
        let connector_dir = root.join("connector");
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("workspace");
        let claude = root.join("claude.json");
        let global = root.join("hooks.json");
        fs::write(&claude, json!({ "model": "opus" }).to_string()).expect("write");
        fs::write(&global, json!({ "mine": { "enabled": true } }).to_string()).expect("write");

        install::install(&claude, &HookCommand::new(&exe, root).expect("command"))
            .expect("Claude Code hooks");
        let command = antigravity_install::HookCommand::new(&exe, root).expect("command");
        antigravity_install::install(&global, &command).expect("global hooks");
        antigravity_install::install(
            &antigravity_install::workspace_hooks_path(&workspace),
            &command,
        )
        .expect("workspace hooks");
        workspaces::add(&connector_dir, &workspace).expect("remember workspace");
        Setup {
            _temp: temp,
            claude,
            global,
            connector_dir,
            workspace,
        }
    }

    #[test]
    fn remove_all_hooks_leaves_only_the_users_own_configuration() {
        let s = connected();
        let errors = remove_all_hooks(&s.claude, &s.global, &s.connector_dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(read(&s.claude), json!({ "model": "opus" }));
        assert_eq!(read(&s.global), json!({ "mine": { "enabled": true } }));
        assert!(!antigravity_install::workspace_hooks_path(&s.workspace).exists());
        assert!(workspaces::load(&s.connector_dir).is_empty());
    }

    #[test]
    fn remove_all_hooks_continues_after_a_file_it_cannot_change() {
        let s = connected();
        fs::write(&s.claude, "{ not json").expect("write");
        let errors = remove_all_hooks(&s.claude, &s.global, &s.connector_dir);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(fs::read_to_string(&s.claude).expect("read"), "{ not json");
        assert_eq!(read(&s.global), json!({ "mine": { "enabled": true } }));
        assert!(!antigravity_install::workspace_hooks_path(&s.workspace).exists());
    }

    #[test]
    fn app_identifier_matches_the_tauri_configuration() {
        let config: Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(config["identifier"], APP_IDENTIFIER);
    }

    #[test]
    fn remove_all_hooks_does_nothing_when_nothing_is_connected() {
        let temp = tempfile::tempdir().expect("temp dir");
        let path = |name: &str| temp.path().join(name);
        assert!(remove_all_hooks(&path("a.json"), &path("b.json"), &path("dir")).is_empty());
        assert_eq!(fs::read_dir(temp.path()).expect("list").count(), 0);
    }
}
