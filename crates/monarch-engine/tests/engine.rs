//! End-to-end tests of the event engine over real loopback HTTP and WebSocket connections.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use monarch_engine::{AuthToken, EngineConfig, EventEngine, WS_PROTOCOL, WS_TOKEN_PROTOCOL_PREFIX};
use monarch_events::SessionState;
use monarch_storage::Database;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const WAIT: Duration = Duration::from_secs(5);

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after 1970")
            .as_millis(),
    )
    .expect("fits i64")
}

fn test_config() -> EngineConfig {
    EngineConfig {
        port: 0,
        allow_port_fallback: false,
        ..EngineConfig::default()
    }
}

fn event(event_id: &str, session_id: &str, kind: &str) -> Value {
    json!({
        "schemaVersion": 2,
        "eventId": event_id,
        "agent": "claude_code",
        "sessionId": session_id,
        "kind": kind,
        "occurredAtMs": now_ms(),
    })
}

struct Harness {
    engine: Option<EventEngine>,
    db: Database,
    token: AuthToken,
    client: reqwest::Client,
}

impl Harness {
    async fn start(config: EngineConfig) -> Self {
        let db = Database::open_in_memory().await.expect("database");
        Self::start_with(db, AuthToken::generate().expect("token"), config).await
    }

    async fn start_with(db: Database, token: AuthToken, config: EngineConfig) -> Self {
        let engine = EventEngine::start(db.clone(), token.clone(), config)
            .await
            .expect("engine starts");
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(WAIT)
            .build()
            .expect("client");
        Self {
            engine: Some(engine),
            db,
            token,
            client,
        }
    }

    fn engine(&self) -> &EventEngine {
        self.engine.as_ref().expect("engine running")
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.engine().local_addr())
    }

    async fn post_raw(
        &self,
        token: Option<&str>,
        content_type: &str,
        body: impl Into<reqwest::Body>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .post(self.url("/v1/events"))
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .body(body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.expect("request");
        let status = response.status();
        let body = response.bytes().await.expect("body");
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn post(&self, event: &Value) -> (StatusCode, Value) {
        self.post_raw(
            Some(self.token.expose()),
            "application/json",
            serde_json::to_vec(event).expect("json"),
        )
        .await
    }

    async fn post_ok(&self, event: &Value) -> i64 {
        let (status, body) = self.post(event).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["status"], "accepted");
        body["seq"].as_i64().expect("seq")
    }

    fn ws_request(&self, since: Option<i64>) -> tungstenite::handshake::client::Request {
        let query = since.map(|s| format!("?since={s}")).unwrap_or_default();
        format!("ws://{}/v1/ws{query}", self.engine().local_addr())
            .into_client_request()
            .expect("request")
    }

    async fn connect(&self, since: Option<i64>) -> Ws {
        let mut request = self.ws_request(since);
        request.headers_mut().insert(
            "Authorization",
            HeaderValue::from_str(&format!("Bearer {}", self.token.expose())).expect("header"),
        );
        let (ws, _) = tokio_tungstenite::connect_async(request)
            .await
            .expect("WebSocket connects");
        ws
    }

    async fn session_state(&self, session_id: &str) -> SessionState {
        self.db
            .recent_sessions(1000)
            .await
            .expect("sessions")
            .into_iter()
            .find(|s| s.session_id == session_id)
            .expect("session exists")
            .state
    }

    async fn stop(&mut self) {
        if let Some(engine) = self.engine.take() {
            engine.shutdown().await;
        }
    }
}

