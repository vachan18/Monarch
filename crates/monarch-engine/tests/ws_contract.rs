//! WebSocket message contract shared with the desktop UI.
//!
//! `packages/event-schema/fixtures/ws-messages.json` is what the engine sends for these
//! updates. The UI's parser is tested against the same file
//! (`apps/desktop/src/data/live/protocol.test.ts`), so renaming or retyping a field on one
//! side without the other fails a test.

use monarch_engine::EngineUpdate;
use monarch_events::{AgentKind, EventKind, Outcome, SessionState};
use monarch_storage::{ProjectRecord, SessionRecord, StoredEvent};
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../packages/event-schema/fixtures/ws-messages.json");

fn updates() -> Vec<EngineUpdate> {
    vec![
        EngineUpdate::Event {
            event: StoredEvent {
                seq: 42,
                agent: AgentKind::ClaudeCode,
                event_id: "3f1c2a9e-0d4b-4c3a-9a51-7c2f8e6b1d20".to_owned(),
                session_id: "session-7d1e".to_owned(),
                kind: EventKind::TestCompleted,
                occurred_at_ms: 1_764_547_200_000,
                received_at_ms: 1_764_547_200_125,
                tool_name: Some("Bash".to_owned()),
                summary: Some("Ran the test suite".to_owned()),
                outcome: Some(Outcome::Failure),
            },
            session: SessionRecord {
                agent: AgentKind::ClaudeCode,
                session_id: "session-7d1e".to_owned(),
                project_id: Some(7),
                workspace: Some(r"C:\projects\demo".to_owned()),
                state: SessionState::Running,
                current_tool: Some("Bash".to_owned()),
                started_at_ms: 1_764_546_000_000,
                last_event_at_ms: 1_764_547_200_000,
                state_changed_at_ms: 1_764_546_100_000,
                ended_at_ms: None,
            },
            project: Some(ProjectRecord {
                id: 7,
                path: r"C:\projects\demo".to_owned(),
                name: "demo".to_owned(),
                first_seen_at_ms: 1_764_546_000_000,
                last_activity_at_ms: 1_764_547_200_000,
            }),
        },
        EngineUpdate::Event {
            event: StoredEvent {
                seq: 43,
                agent: AgentKind::Vscode,
                event_id: "vscode-1".to_owned(),
                session_id: "window-1".to_owned(),
                kind: EventKind::SessionStarted,
                occurred_at_ms: 1_764_547_300_000,
                received_at_ms: 1_764_547_300_010,
                tool_name: None,
                summary: None,
                outcome: None,
            },
            session: SessionRecord {
                agent: AgentKind::Vscode,
                session_id: "window-1".to_owned(),
                project_id: None,
                workspace: None,
                state: SessionState::Starting,
                current_tool: None,
                started_at_ms: 1_764_547_300_000,
                last_event_at_ms: 1_764_547_300_000,
                state_changed_at_ms: 1_764_547_300_000,
                ended_at_ms: None,
            },
            project: None,
        },
        EngineUpdate::SessionUpdated {
            session: SessionRecord {
                agent: AgentKind::Antigravity,
                session_id: "conversation-9".to_owned(),
                project_id: Some(3),
                workspace: Some("/home/dev/site".to_owned()),
                state: SessionState::Interrupted,
                current_tool: None,
                started_at_ms: 1_764_540_000_000,
                last_event_at_ms: 1_764_543_600_000,
                state_changed_at_ms: 1_764_543_600_000,
                ended_at_ms: Some(1_764_543_600_000),
            },
        },
    ]
}

#[test]
fn websocket_updates_serialize_as_the_shared_fixture() {
    let expected: Value = serde_json::from_str(FIXTURE).expect("fixture is JSON");
    let actual = serde_json::to_value(updates()).expect("serialize");
    assert_eq!(actual, expected);
}
