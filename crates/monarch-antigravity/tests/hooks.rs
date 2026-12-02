//! Antigravity hook payloads (`tests/fixtures`) mapped to events and delivered to a real event
//! engine over loopback HTTP.
//!
//! The fixtures follow the documented hook input (https://antigravity.google/docs/hooks) and
//! the protobuf JSON conventions of the Antigravity binary: zero values are omitted
//! (`invocationNum: 0`) and 64-bit integers may be strings. They plant private data — the
//! prompt, the transcript path, command lines, file contents and error text — that must never
//! reach Monarch.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use monarch_antigravity::hook::{self, HookOutcome, handle};
use monarch_antigravity::mapping::{MappingContext, map_hook};
use monarch_antigravity::{connector_dir, payload};
use monarch_engine::{AuthToken, EngineConfig, EventEngine, service_file};
use monarch_events::{AgentEvent, AgentKind, EventKind, Outcome, SessionState};
use monarch_hook_runtime::local_state::read_error;
use monarch_hook_runtime::redact::Redactor;
use monarch_hook_runtime::spool::Spool;
use monarch_storage::Database;

const CONVERSATION: &str = "8b3e6f2a-1c4d-4e5f-9a7b-2d1c0e9f8a76";
const WORKSPACE: &str = "C:\\work\\demo";

fn fixture(name: &str) -> payload::HookInput {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{name}: {e}"));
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

fn context(now_ms: i64) -> MappingContext {
    MappingContext {
        now_ms,
        random_id: format!("{now_ms:0>32}"),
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
        Some("Session started (gemini-3.6-flash-medium)"),
        None,
    ),
    (
        "02-pre-invocation.json",
        Some(EventKind::ActivityStarted),
        None,
        Some("Calling gemini-3.6-flash-medium"),
        None,
    ),
    (
        "03-pre-tool-use-run-command.json",
        Some(EventKind::ActivityStarted),
        Some("run_command"),
        Some("Query the GitHub API with token=[REDACTED]"),
        None,
    ),
    (
        "04-post-tool-use-run-command.json",
        Some(EventKind::ActivityCompleted),
        Some("run_command"),
        Some("Query the GitHub API with token=[REDACTED]"),
        Some(Outcome::Success),
    ),
    (
        "05-post-invocation.json",
        Some(EventKind::ActivityCompleted),
        None,
        Some("Model responded"),
        Some(Outcome::Success),
    ),
    (
        "06-pre-invocation-second.json",
        Some(EventKind::ActivityStarted),
        None,
        Some("Calling gemini-3.6-flash-medium"),
        None,
    ),
    (
        "07-pre-tool-use-edit-file.json",
        Some(EventKind::ActivityStarted),
        Some("edit_file"),
        Some("Editing login.ts"),
        None,
    ),
    (
        "08-post-tool-use-edit-file-error.json",
        Some(EventKind::ActivityCompleted),
        Some("edit_file"),
        Some("Failed: Editing login.ts"),
        Some(Outcome::Failure),
    ),
    (
        "09-pre-tool-use-mcp.json",
        Some(EventKind::ActivityStarted),
        Some("call_mcp_tool"),
        Some("MCP: github/list_issues"),
        None,
    ),
    (
        "10-post-invocation-final.json",
        Some(EventKind::ActivityCompleted),
        None,
        Some("Model responded"),
        Some(Outcome::Success),
    ),
    (
        "11-stop.json",
        Some(EventKind::TaskCompleted),
        None,
        Some("Finished responding"),
        None,
    ),
    (
        "12-stop-error.json",
        Some(EventKind::AgentError),
        None,
        Some("Stopped by an error"),
        None,
    ),
    (
        "13-stop-user-canceled.json",
        Some(EventKind::TaskCompleted),
        None,
        Some("Canceled"),
        None,
    ),
    ("14-unknown-event.json", None, None, None, None),
];

/// Strings planted in the fixtures that must never reach Monarch.
const PRIVATE_MARKERS: [&str; 7] = [
    "PRIVATE",
    "SECRET",
    "hunter2",
    "transcript",
    ".jsonl",
    "curl",
    "Internal Server Error",
];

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
            &context(1_000 + i64::try_from(index).expect("index")),
        );
        let Some(kind) = kind else {
            assert_eq!(event, None, "{name}");
            continue;
        };
        let event: AgentEvent = event.unwrap_or_else(|| panic!("{name} was ignored"));
        assert_eq!(event.validate(), Ok(()), "{name}");
        assert_eq!(event.agent, AgentKind::Antigravity, "{name}");
        assert_eq!(event.kind, kind, "{name}");
        assert_eq!(event.session_id, CONVERSATION, "{name}");
        assert_eq!(event.workspace.as_deref(), Some(WORKSPACE), "{name}");
        assert_eq!(event.tool_name.as_deref(), tool, "{name}");
        assert_eq!(event.summary.as_deref(), summary, "{name}");
        assert_eq!(event.outcome, outcome, "{name}");
        assert_private_data_absent(&serde_json::to_string(&event).expect("json"));
    }
}