async fn next_json(ws: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("message before timeout")
            .expect("stream open")
            .expect("valid frame");
        match message {
            Message::Text(text) => return serde_json::from_str(&text).expect("JSON message"),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

fn event_ids(events: &Value) -> Vec<&str> {
    events
        .as_array()
        .expect("array")
        .iter()
        .map(|e| e["eventId"].as_str().expect("eventId"))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Authentication and transport security
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn health_is_public() {
    let mut h = Harness::start(test_config()).await;
    let response = h
        .client
        .get(h.url("/v1/health"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json_value().await;
    assert_eq!(body, json!({"status": "ok", "schemaVersion": 2}));
    h.stop().await;
}

#[tokio::test]
async fn rejects_missing_or_invalid_tokens() {
    let mut h = Harness::start(test_config()).await;
    let body = serde_json::to_vec(&event("e1", "s1", "session_started")).expect("json");
    let wrong = AuthToken::generate().expect("token");

    for token in [None, Some(wrong.expose()), Some("not-a-token"), Some("")] {
        let (status, response) = h.post_raw(token, "application/json", body.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "token {token:?}");
        assert_eq!(response["error"]["code"], "unauthorized");
    }

    // Wrong scheme with the right token.
    let response = h
        .client
        .post(h.url("/v1/events"))
        .header("Authorization", format!("Basic {}", h.token.expose()))
        .header("Content-Type", "application/json")
        .body(body.clone())
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response
            .headers()
            .get("www-authenticate")
            .map(|v| v.as_bytes()),
        Some(&b"Bearer"[..])
    );

    // Nothing was stored.
    assert_eq!(h.db.latest_event_seq().await.expect("seq"), 0);
    h.stop().await;
}

#[tokio::test]
async fn websocket_rejects_missing_or_invalid_tokens() {
    let mut h = Harness::start(test_config()).await;

    let unauthenticated = tokio_tungstenite::connect_async(h.ws_request(None)).await;
    assert_http_status(unauthenticated, 401);

    let mut wrong_protocol = h.ws_request(None);
    wrong_protocol.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        HeaderValue::from_str(&format!(
            "{WS_PROTOCOL}, {WS_TOKEN_PROTOCOL_PREFIX}{}",
            AuthToken::generate().expect("token").expose()
        ))
        .expect("header"),
    );
    assert_http_status(tokio_tungstenite::connect_async(wrong_protocol).await, 401);
    h.stop().await;
}

fn assert_http_status<T: std::fmt::Debug>(result: Result<T, tungstenite::Error>, expected: u16) {
    match result {
        Err(tungstenite::Error::Http(response)) => assert_eq!(response.status().as_u16(), expected),
        other => panic!("expected HTTP {expected}, got {other:?}"),
    }
}

#[tokio::test]
async fn websocket_accepts_the_token_as_a_subprotocol() {
    // Browsers (the Tauri webview) cannot set headers on WebSockets.
    let mut h = Harness::start(test_config()).await;
    let mut request = h.ws_request(None);
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        HeaderValue::from_str(&format!(
            "{WS_PROTOCOL}, {WS_TOKEN_PROTOCOL_PREFIX}{}",
            h.token.expose()
        ))
        .expect("header"),
    );
    let (mut ws, response) = tokio_tungstenite::connect_async(request)
        .await
        .expect("connects");
    // Only the protocol name is echoed back, never the token.
    assert_eq!(
        response
            .headers()
            .get("sec-websocket-protocol")
            .map(|v| v.to_str().expect("ascii")),
        Some(WS_PROTOCOL)
    );
    assert_eq!(next_json(&mut ws).await["type"], "snapshot");
    h.stop().await;
}

#[tokio::test]
async fn rejects_foreign_host_headers() {
    // A DNS-rebinding page reaches 127.0.0.1 under its own host name.
    let mut h = Harness::start(test_config()).await;
    let port = h.engine().local_addr().port();
    for host in [format!("evil.example:{port}"), "127.0.0.1:1".to_owned()] {
        let response = h
            .client
            .get(h.url("/v1/health"))
            .header("Host", host.as_str())
            .send()
            .await
            .expect("request");
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host}");
    }
    let response = h
        .client
        .get(h.url("/v1/health"))
        .header("Host", format!("localhost:{port}"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::OK);
    h.stop().await;
}

#[tokio::test]
async fn service_binds_to_loopback_only() {
    let mut h = Harness::start(test_config()).await;
    assert!(h.engine().local_addr().ip().is_loopback());
    h.stop().await;
}

// ---------------------------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn rejects_malformed_and_invalid_events() {
    let mut h = Harness::start(test_config()).await;
    let token = Some(h.token.expose());

    let unknown_kind = event("e1", "s1", "tool_started");
    let mut unknown_field = event("e1", "s1", "session_started");
    unknown_field["prompt"] = json!("secret");
    let mut missing_field = event("e1", "s1", "session_started");
    missing_field
        .as_object_mut()
        .expect("object")
        .remove("sessionId");
    let mut wrong_type = event("e1", "s1", "session_started");
    wrong_type["occurredAtMs"] = json!("yesterday");
    let mut old_version = event("e1", "s1", "session_started");
    old_version["schemaVersion"] = json!(1);
    let blank_session = event("e1", "   ", "session_started");
    let mut misplaced_outcome = event("e1", "s1", "session_started");
    misplaced_outcome["outcome"] = json!("success");
    let mut control_chars = event("e1", "s1", "activity_started");
    control_chars["toolName"] = json!("Bash\u{7}");

    let cases: Vec<(&str, Vec<u8>, StatusCode, &str)> = vec![
        (
            "not JSON",
            b"{oops".to_vec(),
            StatusCode::BAD_REQUEST,
            "invalid_json",
        ),
        (
            "empty body",
            Vec::new(),
            StatusCode::BAD_REQUEST,
            "invalid_json",
        ),
        (
            "JSON array",
            b"[]".to_vec(),
            StatusCode::BAD_REQUEST,
            "invalid_event",
        ),
        (
            "unknown kind",
            to_vec(&unknown_kind),
            StatusCode::BAD_REQUEST,
            "invalid_event",
        ),
        (
            "unknown field",
            to_vec(&unknown_field),
            StatusCode::BAD_REQUEST,
            "invalid_event",
        ),
        (
            "missing field",
            to_vec(&missing_field),
            StatusCode::BAD_REQUEST,
            "invalid_event",
        ),
        (
            "wrong type",
            to_vec(&wrong_type),
            StatusCode::BAD_REQUEST,
            "invalid_event",
        ),
        (
            "schema v1",
            to_vec(&old_version),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            "blank id",
            to_vec(&blank_session),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            "misplaced outcome",
            to_vec(&misplaced_outcome),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            "control characters",
            to_vec(&control_chars),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
    ];
    for (name, body, status, code) in cases {
        let (actual, response) = h.post_raw(token, "application/json", body).await;
        assert_eq!(actual, status, "{name}: {response}");
        assert_eq!(response["error"]["code"], code, "{name}");
    }

    let (status, response) = h
        .post_raw(
            token,
            "text/plain",
            to_vec(&event("e1", "s1", "session_started")),
        )
        .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(response["error"]["code"], "unsupported_media_type");

    // Charset parameters are fine.
    let (status, _) = h
        .post_raw(
            token,
            "application/json; charset=utf-8",
            to_vec(&event("ok", "s1", "session_started")),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Only the valid event was stored.
    assert_eq!(h.db.events_after(0, 100).await.expect("events").len(), 1);
    h.stop().await;
}

fn to_vec(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).expect("json")
}

#[tokio::test]
async fn rejects_oversized_payloads() {
    let mut h = Harness::start(EngineConfig {
        max_body_bytes: 1024,
        ..test_config()
    })
    .await;
    let mut big = event("e1", "s1", "activity_started");
    big["summary"] = json!("x".repeat(2000));
    let (status, response) = h.post(&big).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response["error"]["code"], "payload_too_large");

    // Without a Content-Length header (chunked), the limit applies while reading.
    let chunks: Vec<Result<Vec<u8>, std::io::Error>> =
        vec![Ok(vec![b' '; 800]), Ok(vec![b' '; 800])];
    let stream = futures_util::stream::iter(chunks);
    let (status, _) = h
        .post_raw(
            Some(h.token.expose()),
            "application/json",
            reqwest::Body::wrap_stream(stream),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    h.stop().await;
}

// ---------------------------------------------------------------------------------------------
// Sessions, projects, deduplication
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn tracks_session_states_and_projects() {
    let mut h = Harness::start(test_config()).await;
    let mut start = event("e1", "s1", "session_started");
    start["workspace"] = json!("C:\\Work\\Monarch\\");
    h.post_ok(&start).await;
    assert_eq!(h.session_state("s1").await, SessionState::Starting);

    let mut tool = event("e2", "s1", "activity_started");
    tool["toolName"] = json!("Bash");
    h.post_ok(&tool).await;
    assert_eq!(h.session_state("s1").await, SessionState::Running);

    h.post_ok(&event("e3", "s1", "permission_required")).await;
    assert_eq!(h.session_state("s1").await, SessionState::WaitingForInput);

    let mut tests = event("e4", "s1", "test_completed");
    tests["outcome"] = json!("failure");
    h.post_ok(&tests).await;
    h.post_ok(&event("e5", "s1", "agent_error")).await;
    assert_eq!(h.session_state("s1").await, SessionState::Failed);

    h.post_ok(&event("e6", "s1", "session_ended")).await;
    assert_eq!(h.session_state("s1").await, SessionState::Failed);

    // A second session in the same project, spelled differently.
    let mut other = event("e7", "s2", "activity_started");
    other["workspace"] = json!("c:/work/monarch");
    h.post_ok(&other).await;

    let projects = h.db.recent_projects(10).await.expect("projects");
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "Monarch");
    let sessions = h.db.recent_sessions(10).await.expect("sessions");
    assert!(
        sessions
            .iter()
            .all(|s| s.project_id == Some(projects[0].id))
    );

    let stored = h.db.events_after(0, 10).await.expect("events");
    assert_eq!(stored[3].outcome, Some(monarch_events::Outcome::Failure));
    h.stop().await;
}

#[tokio::test]
async fn duplicate_events_are_stored_and_broadcast_once() {
    let mut h = Harness::start(test_config()).await;
    let mut ws = h.connect(None).await;
    assert_eq!(next_json(&mut ws).await["type"], "snapshot");

    let first = event("dup-1", "s1", "activity_started");
    let seq = h.post_ok(&first).await;
    let (status, body) = h.post(&first).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"status": "duplicate"}));

    // A redelivery with different content is still the same event.
    let mut changed = first.clone();
    changed["kind"] = json!("agent_error");
    assert_eq!(h.post(&changed).await.1["status"], "duplicate");

    // The same event id from another agent is a different event.
    let mut other_agent = first.clone();
    other_agent["agent"] = json!("vscode");
    let other_seq = h.post_ok(&other_agent).await;

    let message = next_json(&mut ws).await;
    assert_eq!(message["type"], "event");
    assert_eq!(message["event"]["seq"], seq);
    let message = next_json(&mut ws).await;
    assert_eq!(
        message["event"]["seq"], other_seq,
        "the duplicate must not be broadcast"
    );

    assert_eq!(h.db.events_after(0, 10).await.expect("events").len(), 2);
    assert_eq!(h.session_state("s1").await, SessionState::Running);
    h.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_sessions_are_independent() {
    const SESSIONS: usize = 24;
    let mut h = Harness::start(test_config()).await;
    let h_ref = &h;

    // Each session runs its own lifecycle; all sessions submit concurrently.
    let finals = ["completed", "failed", "waiting_for_input", "interrupted"];
    let tasks = (0..SESSIONS).map(|i| async move {
        let session = format!("session-{i}");
        let agent = ["claude_code", "antigravity", "vscode"][i % 3];
        let mut kinds = vec!["session_started", "activity_started", "activity_completed"];
        match finals[i % finals.len()] {
            "completed" => kinds.extend(["task_completed", "session_ended"]),
            "failed" => kinds.push("agent_error"),
            "waiting_for_input" => kinds.push("permission_required"),
            _ => kinds.extend(["activity_started", "session_ended"]),
        }
        let base = now_ms();
        for (n, kind) in kinds.iter().enumerate() {
            let mut e = event(&format!("{session}-{n}"), &session, kind);
            e["agent"] = json!(agent);
            e["occurredAtMs"] = json!(base + i64::try_from(n).expect("small"));
            e["workspace"] = json!(format!("C:\\projects\\p{}", i % 4));
            h_ref.post_ok(&e).await;
        }
    });
    futures_util::future::join_all(tasks).await;

    let sessions = h.db.recent_sessions(100).await.expect("sessions");
    assert_eq!(sessions.len(), SESSIONS);
    for session in &sessions {
        let i: usize = session.session_id["session-".len()..]
            .parse()
            .expect("index");
        let expected = match finals[i % finals.len()] {
            "completed" => SessionState::Completed,
            "failed" => SessionState::Failed,
            "waiting_for_input" => SessionState::WaitingForInput,
            _ => SessionState::Interrupted,
        };
        assert_eq!(session.state, expected, "{}", session.session_id);
    }
    assert_eq!(h.db.recent_projects(100).await.expect("projects").len(), 4);
    h.stop().await;
}

