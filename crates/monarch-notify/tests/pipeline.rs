//! End to end: events submitted to a real event engine reach the notifier over the event bus,
//! are filtered and deduplicated, and are stored as notification history.

use std::time::Duration;

use monarch_engine::{AuthToken, EngineConfig, EngineUpdate, EventEngine};
use monarch_events::{AgentEvent, AgentKind, EventKind, Outcome, SCHEMA_VERSION};
use monarch_notify::{
    AlertStyle, Category, Environment, NotificationPreferences, Notifier, Priority, SystemState,
};
use monarch_storage::{Database, NewNotification};

fn event(id: &str, kind: EventKind, outcome: Option<Outcome>, at: i64) -> AgentEvent {
    AgentEvent {
        schema_version: SCHEMA_VERSION,
        event_id: id.into(),
        agent: AgentKind::ClaudeCode,
        session_id: "session-1".into(),
        kind,
        occurred_at_ms: at,
        workspace: Some("C:\\work\\demo".into()),
        tool_name: None,
        summary: Some("Needs permission: Bash".into()),
        outcome,
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis(),
    )
    .expect("fits")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bus_events_become_deduplicated_history() {
    let db = Database::open_in_memory().await.expect("db");
    let engine = EventEngine::start(
        db.clone(),
        AuthToken::generate().expect("token"),
        EngineConfig {
            port: 0,
            allow_port_fallback: false,
            ..EngineConfig::default()
        },
    )
    .await
    .expect("engine");
    let mut updates = engine.handle().bus().subscribe();

    let now = now_ms();
    let submissions = [
        event("e1", EventKind::SessionStarted, None, now),
        event("e2", EventKind::ActivityNoted, None, now),
        // Claude Code reports one prompt twice (PermissionRequest + Notification).
        event("e3", EventKind::PermissionRequired, None, now),
        event("e4", EventKind::PermissionRequired, None, now),
        event("e5", EventKind::TestCompleted, Some(Outcome::Failure), now),
    ];
    for e in submissions {
        engine.handle().submit(e).await.expect("submit");
    }

    let prefs = NotificationPreferences {
        alert_style: AlertStyle::Voice,
        ..NotificationPreferences::default()
    };
    let env = Environment {
        local_minute: 600,
        system: SystemState {
            toasts_allowed: true,
            audio_allowed: true,
        },
        toasts_enabled: true,
        fresh: true,
    };
    let mut notifier = Notifier::default();
    let mut delivered = Vec::new();
    for _ in 0..5 {
        let update = tokio::time::timeout(Duration::from_secs(5), updates.recv())
            .await
            .expect("update in time")
            .expect("bus open");
        assert!(matches!(*update, EngineUpdate::Event { .. }));
        if let Some(dispatch) = notifier.evaluate(&update, &prefs, &env, now_ms()) {
            let alert = &dispatch.alert;
            db.insert_notification(&NewNotification {
                agent: alert.agent,
                session_id: alert.session_id.clone(),
                event_seq: alert.event_seq,
                category: alert.category.as_str().to_owned(),
                priority: dispatch.decision.priority.as_str().to_owned(),
                title: alert.title.clone(),
                body: alert.body.clone(),
                workspace: alert.workspace.clone(),
                created_at_ms: alert.occurred_at_ms,
            })
            .await
            .expect("insert")
            .expect("new");
            delivered.push((alert.category, dispatch.decision));
        }
    }

    let categories: Vec<_> = delivered.iter().map(|(c, _)| *c).collect();
    assert_eq!(
        categories,
        [Category::PermissionRequired, Category::TestsFailed]
    );
    let (_, permission) = delivered[0];
    assert_eq!(permission.priority, Priority::Critical);
    assert!(permission.toast && permission.sound && permission.speak);

    let history = db.recent_notifications(10).await.expect("history");
    assert_eq!(history.len(), 2);
    assert!(
        history
            .iter()
            .any(|n| n.title == "Claude Code needs your approval"
                && n.body.ends_with("Respond in Claude Code to continue.")
                && n.workspace.as_deref() == Some("C:\\work\\demo"))
    );

    engine.shutdown().await;
    db.close().await;
}
