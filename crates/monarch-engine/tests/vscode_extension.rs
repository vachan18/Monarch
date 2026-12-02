//! Events produced by the VS Code extension's mapper (`extensions/vscode/fixtures`, generated
//! and checked by `extensions/vscode/src/fixture.test.ts`) replayed through a real event engine
//! over loopback HTTP: every event is accepted, re-sends are de-duplicated, and the sessions end
//! in the states the extension's design promises.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use monarch_engine::{AuthToken, EngineConfig, EventEngine};
use monarch_events::{AgentKind, EventKind, SessionState};
use monarch_storage::Database;
use reqwest::StatusCode;
use serde_json::Value;

/// Planted by the fixture generator in a task name and a sensitive environment variable.
const PLANTED_SECRET: &str = "planted-secret-value-123";

fn fixture() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../extensions/vscode/fixtures/window-sessions.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let Value::Array(events) = serde_json::from_slice(&bytes).expect("fixture is JSON") else {
        panic!("fixture is not an array");
    };
    // Move the fixed fixture timestamps to the recent past, keeping their order and spacing,
    // so the engine treats them as live events.
    let now = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_millis(),
    )
    .expect("fits");
    let first = events[0]["occurredAtMs"].as_i64().expect("timestamp");
    let shift = now - 120_000 - first;
    events
        .into_iter()
        .map(|mut event| {
            let at = event["occurredAtMs"].as_i64().expect("timestamp");
            event["occurredAtMs"] = Value::from(at + shift);
            event
        })
        .collect()
}

struct Harness {
    engine: EventEngine,
    db: Database,
    token: AuthToken,
    client: reqwest::Client,
}

impl Harness {
    async fn start() -> Self {
        let db = Database::open_in_memory().await.expect("database");
        let token = AuthToken::generate().expect("token");
        let config = EngineConfig {
            port: 0,
            allow_port_fallback: false,
            ..EngineConfig::default()
        };
        let engine = EventEngine::start(db.clone(), token.clone(), config)
            .await
            .expect("engine starts");
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("client");
        Self {
            engine,
            db,
            token,
            client,
        }
    }

    async fn post(&self, event: &Value) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("http://{}/v1/events", self.engine.local_addr()))
            .bearer_auth(self.token.expose())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(serde_json::to_vec(event).expect("json"))
            .send()
            .await
            .expect("request");
        let status = response.status();
        let body = response.bytes().await.expect("body");
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn state(&self, session_id: &str) -> SessionState {
        self.db
            .recent_sessions(100)
            .await
            .expect("sessions")
            .into_iter()
            .find(|s| s.agent == AgentKind::Vscode && s.session_id == session_id)
            .unwrap_or_else(|| panic!("session {session_id} exists"))
            .state
    }
}

#[tokio::test]
async fn extension_events_drive_the_promised_session_states() {
    let h = Harness::start().await;
    let events = fixture();

    let mut window_a_states = Vec::new();
    for event in &events {
        let (status, body) = h.post(event).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{event}: {body}");
        if event["sessionId"] == "vscode-window-a" {
            window_a_states.push((
                event["eventId"].as_str().expect("id").to_owned(),
                h.state("vscode-window-a").await,
            ));
        }
    }

    // Window A: idle right after opening, running only while work runs, and noted activity
    // (terminal, save) never changes the state.
    let expected = [
        ("vsc-fixture-01", SessionState::Starting), // window opened
        ("vsc-fixture-02", SessionState::Completed), // idle
        ("vsc-fixture-03", SessionState::Completed), // terminal opened (noted)
        ("vsc-fixture-04", SessionState::Running),  // command started
        ("vsc-fixture-05", SessionState::Running),  // command failed
        ("vsc-fixture-06", SessionState::Completed), // idle
        ("vsc-fixture-07", SessionState::Running),  // build task started
        ("vsc-fixture-08", SessionState::Running),  // task finished
        ("vsc-fixture-09", SessionState::Running),  // build_completed (informational)
        ("vsc-fixture-10", SessionState::Completed), // idle
        ("vsc-fixture-11", SessionState::Completed), // file saved (noted)
    ];
    for ((id, state), (expected_id, expected_state)) in window_a_states.iter().zip(expected) {
        assert_eq!(id, expected_id);
        assert_eq!(*state, expected_state, "after {id}");
    }
    // Closed while idle: completed, not interrupted.
    assert_eq!(h.state("vscode-window-a").await, SessionState::Completed);
    // Closed while a test task was running: interrupted.
    assert_eq!(h.state("vscode-window-b").await, SessionState::Interrupted);
    // Copilot's own session followed its reported statuses.
    assert_eq!(
        h.state("vscode-copilot-window-a").await,
        SessionState::Completed
    );

    // Re-sending everything (buffered retries) stores nothing twice.
    for event in &events {
        let (status, body) = h.post(event).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["status"], "duplicate");
    }

    let stored = h.db.recent_events(1000).await.expect("events");
    assert_eq!(stored.len(), events.len());
    assert!(stored.iter().any(|e| e.kind == EventKind::ActivityNoted));
    for event in &stored {
        let summary = event.summary.as_deref().unwrap_or_default();
        assert!(!summary.contains(PLANTED_SECRET), "{summary}");
    }
}