#[tokio::test]
async fn in_process_submissions_share_the_pipeline() {
    let mut h = Harness::start(test_config()).await;
    let mut updates = h.engine().handle().bus().subscribe();
    let event: monarch_events::AgentEvent =
        serde_json::from_value(event("local-1", "s1", "build_completed")).expect("event");
    let outcome = h.engine().handle().submit(event).await.expect("submitted");
    assert!(matches!(
        outcome,
        monarch_engine::SubmitOutcome::Accepted { .. }
    ));
    let update = tokio::time::timeout(WAIT, updates.recv())
        .await
        .expect("update")
        .expect("open");
    assert!(update.seq().is_some());
    h.stop().await;
}

// ---------------------------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn events_and_sessions_survive_a_restart() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("monarch.db");
    let token = AuthToken::generate().expect("token");

    let db = Database::open(&path).await.expect("open");
    let mut h = Harness::start_with(db, token.clone(), test_config()).await;
    h.post_ok(&event("p1", "done", "session_started")).await;
    h.post_ok(&event("p2", "done", "session_ended")).await;
    let running = event("p3", "busy", "activity_started");
    let last_seq = h.post_ok(&running).await;
    h.stop().await;
    h.db.close().await;

    let db = Database::open(&path).await.expect("reopen");
    let mut h = Harness::start_with(db, token, test_config()).await;
    let events = h.db.events_after(0, 10).await.expect("events");
    assert_eq!(
        events
            .iter()
            .map(|e| e.event_id.as_str())
            .collect::<Vec<_>>(),
        ["p1", "p2", "p3"]
    );
    assert_eq!(h.session_state("done").await, SessionState::Completed);
    // Monarch cannot know what happened while it was not running.
    assert_eq!(h.session_state("busy").await, SessionState::Disconnected);

    // Deduplication holds across restarts.
    assert_eq!(h.post(&running).await.1["status"], "duplicate");

    // A reconnecting client resumes from where it left off.
    let mut ws = h.connect(Some(last_seq)).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["reset"], false);
    assert_eq!(snapshot["events"], json!([]));
    h.stop().await;
}

