//! The intelligence service against a real (in-memory) database and a fake provider.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use monarch_events::{AgentKind, EventKind, Outcome, SessionState};
use monarch_insights::{
    AiOutcome, AiProvider, Clock, HttpRequest, InsightPreferences, InsightsService, KeyStore,
    Sanitizer, SummaryScope, Transport,
};
use monarch_storage::{Database, NewEvent, SessionRecord};

/// 2026-12-02T10:00:00Z.
const NOW: i64 = 1_796_205_600_000;
const CLOCK: Clock = Clock {
    now_ms: NOW,
    utc_offset_ms: 0,
};

#[derive(Default)]
struct FakeTransport {
    calls: AtomicUsize,
    last: Mutex<Option<HttpRequest>>,
    reply: Mutex<(u16, String)>,
}

impl FakeTransport {
    fn replying(status: u16, text: &str) -> Arc<Self> {
        let body = serde_json::json!({
            "candidates": [{ "content": { "parts": [{ "text": text }] } }]
        })
        .to_string();
        Arc::new(Self {
            reply: Mutex::new((status, body)),
            ..Self::default()
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn last_body(&self) -> String {
        self.last
            .lock()
            .expect("lock")
            .as_ref()
            .expect("a request was sent")
            .body
            .clone()
    }
}

impl Transport for FakeTransport {
    fn post(&self, request: &HttpRequest) -> Result<(u16, Vec<u8>), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.last.lock().expect("lock") = Some(request.clone());
        let (status, body) = self.reply.lock().expect("lock").clone();
        Ok((status, body.into_bytes()))
    }
}

#[derive(Default)]
struct MemoryKeys(Mutex<Vec<(AiProvider, String)>>);

impl KeyStore for MemoryKeys {
    fn load(&self, provider: AiProvider) -> Result<Option<String>, String> {
        Ok(self
            .0
            .lock()
            .expect("lock")
            .iter()
            .find(|(p, _)| *p == provider)
            .map(|(_, k)| k.clone()))
    }
    fn save(&self, provider: AiProvider, key: &str) -> Result<(), String> {
        let mut keys = self.0.lock().expect("lock");
        keys.retain(|(p, _)| *p != provider);
        keys.push((provider, key.to_owned()));
        Ok(())
    }
    fn delete(&self, provider: AiProvider) -> Result<(), String> {
        self.0.lock().expect("lock").retain(|(p, _)| *p != provider);
        Ok(())
    }
}

struct Step {
    kind: EventKind,
    tool: Option<&'static str>,
    summary: Option<&'static str>,
    outcome: Option<Outcome>,
}

const fn step(
    kind: EventKind,
    tool: Option<&'static str>,
    summary: Option<&'static str>,
    outcome: Option<Outcome>,
) -> Step {
    Step {
        kind,
        tool,
        summary,
        outcome,
    }
}

/// One Claude Code session in project `api` with edits, a failed test run and a finished task.
async fn seeded_db() -> Database {
    let db = Database::open_in_memory().await.expect("open");
    let mut tx = db.begin_write().await.expect("begin");
    let project = tx
        .upsert_project("c:/users/alice/api", "C:\\Users\\alice\\api", "api", NOW)
        .await
        .expect("project");
    tx.save_session(&SessionRecord {
        agent: AgentKind::ClaudeCode,
        session_id: "s1".into(),
        project_id: Some(project.id),
        workspace: Some("C:\\Users\\alice\\api".into()),
        state: SessionState::Completed,
        current_tool: None,
        started_at_ms: NOW - 3_600_000,
        last_event_at_ms: NOW - 1_000,
        state_changed_at_ms: NOW - 1_000,
        ended_at_ms: None,
    })
    .await
    .expect("session");
    let steps = [
        step(EventKind::SessionStarted, None, None, None),
        step(
            EventKind::ActivityCompleted,
            Some("Edit"),
            Some("Edit C:\\Users\\alice\\api\\src\\auth\\middleware.ts"),
            Some(Outcome::Success),
        ),
        step(
            EventKind::ActivityCompleted,
            Some("Bash"),
            Some("Run curl with token=supersecretvalue123"),
            Some(Outcome::Success),
        ),
        step(
            EventKind::TestCompleted,
            Some("Bash"),
            Some("npm test"),
            Some(Outcome::Failure),
        ),
        step(EventKind::TaskCompleted, None, None, None),
    ];
    for (n, s) in steps.iter().enumerate() {
        let at = NOW - 60_000 + i64::try_from(n).expect("small") * 1_000;
        tx.insert_event(NewEvent {
            agent: AgentKind::ClaudeCode,
            event_id: format!("e{n}"),
            session_id: "s1".into(),
            kind: s.kind,
            occurred_at_ms: at,
            received_at_ms: at,
            tool_name: s.tool.map(str::to_owned),
            summary: s.summary.map(str::to_owned),
            outcome: s.outcome,
        })
        .await
        .expect("event");
    }
    tx.commit().await.expect("commit");
    db
}

async fn service(transport: Arc<FakeTransport>, key: Option<&str>) -> Arc<InsightsService> {
    let keys = Arc::new(MemoryKeys::default());
    if let Some(key) = key {
        keys.save(AiProvider::Google, key).expect("save");
    }
    Arc::new(InsightsService::new(
        seeded_db().await,
        transport,
        keys,
        Sanitizer::without_env(),
    ))
}

fn ai_on() -> InsightPreferences {
    InsightPreferences {
        ai_enabled: true,
        ..InsightPreferences::default()
    }
}

fn session_scope() -> SummaryScope {
    SummaryScope::Session {
        agent: AgentKind::ClaudeCode,
        session_id: "s1".into(),
    }
}

#[tokio::test]
async fn observed_facts_work_without_ai_and_send_nothing() {
    let transport = FakeTransport::replying(200, "unused");
    let insights = service(Arc::clone(&transport), Some("AIzaKEY")).await;

    let report = insights
        .summary(session_scope(), true, &InsightPreferences::default(), CLOCK)
        .await
        .expect("summary");
    assert_eq!(report.ai, AiOutcome::Disabled);
    assert_eq!(report.title, "Claude Code session · api");
    assert_eq!(report.event_count, 5);
    assert!(
        report.observed.contains(&"1 task completed.".to_owned()),
        "{:?}",
        report.observed
    );
    assert!(report.observed.contains(&"Test runs: 1 failed.".to_owned()));
    assert!(
        report
            .observed
            .iter()
            .all(|l| !l.contains("alice") && !l.contains("supersecret"))
    );

    // AI on but not requested: still nothing sent.
    let report = insights
        .summary(session_scope(), false, &ai_on(), CLOCK)
        .await
        .expect("summary");
    assert_eq!(report.ai, AiOutcome::NotRequested);
    assert_eq!(transport.calls(), 0);
}

#[tokio::test]
async fn without_a_key_nothing_is_sent() {
    let transport = FakeTransport::replying(200, "unused");
    let insights = service(Arc::clone(&transport), None).await;
    let report = insights
        .summary(session_scope(), true, &ai_on(), CLOCK)
        .await
        .expect("summary");
    assert_eq!(
        report.ai,
        AiOutcome::NoKey {
            provider: AiProvider::Google
        }
    );
    assert_eq!(transport.calls(), 0);
    assert!(!insights.status(&ai_on(), CLOCK).ready);
}

#[tokio::test]
async fn generates_from_sanitized_facts_and_caches_the_answer() {
    let transport = FakeTransport::replying(
        200,
        "Claude Code modified the authentication middleware and ran tests, which failed. The task is 90% done.",
    );
    let insights = service(Arc::clone(&transport), Some("AIzaKEY")).await;

    let report = insights
        .summary(session_scope(), true, &ai_on(), CLOCK)
        .await
        .expect("summary");
    let AiOutcome::Generated {
        text,
        provider,
        model,
        cached,
        ..
    } = report.ai
    else {
        panic!("expected a summary, got {:?}", report.ai);
    };
    assert_eq!(
        text, "Claude Code modified the authentication middleware and ran tests, which failed.",
        "the invented percentage is dropped"
    );
    assert_eq!(
        (provider, model.as_str(), cached),
        (AiProvider::Google, "gemini-3.5-flash-lite", false)
    );

    let body = transport.last_body();
    assert!(
        body.contains("middleware.ts"),
        "redacted details are included: {body}"
    );
    for leaked in ["alice", "C:\\\\Users", "supersecretvalue123", "AIzaKEY"] {
        assert!(
            !body.contains(leaked),
            "`{leaked}` must not be sent: {body}"
        );
    }

    // Same input again: served from the cache, nothing sent.
    let again = insights
        .summary(session_scope(), true, &ai_on(), CLOCK)
        .await
        .expect("summary");
    assert!(matches!(
        again.ai,
        AiOutcome::Generated { cached: true, .. }
    ));
    assert_eq!(transport.calls(), 1);
    assert_eq!(insights.status(&ai_on(), CLOCK).requests_today, 1);
}

#[tokio::test]
async fn event_details_can_be_withheld() {
    let transport = FakeTransport::replying(200, "Claude Code edited a file.");
    let insights = service(Arc::clone(&transport), Some("AIzaKEY")).await;
    let prefs = InsightPreferences {
        share_event_details: false,
        ..ai_on()
    };
    insights
        .summary(session_scope(), true, &prefs, CLOCK)
        .await
        .expect("summary");
    let body = transport.last_body();
    assert!(body.contains("Edit succeeded"));
    assert!(
        !body.contains("middleware.ts") && !body.contains("npm test"),
        "{body}"
    );
}

#[tokio::test]
async fn enforces_request_limits() {
    let transport = FakeTransport::replying(200, "A summary.");
    let insights = service(Arc::clone(&transport), Some("AIzaKEY")).await;
    let prefs = InsightPreferences {
        requests_per_minute: 1,
        ..ai_on()
    };
    let first = insights
        .summary(SummaryScope::Daily { days_ago: 0 }, true, &prefs, CLOCK)
        .await
        .expect("daily");
    assert!(matches!(first.ai, AiOutcome::Generated { .. }));
    let second = insights
        .summary(SummaryScope::Errors { days: 7 }, true, &prefs, CLOCK)
        .await
        .expect("errors");
    let AiOutcome::Limited { message } = second.ai else {
        panic!("expected the limit, got {:?}", second.ai);
    };
    assert!(message.contains("per minute"), "{message}");
    assert_eq!(transport.calls(), 1);
    // Observed facts are still produced.
    assert!(
        second
            .observed
            .iter()
            .any(|l| l.starts_with("Recent failures"))
    );
}

#[tokio::test]
async fn reports_provider_errors_and_clears_them_on_key_change() {
    let transport = FakeTransport::replying(401, "");
    let insights = service(Arc::clone(&transport), Some("bad")).await;
    let report = insights
        .summary(SummaryScope::Recent { hours: 2 }, true, &ai_on(), CLOCK)
        .await
        .expect("summary");
    assert_eq!(
        report.ai,
        AiOutcome::Failed {
            message: "Google AI rejected the API key".into()
        }
    );
    assert_eq!(
        insights.status(&ai_on(), CLOCK).last_error.as_deref(),
        Some("Google AI rejected the API key")
    );
    insights
        .set_key(AiProvider::Google, " AIzaNEW ")
        .expect("save");
    let status = insights.status(&ai_on(), CLOCK);
    assert_eq!(status.last_error, None);
    assert!(status.ready);
    assert!(insights.set_key(AiProvider::Groq, "has space").is_err());
    insights.remove_key(AiProvider::Google).expect("remove");
    assert!(!insights.status(&ai_on(), CLOCK).ready);
}

#[tokio::test]
async fn notification_context_is_local_first_and_ai_only_when_enabled() {
    let transport = FakeTransport::replying(200, "Claude Code finished after a failed test run.");
    let insights = service(Arc::clone(&transport), Some("AIzaKEY")).await;
    // Event 5 (seq 5) is the task completion that raised the notification.
    let observed = insights
        .observed_notification_context(AgentKind::ClaudeCode, "s1", 5)
        .await
        .expect("context")
        .expect("some context");
    assert!(observed.starts_with("Recent steps: "), "{observed}");
    assert!(observed.ends_with("Tests failed: npm test"), "{observed}");
    assert!(
        !observed.contains("Task completed"),
        "the triggering event is excluded"
    );

    let off = insights
        .ai_notification_context(
            AgentKind::ClaudeCode,
            "s1",
            5,
            "Claude Code finished its task",
            &ai_on(),
            CLOCK,
        )
        .await
        .expect("context");
    assert_eq!(
        off,
        AiOutcome::Disabled,
        "AI notification context is opt-in"
    );
    assert_eq!(transport.calls(), 0);

    let prefs = InsightPreferences {
        ai_notification_context: true,
        ..ai_on()
    };
    let on = insights
        .ai_notification_context(
            AgentKind::ClaudeCode,
            "s1",
            5,
            "Claude Code finished its task",
            &prefs,
            CLOCK,
        )
        .await
        .expect("context");
    assert!(
        matches!(on, AiOutcome::Generated { ref text, .. } if text == "Claude Code finished after a failed test run.")
    );
}

#[tokio::test]
async fn analytics_cover_the_period() {
    let insights = service(FakeTransport::replying(200, ""), None).await;
    let analytics = insights.analytics(7, CLOCK).await.expect("analytics");
    assert_eq!(analytics.days, 7);
    assert_eq!(analytics.last_day, "2026-12-02");
    assert_eq!(analytics.totals.tasks_completed, 1);
    assert_eq!(analytics.totals.tests_failed, 1);
    assert_eq!(analytics.sessions, 1);
    assert_eq!(analytics.active_sessions, 0);
    assert_eq!(analytics.projects[0].name, "api");
    assert_eq!(analytics.step_success_rate, Some(1.0));
    assert_eq!(analytics.daily.last().map(|d| d.events), Some(5));
    assert_eq!(analytics.weekly.len(), 1);
}