#[test]
fn pre_and_post_tool_use_correlate_by_tool_call_id() {
    let pre = map_hook(&fixture("07-pre-tool-use-edit-file.json"), &context(1)).expect("pre");
    let post = map_hook(
        &fixture("08-post-tool-use-edit-file-error.json"),
        &context(2),
    )
    .expect("post");
    assert_eq!(pre.event_id, format!("ag-pre-{CONVERSATION}-toolu_edit_02"));
    assert_eq!(
        post.event_id,
        format!("ag-post-{CONVERSATION}-toolu_edit_02")
    );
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

/// Runs one payload through the blocking hook path, as the hook process would.
async fn run_input(data_dir: &Path, input: payload::HookInput, now_ms: i64) -> HookOutcome {
    let config = hook::config(data_dir.to_path_buf());
    let ctx = context(now_ms);
    tokio::task::spawn_blocking(move || handle(&input, &ctx, &config))
        .await
        .expect("hook task")
}

async fn run(data_dir: &Path, name: &str, now_ms: i64) -> HookOutcome {
    run_input(data_dir, fixture(name), now_ms).await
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
async fn a_full_conversation_reaches_the_engine() {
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
            "02-pre-invocation.json" | "08-post-tool-use-edit-file-error.json" => {
                Some(SessionState::Running)
            }
            "11-stop.json" | "13-stop-user-canceled.json" => Some(SessionState::Completed),
            "12-stop-error.json" => Some(SessionState::Failed),
            _ => None,
        };
        if let Some(state) = state {
            assert_eq!(
                session_state(&service.db, CONVERSATION).await,
                state,
                "after {name}"
            );
        }
    }

    let events = service.db.recent_events(100).await.expect("events");
    let kinds: Vec<EventKind> = events.iter().map(|event| event.kind).collect();
    let expected: Vec<EventKind> = FIXTURES.iter().filter_map(|(_, kind, ..)| *kind).collect();
    assert_eq!(kinds, expected);
    assert!(events.iter().all(|event| event.session_id == CONVERSATION));
    assert!(
        events
            .iter()
            .all(|event| event.agent == AgentKind::Antigravity)
    );

    // One session, attributed to the project the agent works in (not the second root).
    let sessions = service.db.recent_sessions(10).await.expect("sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].workspace.as_deref(), Some(WORKSPACE));
    // Antigravity has no session-end hook: a turn ending does not end the session.
    assert_eq!(sessions[0].ended_at_ms, None);
    let projects = service.db.recent_projects(10).await.expect("projects");
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "demo");
    assert_eq!(
        service
            .db
            .last_agent_event_at_ms(AgentKind::Antigravity)
            .await
            .expect("last event"),
        Some(base + 12)
    );

    assert_private_data_absent(&serde_json::to_string(&events).expect("json"));
    assert_private_data_absent(&serde_json::to_string(&sessions).expect("json"));
    assert_eq!(read_error(&connector_dir(dir.path())), None);
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_tool_hooks_are_stored_once() {
    // For example Monarch's hooks configured both globally and in the workspace.
    let dir = tempfile::tempdir().expect("tempdir");
    let service = start_service(dir.path(), None).await;
    let base = now_ms();
    for offset in 0..2 {
        let outcome = run(
            dir.path(),
            "03-pre-tool-use-run-command.json",
            base + offset,
        )
        .await;
        assert_eq!(outcome, HookOutcome::Delivered { drained: 0 });
    }
    let events = service.db.recent_events(10).await.expect("events");
    assert_eq!(events.len(), 1);
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_conversations_stay_separate() {
    let dir = tempfile::tempdir().expect("tempdir");
    let service = start_service(dir.path(), None).await;
    let base = now_ms();
    let other = "1f0e2d3c-0000-4000-8000-000000000002";

    for (at, (conversation, name)) in (base..).zip([
        (CONVERSATION, "01-session-start.json"),
        (other, "01-session-start.json"),
        (CONVERSATION, "03-pre-tool-use-run-command.json"),
        // The other conversation reuses the same tool call id: ids are per conversation.
        (other, "03-pre-tool-use-run-command.json"),
        (CONVERSATION, "11-stop.json"),
        (other, "12-stop-error.json"),
    ]) {
        let mut input = fixture(name);
        input.conversation_id = Some(conversation.to_owned());
        if conversation == other {
            input.workspace_paths = vec!["D:\\src\\other-app".to_owned()];
            input.cwd = Some("D:\\src\\other-app".to_owned());
        }
        let outcome = run_input(dir.path(), input, at).await;
        assert!(
            matches!(outcome, HookOutcome::Delivered { .. }),
            "{conversation} {name}"
        );
    }

    assert_eq!(
        session_state(&service.db, CONVERSATION).await,
        SessionState::Completed
    );
    assert_eq!(
        session_state(&service.db, other).await,
        SessionState::Failed
    );
    let events = service.db.recent_events(10).await.expect("events");
    assert_eq!(events.len(), 6);
    assert_eq!(events.iter().filter(|e| e.session_id == other).count(), 3);
    let projects = service.db.recent_projects(10).await.expect("projects");
    let mut names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["demo", "other-app"]);
    service.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn events_survive_monarch_restarts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let connector = connector_dir(dir.path());
    let spool = Spool::new(&connector);
    let base = now_ms();

    // Monarch never started: no service file. Events are buffered, the failure recorded.
    for (offset, name) in [
        "01-session-start.json",
        "02-pre-invocation.json",
        "03-pre-tool-use-run-command.json",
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
    let error = read_error(&connector).expect("error recorded");
    assert!(
        error.message.contains("not been started"),
        "{}",
        error.message
    );

    // Monarch starts: the next hook delivers its event, then the buffered ones.
    let db = Database::open_in_memory().await.expect("database");
    let service = start_service(dir.path(), Some(db.clone())).await;
    let outcome = run(dir.path(), "04-post-tool-use-run-command.json", base + 10).await;
    assert_eq!(outcome, HookOutcome::Delivered { drained: 3 });
    assert!(spool.is_empty());
    assert_eq!(read_error(&connector), None);
    assert_eq!(db.recent_events(10).await.expect("events").len(), 4);
    // Buffered events kept their original timestamps; the newest event decides the state.
    assert_eq!(
        session_state(&db, CONVERSATION).await,
        SessionState::Running
    );

    // Monarch stops (service file left behind): connections are refused, events buffered.
    service.engine.shutdown().await;
    let started = std::time::Instant::now();
    let outcome = run(dir.path(), "07-pre-tool-use-edit-file.json", base + 20).await;
    assert_eq!(outcome, HookOutcome::Buffered);
    // The short connect timeout keeps a blocking Antigravity hook fast.
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    assert!(read_error(&connector).is_some());

    // Monarch restarts on another port with the same database.
    let service = start_service(dir.path(), Some(db.clone())).await;
    let outcome = run(dir.path(), "11-stop.json", base + 30).await;
    assert_eq!(outcome, HookOutcome::Delivered { drained: 1 });
    assert_eq!(db.recent_events(10).await.expect("events").len(), 6);
    assert_eq!(
        session_state(&db, CONVERSATION).await,
        SessionState::Completed
    );
    service.engine.shutdown().await;
}