// ---------------------------------------------------------------------------------------------
// WebSocket broadcasting and reconnection
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn websocket_streams_snapshot_then_live_updates() {
    let mut h = Harness::start(test_config()).await;
    h.post_ok(&event("before", "s1", "session_started")).await;

    let mut ws = h.connect(None).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot["schemaVersion"], 2);
    assert_eq!(snapshot["reset"], true);
    assert_eq!(event_ids(&snapshot["events"]), ["before"]);
    assert_eq!(snapshot["sessions"][0]["state"], "starting");

    let mut live = event("live", "s1", "activity_started");
    live["toolName"] = json!("Edit");
    live["workspace"] = json!("/home/dev/repo");
    let seq = h.post_ok(&live).await;
    let message = next_json(&mut ws).await;
    assert_eq!(message["type"], "event");
    assert_eq!(message["event"]["seq"], seq);
    assert_eq!(message["event"]["eventId"], "live");
    assert_eq!(message["session"]["state"], "running");
    assert_eq!(message["session"]["currentTool"], "Edit");
    assert_eq!(message["project"]["name"], "repo");
    h.stop().await;
}

#[tokio::test]
async fn reconnecting_clients_receive_missed_events() {
    let mut h = Harness::start(test_config()).await;
    let mut ws = h.connect(None).await;
    next_json(&mut ws).await;
    let seen = h.post_ok(&event("e1", "s1", "session_started")).await;
    assert_eq!(next_json(&mut ws).await["event"]["seq"], seen);
    ws.close(None).await.expect("close");
    drop(ws);

    // Events arrive while the UI is disconnected.
    h.post_ok(&event("e2", "s1", "activity_started")).await;
    h.post_ok(&event("e3", "s2", "permission_required")).await;

    let mut ws = h.connect(Some(seen)).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["reset"], false);
    assert_eq!(event_ids(&snapshot["events"]), ["e2", "e3"]);
    let states: Vec<(&str, &str)> = snapshot["sessions"]
        .as_array()
        .expect("sessions")
        .iter()
        .map(|s| {
            (
                s["sessionId"].as_str().expect("id"),
                s["state"].as_str().expect("state"),
            )
        })
        .collect();
    assert!(states.contains(&("s1", "running")));
    assert!(states.contains(&("s2", "waiting_for_input")));

    // Live updates continue after the replay without gaps or repeats.
    let next = h.post_ok(&event("e4", "s1", "task_completed")).await;
    let message = next_json(&mut ws).await;
    assert_eq!(message["event"]["seq"], next);
    assert_eq!(message["event"]["eventId"], "e4");
    h.stop().await;
}

