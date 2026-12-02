//! Normalized agent event model shared by every Monarch component.
//!
//! Agent adapters (Claude Code hooks, Antigravity hooks, the VS Code extension) translate
//! provider-specific payloads into [`AgentEvent`]. Everything downstream — the event engine,
//! storage and the UI — only sees this provider-independent shape.
//!
//! The JSON wire format is a contract with the TypeScript package `@monarch/event-schema`
//! (`packages/event-schema`). Both sides are tested against the same `contract.json` and
//! fixtures, so drift fails CI. See `docs/EVENT_SCHEMA.md`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the wire format. Bump only with a documented migration path.
pub const SCHEMA_VERSION: u16 = 2;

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

impl AgentKind {
    /// The snake_case wire name, as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::Antigravity => "antigravity",
            Self::Vscode => "vscode",
        }
    }

    /// Parses a wire name produced by [`AgentKind::as_str`].
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        [Self::ClaudeCode, Self::Antigravity, Self::Vscode]
            .into_iter()
            .find(|agent| agent.as_str() == value)
    }
}

impl Outcome {
    /// The snake_case wire name, as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
        }
    }

    /// Parses a wire name produced by [`Outcome::as_str`].
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        [Self::Success, Self::Failure]
            .into_iter()
            .find(|outcome| outcome.as_str() == value)
    }
}

/// What happened, independent of the agent that reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// An agent session began (or was resumed).
    SessionStarted,
    /// The agent started a unit of work, such as running a tool.
    ActivityStarted,
    /// A unit of work finished. `outcome` tells whether it succeeded, when known.
    ActivityCompleted,
    /// The agent is blocked until the user approves an action or answers a question.
    PermissionRequired,
    /// The agent finished the task it was given and is idle.
    TaskCompleted,
    /// The agent reported an error that stopped its current work.
    AgentError,
    /// An agent session ended.
    SessionEnded,
    /// A build run by the agent finished. `outcome` tells whether it succeeded, when known.
    BuildCompleted,
    /// A test run by the agent finished. `outcome` tells whether it passed, when known.
    TestCompleted,
    /// Something was observed that is not a unit of work, such as a saved file or an opened
    /// terminal. Informational: it never changes the session state.
    ActivityNoted,
}

impl EventKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::SessionStarted,
        Self::ActivityStarted,
        Self::ActivityCompleted,
        Self::PermissionRequired,
        Self::TaskCompleted,
        Self::AgentError,
        Self::SessionEnded,
        Self::BuildCompleted,
        Self::TestCompleted,
        Self::ActivityNoted,
    ];

    /// The snake_case wire name, as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionStarted => "session_started",
            Self::ActivityStarted => "activity_started",
            Self::ActivityCompleted => "activity_completed",
            Self::PermissionRequired => "permission_required",
            Self::TaskCompleted => "task_completed",
            Self::AgentError => "agent_error",
            Self::SessionEnded => "session_ended",
            Self::BuildCompleted => "build_completed",
            Self::TestCompleted => "test_completed",
            Self::ActivityNoted => "activity_noted",
        }
    }

    /// Parses a wire name produced by [`EventKind::as_str`].
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }

    /// Whether an event of this kind may carry an [`Outcome`].
    #[must_use]
    pub const fn accepts_outcome(self) -> bool {
        matches!(
            self,
            Self::ActivityCompleted | Self::BuildCompleted | Self::TestCompleted
        )
    }
}

/// Result of a completed activity, build or test run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Failure,
}

/// Lifecycle state of an agent session, derived by the event engine from the events it
/// receives. It is part of the wire contract because the UI receives it over WebSocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Monarch saw activity from a session whose start it did not observe.
    Detected,
    /// The session started; the agent has not begun any work yet.
    Starting,
    /// The agent is working.
    Running,
    /// The agent is blocked until the user responds.
    WaitingForInput,
    /// The agent finished its task (the session may continue with a new task).
    Completed,
    /// The agent reported an error.
    Failed,
    /// The session ended while the agent was still working or waiting for the user.
    Interrupted,
    /// Monarch stopped hearing from a session that had not ended.
    Disconnected,
}

impl SessionState {
    /// Every state, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::Detected,
        Self::Starting,
        Self::Running,
        Self::WaitingForInput,
        Self::Completed,
        Self::Failed,
        Self::Interrupted,
        Self::Disconnected,
    ];

    /// The snake_case wire name, as stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detected => "detected",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::WaitingForInput => "waiting_for_input",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
            Self::Disconnected => "disconnected",
        }
    }

    /// Parses a wire name produced by [`SessionState::as_str`].
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == value)
    }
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
    /// Tool name for `activity_started` / `activity_completed` events, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// Short human-readable description. Never the full prompt or tool output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Result of `activity_completed`, `build_completed` and `test_completed` events, if known.
    /// Not allowed on other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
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
    #[error("field `outcome` is not allowed on `{kind}` events")]
    UnexpectedOutcome { kind: &'static str },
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
        if self.outcome.is_some() && !self.kind.accepts_outcome() {
            return Err(ValidationError::UnexpectedOutcome {
                kind: self.kind.as_str(),
            });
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
            kind: EventKind::ActivityStarted,
            occurred_at_ms: 1_764_547_200_000,
            workspace: Some("C:\\projects\\demo".into()),
            tool_name: Some("Bash".into()),
            summary: Some("Running tests\nin watch mode".into()),
            outcome: None,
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

    #[test]
    fn outcome_is_only_allowed_on_completion_kinds() {
        for kind in [
            EventKind::ActivityCompleted,
            EventKind::BuildCompleted,
            EventKind::TestCompleted,
        ] {
            let event = AgentEvent {
                kind,
                outcome: Some(Outcome::Failure),
                ..valid_event()
            };
            assert_eq!(event.validate(), Ok(()), "{kind:?}");
        }

        let event = AgentEvent {
            kind: EventKind::SessionStarted,
            outcome: Some(Outcome::Success),
            ..valid_event()
        };
        assert_eq!(
            event.validate(),
            Err(ValidationError::UnexpectedOutcome {
                kind: "session_started"
            })
        );
    }

    #[test]
    fn wire_names_round_trip() {
        for state in SessionState::ALL {
            assert_eq!(SessionState::from_wire(state.as_str()), Some(state));
        }
        assert_eq!(SessionState::from_wire("RUNNING"), None);
        for kind in EventKind::ALL {
            assert_eq!(EventKind::from_wire(kind.as_str()), Some(kind));
        }
        for agent in [
            AgentKind::ClaudeCode,
            AgentKind::Antigravity,
            AgentKind::Vscode,
        ] {
            assert_eq!(AgentKind::from_wire(agent.as_str()), Some(agent));
        }
        for outcome in [Outcome::Success, Outcome::Failure] {
            assert_eq!(Outcome::from_wire(outcome.as_str()), Some(outcome));
        }
    }
}
