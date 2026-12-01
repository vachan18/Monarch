//! Normalized agent event model shared by every DevPulse component.
//!
//! Agent adapters (Claude Code hooks, Antigravity hooks, the VS Code extension) translate
//! provider-specific payloads into [`AgentEvent`]. Everything downstream — the event engine,
//! storage and the UI — only sees this provider-independent shape.
//!
//! The JSON wire format is a contract with the TypeScript package `@devpulse/event-schema`
//! (`packages/event-schema`). Both sides are tested against the same `contract.json` and
//! fixtures, so drift fails CI. See `docs/EVENT_SCHEMA.md`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the wire format. Bump only with a documented migration path.
pub const SCHEMA_VERSION: u16 = 1;

/// Maximum length in bytes of `eventId` and `sessionId`.
pub const MAX_ID_LEN: usize = 128;
/// Maximum length in bytes of `toolName`.
pub const MAX_TOOL_NAME_LEN: usize = 128;
/// Maximum length in bytes of `summary`.
pub const MAX_SUMMARY_LEN: usize = 1024;
/// Maximum length in bytes of `workspace`.
pub const MAX_WORKSPACE_LEN: usize = 1024;

/// The coding agent that produced an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    ClaudeCode,
    Antigravity,
    Vscode,
}

/// What happened, independent of the agent that reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// An agent session began.
    SessionStarted,
    /// An agent session ended.
    SessionEnded,
    /// The user submitted a prompt to the agent.
    PromptSubmitted,
    /// The agent started running a tool.
    ToolStarted,
    /// A tool run finished (successfully or not).
    ToolCompleted,
    /// The agent needs the user's attention (for example, a permission prompt).
    Notification,
    /// The agent finished responding and is waiting for the user.
    TurnCompleted,
}

/// A single normalized event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentEvent {
    /// Must equal [`SCHEMA_VERSION`].
    pub schema_version: u16,
    /// Adapter-assigned identifier, unique per agent. Used to drop duplicate deliveries.
    pub event_id: String,
    pub agent: AgentKind,
    /// Agent-provided session identifier, unique per agent.
    pub session_id: String,
    pub kind: EventKind,
    /// When the event happened, in Unix epoch milliseconds (UTC).
    pub occurred_at_ms: i64,
    /// Workspace or project path the session runs in, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// Tool name for `tool_started` / `tool_completed` events, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// Short human-readable description. Never the full prompt or tool output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// Why an event was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("unsupported schema version {found} (expected {SCHEMA_VERSION})")]
    UnsupportedSchemaVersion { found: u16 },
    #[error("field `{field}` must not be empty")]
    Empty { field: &'static str },
    #[error("field `{field}` exceeds {max} bytes")]
    TooLong { field: &'static str, max: usize },
    #[error("field `{field}` must not contain control characters")]
    ControlCharacters { field: &'static str },
    #[error("field `occurredAtMs` must be a positive Unix timestamp in milliseconds")]
    InvalidTimestamp,
}

impl AgentEvent {
    /// Checks invariants that the type system cannot express.
    ///
    /// Adapters and the ingestion endpoint must call this before an event is processed.
    ///
    /// # Errors
    ///
    /// Returns the first [`ValidationError`] found.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ValidationError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.occurred_at_ms <= 0 {
            return Err(ValidationError::InvalidTimestamp);
        }
        validate_identifier("eventId", &self.event_id, MAX_ID_LEN)?;
        validate_identifier("sessionId", &self.session_id, MAX_ID_LEN)?;
        if let Some(tool_name) = &self.tool_name {
            validate_identifier("toolName", tool_name, MAX_TOOL_NAME_LEN)?;
        }
        if let Some(workspace) = &self.workspace {
            validate_identifier("workspace", workspace, MAX_WORKSPACE_LEN)?;
        }
        if let Some(summary) = &self.summary {
            validate_length("summary", summary, MAX_SUMMARY_LEN)?;
        }
        Ok(())
    }
}

/// Single-line values: non-blank, bounded, no control characters.
fn validate_identifier(
    field: &'static str,
    value: &str,
    max: usize,
) -> Result<(), ValidationError> {
    if value.trim().is_empty() {
        return Err(ValidationError::Empty { field });
    }
    validate_length(field, value, max)?;
    if value.chars().any(char::is_control) {
        return Err(ValidationError::ControlCharacters { field });
    }
    Ok(())
}

fn validate_length(field: &'static str, value: &str, max: usize) -> Result<(), ValidationError> {
    if value.len() > max {
        return Err(ValidationError::TooLong { field, max });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_event() -> AgentEvent {
        AgentEvent {
            schema_version: SCHEMA_VERSION,
            event_id: "evt-1".into(),
            agent: AgentKind::ClaudeCode,
            session_id: "session-1".into(),
            kind: EventKind::ToolStarted,
            occurred_at_ms: 1_764_547_200_000,
            workspace: Some("C:\\projects\\demo".into()),
            tool_name: Some("Bash".into()),
            summary: Some("Running tests\nin watch mode".into()),
        }
    }

    #[test]
    fn accepts_valid_event() {
        assert_eq!(valid_event().validate(), Ok(()));
    }

    #[test]
    fn accepts_minimal_event() {
        let event = AgentEvent {
            workspace: None,
            tool_name: None,
            summary: None,
            ..valid_event()
        };
        assert_eq!(event.validate(), Ok(()));
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let event = AgentEvent {
            schema_version: SCHEMA_VERSION + 1,
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::UnsupportedSchemaVersion {
                found: SCHEMA_VERSION + 1
            })
        );
    }

    #[test]
    fn rejects_blank_identifiers() {
        let event = AgentEvent {
            session_id: "   ".into(),
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::Empty { field: "sessionId" })
        );
    }

    #[test]
    fn rejects_oversized_fields() {
        let event = AgentEvent {
            event_id: "x".repeat(MAX_ID_LEN + 1),
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::TooLong {
                field: "eventId",
                max: MAX_ID_LEN
            })
        );

        let event = AgentEvent {
            summary: Some("x".repeat(MAX_SUMMARY_LEN + 1)),
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::TooLong {
                field: "summary",
                max: MAX_SUMMARY_LEN
            })
        );
    }

    #[test]
    fn length_limit_is_inclusive() {
        let event = AgentEvent {
            event_id: "x".repeat(MAX_ID_LEN),
            ..valid_event()
        };
        assert_eq!(event.validate(), Ok(()));
    }

    #[test]
    fn rejects_control_characters_in_identifiers() {
        let event = AgentEvent {
            tool_name: Some("Bash\u{1b}[31m".into()),
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::ControlCharacters { field: "toolName" })
        );
    }

    #[test]
    fn rejects_non_positive_timestamp() {
        let event = AgentEvent {
            occurred_at_ms: 0,
            ..valid_event()
        };
        assert_eq!(event.validate(), Err(ValidationError::InvalidTimestamp));
    }
}
