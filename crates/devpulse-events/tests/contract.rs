//! Cross-language contract tests.
//!
//! `packages/event-schema/contract.json` and the fixtures next to it are the single source of
//! truth shared with the TypeScript package. If either side drifts, these tests (or the
//! TypeScript tests in `packages/event-schema`) fail.

use devpulse_events::{
    AgentEvent, AgentKind, EventKind, MAX_ID_LEN, MAX_SUMMARY_LEN, MAX_TOOL_NAME_LEN,
    MAX_WORKSPACE_LEN, SCHEMA_VERSION,
};
use serde::Deserialize;
use serde_json::Value;

const CONTRACT: &str = include_str!("../../../packages/event-schema/contract.json");
const VALID_EVENT: &str =
    include_str!("../../../packages/event-schema/fixtures/agent-event.valid.json");
const MINIMAL_EVENT: &str =
    include_str!("../../../packages/event-schema/fixtures/agent-event.minimal.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Contract {
    schema_version: u16,
    agent_kinds: Vec<String>,
    event_kinds: Vec<String>,
    limits: Limits,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Limits {
    max_id_length: usize,
    max_tool_name_length: usize,
    max_summary_length: usize,
    max_workspace_length: usize,
}

fn contract() -> Contract {
    serde_json::from_str(CONTRACT).expect("contract.json is valid")
}

/// Every Rust variant. The exhaustive `match` makes adding a variant a compile error here
/// until it is also added to this list (and therefore checked against the contract).
fn all_agent_kinds() -> Vec<AgentKind> {
    let all = vec![
        AgentKind::ClaudeCode,
        AgentKind::Antigravity,
        AgentKind::Vscode,
    ];
    for kind in &all {
        match kind {
            AgentKind::ClaudeCode | AgentKind::Antigravity | AgentKind::Vscode => {}
        }
    }
    all
}

fn all_event_kinds() -> Vec<EventKind> {
    let all = vec![
        EventKind::SessionStarted,
        EventKind::SessionEnded,
        EventKind::PromptSubmitted,
        EventKind::ToolStarted,
        EventKind::ToolCompleted,
        EventKind::Notification,
        EventKind::TurnCompleted,
    ];
    for kind in &all {
        match kind {
            EventKind::SessionStarted
            | EventKind::SessionEnded
            | EventKind::PromptSubmitted
            | EventKind::ToolStarted
            | EventKind::ToolCompleted
            | EventKind::Notification
            | EventKind::TurnCompleted => {}
        }
    }
    all
}

fn wire_names<T: serde::Serialize>(values: &[T]) -> Vec<String> {
    values
        .iter()
        .map(|v| match serde_json::to_value(v).expect("serializable") {
            Value::String(s) => s,
            other => panic!("expected a string, got {other}"),
        })
        .collect()
}

#[test]
fn schema_version_matches_contract() {
    assert_eq!(contract().schema_version, SCHEMA_VERSION);
}

#[test]
fn agent_kinds_match_contract() {
    assert_eq!(wire_names(&all_agent_kinds()), contract().agent_kinds);
}

#[test]
fn event_kinds_match_contract() {
    assert_eq!(wire_names(&all_event_kinds()), contract().event_kinds);
}

#[test]
fn limits_match_contract() {
    let limits = contract().limits;
    assert_eq!(limits.max_id_length, MAX_ID_LEN);
    assert_eq!(limits.max_tool_name_length, MAX_TOOL_NAME_LEN);
    assert_eq!(limits.max_summary_length, MAX_SUMMARY_LEN);
    assert_eq!(limits.max_workspace_length, MAX_WORKSPACE_LEN);
}

#[test]
fn fixtures_deserialize_and_validate() {
    for fixture in [VALID_EVENT, MINIMAL_EVENT] {
        let event: AgentEvent = serde_json::from_str(fixture).expect("fixture deserializes");
        assert_eq!(event.validate(), Ok(()));
    }
}

#[test]
fn serialization_round_trips_to_the_same_json() {
    let event: AgentEvent = serde_json::from_str(VALID_EVENT).expect("fixture deserializes");
    let reserialized = serde_json::to_value(&event).expect("serializable");
    let original: Value = serde_json::from_str(VALID_EVENT).expect("valid JSON");
    assert_eq!(reserialized, original);
}

#[test]
fn rejects_unknown_fields() {
    let mut value: Value = serde_json::from_str(VALID_EVENT).expect("valid JSON");
    value["unexpected"] = Value::Bool(true);
    assert!(serde_json::from_value::<AgentEvent>(value).is_err());
}

#[test]
fn rejects_unknown_agent() {
    let mut value: Value = serde_json::from_str(VALID_EVENT).expect("valid JSON");
    value["agent"] = Value::String("unknown_agent".into());
    assert!(serde_json::from_value::<AgentEvent>(value).is_err());
}
