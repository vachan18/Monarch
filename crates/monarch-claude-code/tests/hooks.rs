//! Representative Claude Code hook payloads (`tests/fixtures`, modeled on the examples in the
//! hooks reference) mapped to events and delivered to a real event engine over loopback HTTP.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use monarch_claude_code::hook::{HookConfig, HookOutcome, handle};
use monarch_claude_code::mapping::{MappingContext, map_hook};
use monarch_claude_code::redact::Redactor;
use monarch_claude_code::spool::Spool;
use monarch_claude_code::{connector_dir, payload, status};
use monarch_engine::{AuthToken, EngineConfig, EventEngine, service_file};
use monarch_events::{AgentEvent, EventKind, Outcome, SessionState};
use monarch_storage::Database;

const SESSION: &str = "5f1c2a9e-0d4b-4c3a-9a51-7c2f8e6b1d20";

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn fixture(name: &str) -> payload::HookInput {
    let bytes = std::fs::read(fixture_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    payload::parse(bytes.as_slice()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_millis(),
    )
    .expect("fits")
}

fn context(now_ms: i64, random_id: &str) -> MappingContext {
    MappingContext {
        now_ms,
        project_dir: None,
        random_id: format!("{random_id:0>32}"),
        redactor: Redactor::default(),
    }
}

/// `(fixture, expected kind, tool, summary, outcome)`; `None` kind means ignored.
type Expectation = (
    &'static str,
    Option<EventKind>,
    Option<&'static str>,
    Option<&'static str>,
    Option<Outcome>,
);

const FIXTURES: [Expectation; 14] = [
    (
        "01-session-start.json",
        Some(EventKind::SessionStarted),
        None,
        Some("Session started"),
        None,
    ),
    (
        "02-user-prompt-submit.json",
        Some(EventKind::ActivityStarted),
        None,
        Some("Prompt submitted"),
        None,
    ),
    (
        "03-pre-tool-use-bash.json",
        Some(EventKind::ActivityStarted),
        Some("Bash"),
        Some("Query the GitHub API with token=[REDACTED]"),
        None,
    ),
    (
        "04-post-tool-use-bash.json",
        Some(EventKind::ActivityCompleted),
        Some("Bash"),
        Some("Query the GitHub API with token=[REDACTED]"),
        Some(Outcome::Success),
    ),
    (
        "05-pre-tool-use-write.json",
        Some(EventKind::ActivityStarted),
        Some("Write"),
        Some("Writing login.ts"),
        None,
    ),
    (
        "06-permission-request.json",
        Some(EventKind::PermissionRequired),
        Some("Write"),
        Some("Needs permission: Writing login.ts"),
        None,
    ),
    (
        "07-notification-permission-prompt.json",
        None,
        None,
        None,
        None,
    ),
    (
        "08-post-tool-use-failure.json",
        Some(EventKind::ActivityCompleted),
        Some("Write"),
        Some("Failed: Writing login.ts"),
        Some(Outcome::Failure),
    ),
    (
        "09-task-completed.json",
        Some(EventKind::ActivityCompleted),
        None,
        Some("Task completed: Reproduce the login bug"),
        Some(Outcome::Success),
    ),
    (
        "10-notification-elicitation.json",
        Some(EventKind::PermissionRequired),
        None,
        Some("Waiting for your input"),
        None,
    ),
    (
        "11-stop.json",
        Some(EventKind::TaskCompleted),
        None,
        Some("Finished responding"),
        None,
    ),
    (
        "12-stop-failure.json",
        Some(EventKind::AgentError),
        None,
        Some("Stopped: rate limit reached"),
        None,
    ),
    ("13-notification-idle.json", None, None, None, None),
    (
        "14-session-end.json",
        Some(EventKind::SessionEnded),
        None,
        Some("Session exited"),
        None,
    ),
];

/// Strings planted in the fixtures that must never reach Monarch.
const PRIVATE_MARKERS: [&str; 5] = ["PRIVATE", "SECRET", "sk-ant", "transcript", ".jsonl"];

fn assert_private_data_absent(text: &str) {
    for marker in PRIVATE_MARKERS {
        assert!(!text.contains(marker), "`{marker}` leaked into: {text}");
    }
}

#[test]
fn fixtures_map_to_the_documented_events() {
    for (index, (name, kind, tool, summary, outcome)) in FIXTURES.into_iter().enumerate() {
        let event = map_hook(
            &fixture(name),
            &context(1_000 + i64::try_from(index).expect("index"), "1"),
        );
        let Some(kind) = kind else {
            assert_eq!(event, None, "{name}");
            continue;
        };
        let event: AgentEvent = event.unwrap_or_else(|| panic!("{name} was ignored"));
        assert_eq!(event.validate(), Ok(()), "{name}");
        assert_eq!(event.kind, kind, "{name}");
        assert_eq!(event.session_id, SESSION, "{name}");
        assert_eq!(event.workspace.as_deref(), Some("C:\\work\\demo"), "{name}");
        assert_eq!(event.tool_name.as_deref(), tool, "{name}");
        assert_eq!(event.summary.as_deref(), summary, "{name}");
        assert_eq!(event.outcome, outcome, "{name}");
        assert_private_data_absent(&serde_json::to_string(&event).expect("json"));
    }
}

struct Service {
    engine: EventEngine,
    db: Database,
}

async fn start_service(data_dir: &Path, db: Option<Database>) -> Service {
    let db = match db {
        Some(db) => db,
        None => Database::open_in_memory().await.expect("database"),
    };
    let token = AuthToken::generate().expect("token");
    let engine = EventEngine::start(
        db.clone(),
        token.clone(),
        EngineConfig {
            port: 0,
            allow_port_fallback: false,
            ..EngineConfig::default()
        },
    )
    .await
    .expect("engine");
    service_file::write_service_file(
        &data_dir.join(service_file::SERVICE_FILE_NAME),
        engine.local_addr().port(),
        &token,
    )
    .expect("service file");
    Service { engine, db }
}

/// Runs one fixture through the blocking hook path, as the hook process would.
async fn run(data_dir: &Path, name: &str, now_ms: i64) -> HookOutcome {
    let input = fixture(name);
    let config = HookConfig::new(data_dir.to_path_buf());
    let ctx = context(now_ms, &now_ms.to_string());
    tokio::task::spawn_blocking(move || handle(&input, &ctx, &config))
        .await
        .expect("hook task")
}

async fn session_state(db: &Database, session_id: &str) -> SessionState {
    db.recent_sessions(50)
        .await
        .expect("sessions")
        .into_iter()
        .find(|session| session.session_id == session_id)
        .unwrap_or_else(|| panic!("session {session_id} missing"))
        .state
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_session_reaches_the_engine() {
    let dir = tempfile::tempdir().expect("tempdir");
    let service = start_service(dir.path(), None).await;
    let base = now_ms();

    for (index, (name, kind, ..)) in FIXTURES.into_iter().enumerate() {
        let outcome = run(
            dir.path(),
            name,
            base + i64::try_from(index).expect("index"),
        )
        .await;
        let expected = if kind.is_some() {
            HookOutcome::Delivered { drained: 0 }
        } else {
            HookOutcome::Ignored
        };
        assert_eq!(outcome, expected, "{name}");

        // The session state follows the hooks.
        let state = match name {
            "01-session-start.json" => Some(SessionState::Starting),
            "03-pre-tool-use-bash.json" => Some(SessionState::Running),
            "06-permission-request.json" => Some(SessionState::WaitingForInput),
            "11-stop.json" => Some(SessionState::Completed),
            "12-stop-failure.json" | "14-session-end.json" => Some(SessionState::Failed),
            _ => None,
        };
        if let Some(state) = state {
            assert_eq!(
                session_state(&service.db, SESSION).await,
                state,
                "after {name}"
            );
        }
    }

    let events = service.db.recent_events(100).await.expect("events");
    let kinds: Vec<EventKind> = events.iter().map(|event| event.kind).collect();
    let expected: Vec<EventKind> = FIXTURES.iter().filter_map(|(_, kind, ..)| *kind).collect();
    assert_eq!(kinds, expected);
    assert!(events.iter().all(|event| event.session_id == SESSION));

    let sessions = service.db.recent_sessions(10).await.expect("sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].workspace.as_deref(), Some("C:\\work\\demo"));
    assert!(sessions[0].ended_at_ms.is_some());
    let projects = service.db.recent_projects(10).await.expect("projects");
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "demo");

    assert_private_data_absent(&serde_json::to_string(&events).expect("json"));
    assert_private_data_absent(&serde_json::to_string(&sessions).expect("json"));
    assert_eq!(status::read_error(&connector_dir(dir.path())), None);
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_tool_hooks_are_stored_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let service = start_service(dir.path(), None).await;
    let base = now_ms();
    for offset in 0..2 {
        let outcome = run(dir.path(), "03-pre-tool-use-bash.json", base + offset).await;
        assert_eq!(outcome, HookOutcome::Delivered { drained: 0 });
    }
    let events = service.db.recent_events(10).await.expect("events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_id, "pre-toolu_01BASH");
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_sessions_stay_separate() {
    let dir = tempfile::tempdir().expect("tempdir");
    let service = start_service(dir.path(), None).await;
    let base = now_ms();
    let other = "9a8b7c6d-0000-4000-8000-000000000001";

    for (at, (session, name)) in (base..).zip([
        (SESSION, "01-session-start.json"),
        (other, "01-session-start.json"),
        (SESSION, "03-pre-tool-use-bash.json"),
        (other, "06-permission-request.json"),
        (SESSION, "11-stop.json"),
    ]) {
        let mut input = fixture(name);
        input.session_id = Some(session.to_owned());
        // Give the second session its own tool call id.
        if session == other {
            input.tool_use_id = input.tool_use_id.map(|id| format!("{id}-other"));
        }
        let config = HookConfig::new(dir.path().to_path_buf());
        let ctx = context(at, &at.to_string());
        let outcome = tokio::task::spawn_blocking(move || handle(&input, &ctx, &config))
            .await
            .expect("hook");
        assert!(
            matches!(outcome, HookOutcome::Delivered { .. }),
            "{session} {name}"
        );
    }

    assert_eq!(
        session_state(&service.db, SESSION).await,
        SessionState::Completed
    );
    assert_eq!(
        session_state(&service.db, other).await,
        SessionState::WaitingForInput
    );
    let events = service.db.recent_events(10).await.expect("events");
    assert_eq!(events.iter().filter(|e| e.session_id == SESSION).count(), 3);
    assert_eq!(events.iter().filter(|e| e.session_id == other).count(), 2);
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn events_are_buffered_while_monarch_is_unavailable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let connector = connector_dir(dir.path());
    let spool = Spool::new(&connector);
    let base = now_ms();

    // Monarch never started: no service file.
    for (offset, name) in [
        "01-session-start.json",
        "02-user-prompt-submit.json",
        "03-pre-tool-use-bash.json",
    ]
    .into_iter()
    .enumerate()
    {
        let outcome = run(
            dir.path(),
            name,
            base + i64::try_from(offset).expect("offset"),
        )
        .await;
        assert_eq!(outcome, HookOutcome::Buffered, "{name}");
    }
    assert_eq!(spool.len().expect("len"), 3);
    let error = status::read_error(&connector).expect("error recorded");
    assert!(
        error.message.contains("not been started"),
        "{}",
        error.message
    );

    // Monarch starts: the next hook delivers its event, then the buffered ones.
    let db = Database::open_in_memory().await.expect("database");
    let service = start_service(dir.path(), Some(db.clone())).await;
    let outcome = run(dir.path(), "04-post-tool-use-bash.json", base + 10).await;
    assert_eq!(outcome, HookOutcome::Delivered { drained: 3 });
    assert!(spool.is_empty());
    assert_eq!(status::read_error(&connector), None);
    assert_eq!(db.recent_events(10).await.expect("events").len(), 4);
    // Buffered events kept their original timestamps; the newest event decides the state.
    assert_eq!(session_state(&db, SESSION).await, SessionState::Running);

    // Monarch stops (service file left behind): connections are refused, events buffered.
    service.engine.shutdown().await;
    let outcome = run(dir.path(), "05-pre-tool-use-write.json", base + 20).await;
    assert_eq!(outcome, HookOutcome::Buffered);
    let error = status::read_error(&connector).expect("error recorded");
    assert!(!error.message.is_empty());

    // Monarch restarts on another port with the same database.
    let service = start_service(dir.path(), Some(db.clone())).await;
    let outcome = run(dir.path(), "11-stop.json", base + 30).await;
    assert_eq!(outcome, HookOutcome::Delivered { drained: 1 });
    assert_eq!(db.recent_events(10).await.expect("events").len(), 6);
    assert_eq!(session_state(&db, SESSION).await, SessionState::Completed);
    service.engine.shutdown().await;
}