#[tokio::test]
async fn reconnect_resets_history_when_the_gap_is_too_large_or_unknown() {
    let mut h = Harness::start(EngineConfig {
        replay_limit: 2,
        ..test_config()
    })
    .await;
    for i in 1..=5 {
        h.post_ok(&event(&format!("e{i}"), "s1", "activity_started"))
            .await;
    }

    // Too many missed events: the latest ones are sent and the client must reset.
    let mut ws = h.connect(Some(0)).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["reset"], true);
    assert_eq!(event_ids(&snapshot["events"]), ["e4", "e5"]);

    // A seq this database never issued (for example, after the data was reset).
    let mut ws = h.connect(Some(999)).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["reset"], true);

    // Within the limit: an exact replay.
    let mut ws = h.connect(Some(3)).await;
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["reset"], false);
    assert_eq!(event_ids(&snapshot["events"]), ["e4", "e5"]);
    h.stop().await;
}

#[tokio::test]
async fn limits_concurrent_websocket_clients() {
    let mut h = Harness::start(EngineConfig {
        max_ws_clients: 1,
        ..test_config()
    })
    .await;
    let mut first = h.connect(None).await;
    next_json(&mut first).await;

    let mut request = h.ws_request(None);
    request.headers_mut().insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {}", h.token.expose())).expect("header"),
    );
    assert_http_status(tokio_tungstenite::connect_async(request).await, 503);

    // The slot is released when the client disconnects.
    first.close(None).await.expect("close");
    drop(first);
    let mut connected = None;
    for _ in 0..50 {
        let mut request = h.ws_request(None);
        request.headers_mut().insert(
            "Authorization",
            HeaderValue::from_str(&format!("Bearer {}", h.token.expose())).expect("header"),
        );
        if let Ok((ws, _)) = tokio_tungstenite::connect_async(request).await {
            connected = Some(ws);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(connected.is_some(), "slot was not released");
    h.stop().await;
}

#[tokio::test]
async fn inactive_sessions_become_disconnected() {
    let mut h = Harness::start(EngineConfig {
        inactivity_timeout: Duration::from_millis(100),
        sweep_interval: Duration::from_millis(25),
        ..test_config()
    })
    .await;
    let mut ws = h.connect(None).await;
    next_json(&mut ws).await;
    h.post_ok(&event("e1", "s1", "activity_started")).await;
    h.post_ok(&event("e2", "s2", "permission_required")).await;
    assert_eq!(next_json(&mut ws).await["type"], "event");
    assert_eq!(next_json(&mut ws).await["type"], "event");

    let message = next_json(&mut ws).await;
    assert_eq!(message["type"], "session_updated");
    assert_eq!(message["session"]["sessionId"], "s1");
    assert_eq!(message["session"]["state"], "disconnected");
    // Waiting for the user is not inactivity.
    assert_eq!(h.session_state("s2").await, SessionState::WaitingForInput);

    // The session recovers when the agent is heard from again.
    h.post_ok(&event("e3", "s1", "activity_started")).await;
    assert_eq!(h.session_state("s1").await, SessionState::Running);
    h.stop().await;
}

#[tokio::test]
async fn old_history_is_deleted_at_startup() {
    const DAY_MS: i64 = 24 * 60 * 60 * 1000;
    let mut h = Harness::start(test_config()).await;
    for (id, days_ago) in [("expired", 93), ("in-range", 91), ("today", 0)] {
        let mut old = event(id, id, "activity_started");
        old["occurredAtMs"] = json!(now_ms() - days_ago * DAY_MS);
        h.post_ok(&old).await;
    }
    h.stop().await;

    let mut h = Harness::start_with(h.db.clone(), h.token.clone(), test_config()).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    let ids = loop {
        let events = h.db.events_after(0, 10).await.expect("events");
        if events.len() < 3 || tokio::time::Instant::now() > deadline {
            break events.into_iter().map(|e| e.event_id).collect::<Vec<_>>();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(ids, ["in-range", "today"]);
    h.stop().await;
}

#[tokio::test]
async fn shutdown_closes_websocket_clients_and_stops_listening() {
    let mut h = Harness::start(test_config()).await;
    let addr = h.engine().local_addr();
    let mut ws = h.connect(None).await;
    next_json(&mut ws).await;

    // An open WebSocket must not hold shutdown up until the stage timeout.
    let started = std::time::Instant::now();
    tokio::time::timeout(WAIT, h.stop())
        .await
        .expect("shutdown completes");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "shutdown took {:?}",
        started.elapsed()
    );
    let frame = tokio::time::timeout(WAIT, ws.next())
        .await
        .expect("close before timeout");
    match frame {
        Some(Ok(Message::Close(Some(frame)))) => assert_eq!(u16::from(frame.code), 1001),
        other => panic!("expected a close frame, got {other:?}"),
    }
    assert!(TcpStream::connect(addr).await.is_err(), "listener closed");
}

#[tokio::test]
async fn unknown_routes_return_json_404() {
    let mut h = Harness::start(test_config()).await;
    let response = h
        .client
        .get(h.url("/v1/nope"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.json_value().await["error"]["code"], "not_found");
    h.stop().await;
}

trait JsonValue {
    async fn json_value(self) -> Value;
}

impl JsonValue for reqwest::Response {
    async fn json_value(self) -> Value {
        serde_json::from_slice(&self.bytes().await.expect("body")).expect("JSON body")
    }
}
