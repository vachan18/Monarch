//! Connector health.
//!
//! Sources:
//!
//! - the global `hooks.json` and the `.agents/hooks.json` of every workspace Monarch
//!   configured: is Monarch's entry present, current and enabled ([`crate::install`])?
//! - the connector directory: buffered events and the last delivery failure
//!   (`monarch-hook-runtime::local_state`),
//! - the event engine's database: when the last Antigravity event arrived (passed in by the
//!   desktop app).
//!
//! [`ConnectorStatus::new`] combines them into one view for the UI.

use serde::Serialize;

pub use monarch_hook_runtime::local_state::{LastError, read_local_state};

use crate::install::{Inspection, InstallState};

/// Overall connector health, for the status badge. Same values as the Claude Code connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// No hooks are installed.
    Off,
    /// Installed; no Antigravity event has arrived yet.
    Waiting,
    /// Installed and events are arriving.
    Healthy,
    /// Installed, but events are buffered or failing, hooks are turned off in Antigravity, or
    /// a workspace file cannot be read.
    Degraded,
    /// The global file cannot be read, or Monarch's hooks are outdated somewhere.
    Error,
}

/// One `hooks.json` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigStatus {
    pub path: String,
    /// `None` when the file could not be read (see `error`).
    pub install_state: Option<InstallState>,
    /// Monarch's entry is turned off in Antigravity (`"enabled": false`).
    pub disabled_in_antigravity: bool,
    pub error: Option<String>,
}

impl ConfigStatus {
    /// `inspection` is the file's state, or why it could not be read.
    #[must_use]
    pub fn new(path: String, inspection: Result<Inspection, String>) -> Self {
        match inspection {
            Ok(inspection) => Self {
                path,
                install_state: Some(inspection.state),
                disabled_in_antigravity: inspection.disabled,
                error: None,
            },
            Err(error) => Self {
                path,
                install_state: None,
                disabled_in_antigravity: false,
                error: Some(error),
            },
        }
    }

    fn is(&self, state: InstallState) -> bool {
        self.install_state == Some(state)
    }

    fn is_present(&self) -> bool {
        self.is(InstallState::Installed) || self.is(InstallState::NeedsRepair)
    }
}

/// A workspace Monarch configured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStatus {
    pub workspace: String,
    pub hooks: ConfigStatus,
}

/// Connector status shown in the desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorStatus {
    /// Whether Monarch's hooks are present in the global file (possibly outdated).
    pub enabled: bool,
    pub health: Health,
    /// One sentence describing `health`.
    pub detail: String,
    pub global: ConfigStatus,
    pub workspaces: Vec<WorkspaceStatus>,
    pub buffered_events: usize,
    pub last_event_at_ms: Option<i64>,
    pub last_error: Option<LastError>,
    /// Configuration issues that do not stop monitoring.
    pub warnings: Vec<String>,
}

/// Inputs to [`ConnectorStatus::new`].
#[derive(Debug, Clone)]
pub struct StatusInputs {
    pub global: ConfigStatus,
    pub workspaces: Vec<WorkspaceStatus>,
    pub buffered_events: usize,
    pub last_event_at_ms: Option<i64>,
    pub last_error: Option<LastError>,
}

