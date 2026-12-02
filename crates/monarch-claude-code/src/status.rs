//! Connector health.
//!
//! Three sources describe how the connector is doing:
//!
//! - Claude Code's `settings.json`: are Monarch's hooks installed and current ([`crate::install`])?
//! - the connector directory: how many events are buffered ([`crate::spool`]) and the last
//!   delivery failure, which the hook records and clears on its next success ([`record_error`]),
//! - the event engine's database: when the last Claude Code event arrived (passed in by the
//!   desktop app).
//!
//! [`ConnectorStatus::new`] combines them into one view for the UI.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::install::InstallState;

const LAST_ERROR_FILE: &str = "last-error.json";
/// Longest error message kept.
const MAX_ERROR_CHARS: usize = 200;

/// The most recent delivery failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastError {
    pub at_ms: i64,
    pub message: String,
}

/// Records a delivery failure in the connector directory. Best effort.
pub fn record_error(dir: &Path, at_ms: i64, message: &str) {
    let error = LastError {
        at_ms,
        message: message.chars().take(MAX_ERROR_CHARS).collect(),
    };
    let Ok(contents) = serde_json::to_vec(&error) else {
        return;
    };
    let _ = fs::create_dir_all(dir);
    // Write-then-rename so a reader never sees a partial file. The name is unique per process
    // because hooks run concurrently.
    let temp = dir.join(format!("{LAST_ERROR_FILE}.{}.tmp", std::process::id()));
    if fs::write(&temp, contents).is_ok() && fs::rename(&temp, dir.join(LAST_ERROR_FILE)).is_err() {
        let _ = fs::remove_file(&temp);
    }
}