impl ConnectorStatus {
    #[must_use]
    pub fn new(inputs: StatusInputs) -> Self {
        let StatusInputs {
            global,
            workspaces,
            buffered_events,
            last_event_at_ms,
            last_error,
        } = inputs;
        let all = || std::iter::once(&global).chain(workspaces.iter().map(|w| &w.hooks));
        let any_installed = all().any(ConfigStatus::is_present);
        let unreadable_workspace = workspaces.iter().find(|w| w.hooks.error.is_some());

        let (health, detail) = if let Some(error) = &global.error {
            (
                Health::Error,
                format!("Antigravity's hooks file could not be read: {error}"),
            )
        } else if let Some(config) = all().find(|config| config.is(InstallState::NeedsRepair)) {
            (
                Health::Error,
                format!(
                    "Monarch's hooks in {} are outdated or incomplete. Repair them to resume monitoring.",
                    config.path
                ),
            )
        } else if !any_installed {
            (
                Health::Off,
                "Monarch is not receiving Antigravity events.".to_owned(),
            )
        } else if let Some(workspace) = unreadable_workspace {
            (
                Health::Degraded,
                format!(
                    "The hooks file of {} could not be read: {}",
                    workspace.workspace,
                    workspace.hooks.error.as_deref().unwrap_or_default()
                ),
            )
        } else if all().any(|config| config.is_present() && config.disabled_in_antigravity) {
            (
                Health::Degraded,
                "Monarch's hooks are turned off in Antigravity (Customizations > Hooks)."
                    .to_owned(),
            )
        } else if buffered_events > 0 {
            (
                Health::Degraded,
                format!(
                    "{buffered_events} event{} waiting to be delivered.",
                    if buffered_events == 1 { "" } else { "s" }
                ),
            )
        } else {
            match (&last_error, last_event_at_ms) {
                (Some(error), _) => (
                    Health::Degraded,
                    format!("Last delivery failed: {}.", error.message),
                ),
                (None, None) => (
                    Health::Waiting,
                    "Hooks installed. Events appear when the agent starts its next conversation or turn."
                        .to_owned(),
                ),
                (None, Some(_)) => (Health::Healthy, "Receiving Antigravity events.".to_owned()),
            }
        };

        let mut warnings = Vec::new();
        if global.is_present()
            && workspaces
                .iter()
                .any(|workspace| workspace.hooks.is_present())
        {
            warnings.push(
                "Hooks are configured globally and in a workspace. When Antigravity loads both, model and stop events from that workspace are recorded twice; remove the workspace entry while global monitoring is on."
                    .to_owned(),
            );
        }

        Self {
            enabled: global.is_present(),
            health,
            detail,
            global,
            workspaces,
            buffered_events,
            last_event_at_ms,
            last_error,
            warnings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(state: InstallState, disabled: bool) -> ConfigStatus {
        ConfigStatus::new("hooks.json".to_owned(), Ok(Inspection { state, disabled }))
    }

    fn inputs(global: ConfigStatus) -> StatusInputs {
        StatusInputs {
            global,
            workspaces: Vec::new(),
            buffered_events: 0,
            last_event_at_ms: None,
            last_error: None,
        }
    }

    fn workspace(hooks: ConfigStatus) -> WorkspaceStatus {
        WorkspaceStatus {
            workspace: "C:\\work\\demo".to_owned(),
            hooks,
        }
    }

    #[test]
    fn health_follows_installation_and_delivery() {
        let off = ConnectorStatus::new(inputs(config(InstallState::NotInstalled, false)));
        assert_eq!((off.enabled, off.health), (false, Health::Off));

        let waiting = ConnectorStatus::new(inputs(config(InstallState::Installed, false)));
        assert_eq!((waiting.enabled, waiting.health), (true, Health::Waiting));

        let healthy = ConnectorStatus::new(StatusInputs {
            last_event_at_ms: Some(1),
            ..inputs(config(InstallState::Installed, false))
        });
        assert_eq!(healthy.health, Health::Healthy);
        assert!(healthy.warnings.is_empty());

        let buffered = ConnectorStatus::new(StatusInputs {
            buffered_events: 1,
            ..inputs(config(InstallState::Installed, false))
        });
        assert_eq!(buffered.health, Health::Degraded);
        assert!(buffered.detail.starts_with("1 event waiting"));

        let failing = ConnectorStatus::new(StatusInputs {
            last_error: Some(LastError {
                at_ms: 2,
                message: "Monarch is not running".to_owned(),
            }),
            last_event_at_ms: Some(1),
            ..inputs(config(InstallState::Installed, false))
        });
        assert_eq!(failing.health, Health::Degraded);

        let disabled = ConnectorStatus::new(inputs(config(InstallState::Installed, true)));
        assert_eq!(disabled.health, Health::Degraded);
        assert!(disabled.detail.contains("turned off in Antigravity"));

        let repair = ConnectorStatus::new(inputs(config(InstallState::NeedsRepair, false)));
        assert_eq!((repair.enabled, repair.health), (true, Health::Error));

        let unreadable = ConnectorStatus::new(inputs(ConfigStatus::new(
            "hooks.json".to_owned(),
            Err("invalid JSON".to_owned()),
        )));
        assert_eq!(
            (unreadable.enabled, unreadable.health),
            (false, Health::Error)
        );
    }

    #[test]
    fn workspace_only_installs_count_and_are_diagnosed() {
        let only_workspace = ConnectorStatus::new(StatusInputs {
            workspaces: vec![workspace(config(InstallState::Installed, false))],
            ..inputs(config(InstallState::NotInstalled, false))
        });
        assert_eq!(
            (only_workspace.enabled, only_workspace.health),
            (false, Health::Waiting)
        );

        let outdated = ConnectorStatus::new(StatusInputs {
            workspaces: vec![workspace(ConfigStatus::new(
                "C:\\work\\demo\\.agents\\hooks.json".to_owned(),
                Ok(Inspection {
                    state: InstallState::NeedsRepair,
                    disabled: false,
                }),
            ))],
            ..inputs(config(InstallState::NotInstalled, false))
        });
        assert_eq!(outdated.health, Health::Error);
        assert!(outdated.detail.contains(".agents"));

        let unreadable = ConnectorStatus::new(StatusInputs {
            workspaces: vec![workspace(ConfigStatus::new(
                "x".to_owned(),
                Err("invalid JSON".to_owned()),
            ))],
            ..inputs(config(InstallState::Installed, false))
        });
        assert_eq!(unreadable.health, Health::Degraded);

        let both = ConnectorStatus::new(StatusInputs {
            workspaces: vec![workspace(config(InstallState::Installed, false))],
            ..inputs(config(InstallState::Installed, false))
        });
        assert_eq!(both.warnings.len(), 1);
    }
}