/// Clears the recorded failure after a successful delivery. Best effort.
pub fn clear_error(dir: &Path) {
    let path = dir.join(LAST_ERROR_FILE);
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

/// The recorded failure, if any.
#[must_use]
pub fn read_error(dir: &Path) -> Option<LastError> {
    let bytes = fs::read(dir.join(LAST_ERROR_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Overall connector health, for the status badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// The integration is turned off.
    Off,
    /// Installed; no Claude Code event has arrived yet.
    Waiting,
    /// Installed and events are arriving.
    Healthy,
    /// Installed, but events are buffered, failing, or hooks are disabled in Claude Code.
    Degraded,
    /// The settings cannot be read or Monarch's hooks are outdated.
    Error,
}

/// Connector status shown in the desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorStatus {
    /// Whether Monarch's hooks are present in Claude Code's settings (possibly outdated).
    pub enabled: bool,
    pub install_state: Option<InstallState>,
    pub health: Health,
    /// One sentence describing `health`.
    pub detail: String,
    pub settings_path: String,
    /// `disableAllHooks` is set in the same settings file.
    pub hooks_disabled_in_claude: bool,
    pub buffered_events: usize,
    pub last_event_at_ms: Option<i64>,
    pub last_error: Option<LastError>,
}

/// Inputs to [`ConnectorStatus::new`].
#[derive(Debug, Clone)]
pub struct StatusInputs {
    pub settings_path: String,
    /// The installation state, or why the settings could not be read.
    pub install: Result<(InstallState, bool), String>,
    pub buffered_events: usize,
    pub last_event_at_ms: Option<i64>,
    pub last_error: Option<LastError>,
}

impl ConnectorStatus {
    #[must_use]
    pub fn new(inputs: StatusInputs) -> Self {
        let StatusInputs {
            settings_path,
            install,
            buffered_events,
            last_event_at_ms,
            last_error,
        } = inputs;
        let (install_state, hooks_disabled, settings_error) = match install {
            Ok((state, disabled)) => (Some(state), disabled, None),
            Err(message) => (None, false, Some(message)),
        };

        let (health, detail) = if let Some(message) = settings_error {
            (
                Health::Error,
                format!("Claude Code settings could not be read: {message}"),
            )
        } else {
            match install_state {
                Some(InstallState::NotInstalled) | None => (
                    Health::Off,
                    "Monarch is not receiving Claude Code events.".to_owned(),
                ),
                Some(InstallState::NeedsRepair) => (
                    Health::Error,
                    "Monarch's Claude Code hooks are outdated or incomplete. Repair them to resume monitoring."
                        .to_owned(),
                ),
                Some(InstallState::Installed) if hooks_disabled => (
                    Health::Degraded,
                    "Hooks are installed, but `disableAllHooks` is set in Claude Code settings."
                        .to_owned(),
                ),
                Some(InstallState::Installed) if buffered_events > 0 => (
                    Health::Degraded,
                    format!(
                        "{buffered_events} event{} waiting to be delivered.",
                        if buffered_events == 1 { "" } else { "s" }
                    ),
                ),
                Some(InstallState::Installed) => match (&last_error, last_event_at_ms) {
                    (Some(error), _) => (
                        Health::Degraded,
                        format!("Last delivery failed: {}.", error.message),
                    ),
                    (None, None) => (
                        Health::Waiting,
                        "Hooks installed. Events appear when a Claude Code session starts (restart open sessions)."
                            .to_owned(),
                    ),
                    (None, Some(_)) => (Health::Healthy, "Receiving Claude Code events.".to_owned()),
                },
            }
        };

        Self {
            enabled: matches!(
                install_state,
                Some(InstallState::Installed | InstallState::NeedsRepair)
            ),
            install_state,
            health,
            detail,
            settings_path,
            hooks_disabled_in_claude: hooks_disabled,
            buffered_events,
            last_event_at_ms,
            last_error,
        }
    }
}

/// Reads the connector-directory part of the status: buffered events and the last error.
#[must_use]
pub fn read_local_state(dir: &Path) -> (usize, Option<LastError>) {
    let buffered = crate::spool::Spool::new(dir).len().unwrap_or(0);
    (buffered, read_error(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(install: Result<(InstallState, bool), String>) -> StatusInputs {
        StatusInputs {
            settings_path: "settings.json".to_owned(),
            install,
            buffered_events: 0,
            last_event_at_ms: None,
            last_error: None,
        }
    }

    #[test]
    fn health_follows_installation_and_delivery() {
        let off = ConnectorStatus::new(inputs(Ok((InstallState::NotInstalled, false))));
        assert_eq!((off.enabled, off.health), (false, Health::Off));

        let waiting = ConnectorStatus::new(inputs(Ok((InstallState::Installed, false))));
        assert_eq!((waiting.enabled, waiting.health), (true, Health::Waiting));

        let healthy = ConnectorStatus::new(StatusInputs {
            last_event_at_ms: Some(1),
            ..inputs(Ok((InstallState::Installed, false)))
        });
        assert_eq!(healthy.health, Health::Healthy);

        let buffered = ConnectorStatus::new(StatusInputs {
            buffered_events: 2,
            last_event_at_ms: Some(1),
            ..inputs(Ok((InstallState::Installed, false)))
        });
        assert_eq!(buffered.health, Health::Degraded);
        assert!(buffered.detail.contains("2 events"));

        let failing = ConnectorStatus::new(StatusInputs {
            last_error: Some(LastError {
                at_ms: 2,
                message: "Monarch is not running".to_owned(),
            }),
            last_event_at_ms: Some(1),
            ..inputs(Ok((InstallState::Installed, false)))
        });
        assert_eq!(failing.health, Health::Degraded);

        let disabled = ConnectorStatus::new(inputs(Ok((InstallState::Installed, true))));
        assert_eq!(disabled.health, Health::Degraded);

        let repair = ConnectorStatus::new(inputs(Ok((InstallState::NeedsRepair, false))));
        assert_eq!((repair.enabled, repair.health), (true, Health::Error));

        let unreadable = ConnectorStatus::new(inputs(Err("invalid JSON".to_owned())));
        assert_eq!(
            (unreadable.enabled, unreadable.health),
            (false, Health::Error)
        );
    }

    #[test]
    fn errors_are_recorded_and_cleared() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(read_error(dir.path()), None);
        record_error(dir.path(), 5, &"x".repeat(500));
        let error = read_error(dir.path()).expect("error");
        assert_eq!(error.at_ms, 5);
        assert_eq!(error.message.len(), MAX_ERROR_CHARS);
        clear_error(dir.path());
        assert_eq!(read_error(dir.path()), None);
    }
}
