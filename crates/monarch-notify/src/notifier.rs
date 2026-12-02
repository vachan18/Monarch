//! Combines classification, preferences and deduplication for engine updates.

use monarch_engine::EngineUpdate;

use crate::classify::{Alert, classify};
use crate::dedup::Deduplicator;
use crate::policy::{Decision, Environment, decide};
use crate::preferences::NotificationPreferences;

/// Events older than this when they reach the notifier are recorded but never interrupt.
pub const DEFAULT_STALE_AFTER_MS: i64 = 2 * 60 * 1000;

/// An alert and how to deliver it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub alert: Alert,
    pub decision: Decision,
}

/// Stateful notification filter. Feed it every engine update in order.
#[derive(Debug)]
pub struct Notifier {
    dedup: Deduplicator,
    stale_after_ms: i64,
}

impl Default for Notifier {
    fn default() -> Self {
        Self::new(Deduplicator::default(), DEFAULT_STALE_AFTER_MS)
    }
}

impl Notifier {
    #[must_use]
    pub fn new(dedup: Deduplicator, stale_after_ms: i64) -> Self {
        Self {
            dedup,
            stale_after_ms,
        }
    }

    /// Returns what to deliver for `update`, or `None` if it raises no notification: it is
    /// not an event, the preferences filter it out, or it repeats a recent alert.
    ///
    /// `env.fresh` is combined with the event's age: an event that happened more than the
    /// stale threshold before `now_ms` never interrupts.
    pub fn evaluate(
        &mut self,
        update: &EngineUpdate,
        prefs: &NotificationPreferences,
        env: &Environment,
        now_ms: i64,
    ) -> Option<Dispatch> {
        let EngineUpdate::Event {
            event,
            session,
            project,
        } = update
        else {
            return None;
        };
        let alert = classify(event, session, project.as_ref());
        let age_ms = now_ms.saturating_sub(event.occurred_at_ms);
        let env = Environment {
            fresh: env.fresh && age_ms <= self.stale_after_ms,
            ..*env
        };
        let decision = decide(alert.category, alert.agent, prefs, &env)?;
        if !self
            .dedup
            .admit(alert.agent, &alert.session_id, alert.category, now_ms)
        {
            return None;
        }
        Some(Dispatch { alert, decision })
    }
}

#[cfg(test)]
mod tests {
    use monarch_events::{AgentKind, EventKind, SessionState};
    use monarch_storage::{SessionRecord, StoredEvent};

    use super::*;
    use crate::model::Category;
    use crate::policy::SystemState;

    fn update(seq: i64, kind: EventKind, occurred_at_ms: i64) -> EngineUpdate {
        EngineUpdate::Event {
            event: StoredEvent {
                seq,
                agent: AgentKind::ClaudeCode,
                event_id: format!("e{seq}"),
                session_id: "s1".into(),
                kind,
                occurred_at_ms,
                received_at_ms: occurred_at_ms,
                tool_name: None,
                summary: None,
                outcome: None,
            },
            session: SessionRecord {
                agent: AgentKind::ClaudeCode,
                session_id: "s1".into(),
                project_id: None,
                workspace: None,
                state: SessionState::WaitingForInput,
                current_tool: None,
                started_at_ms: 1,
                last_event_at_ms: occurred_at_ms,
                state_changed_at_ms: occurred_at_ms,
                ended_at_ms: None,
            },
            project: None,
        }
    }

    fn env() -> Environment {
        Environment {
            local_minute: 600,
            system: SystemState {
                toasts_allowed: true,
                audio_allowed: true,
            },
            toasts_enabled: true,
            fresh: true,
        }
    }

    #[test]
    fn duplicate_permission_prompts_alert_once() {
        let mut notifier = Notifier::default();
        let prefs = NotificationPreferences::default();
        let first = notifier
            .evaluate(
                &update(1, EventKind::PermissionRequired, 1_000),
                &prefs,
                &env(),
                1_000,
            )
            .expect("alert");
        assert_eq!(first.alert.category, Category::PermissionRequired);
        assert!(first.decision.toast);
        assert_eq!(
            notifier.evaluate(
                &update(2, EventKind::PermissionRequired, 1_100),
                &prefs,
                &env(),
                1_100
            ),
            None
        );
        // A different category in the same session is not a duplicate.
        assert!(
            notifier
                .evaluate(
                    &update(3, EventKind::TaskCompleted, 1_200),
                    &prefs,
                    &env(),
                    1_200
                )
                .is_some()
        );
    }

    #[test]
    fn routine_activity_and_session_updates_raise_nothing() {
        let mut notifier = Notifier::default();
        let prefs = NotificationPreferences::default();
        for kind in [EventKind::ActivityNoted, EventKind::ActivityStarted] {
            assert_eq!(
                notifier.evaluate(&update(1, kind, 0), &prefs, &env(), 0),
                None
            );
        }
        let EngineUpdate::Event { session, .. } = update(1, EventKind::TaskCompleted, 0) else {
            unreachable!()
        };
        assert_eq!(
            notifier.evaluate(&EngineUpdate::SessionUpdated { session }, &prefs, &env(), 0),
            None
        );
    }

    #[test]
    fn old_events_are_recorded_silently() {
        let mut notifier = Notifier::default();
        let prefs = NotificationPreferences::default();
        let dispatch = notifier
            .evaluate(
                &update(1, EventKind::TaskCompleted, 0),
                &prefs,
                &env(),
                DEFAULT_STALE_AFTER_MS + 1,
            )
            .expect("recorded");
        assert!(dispatch.decision.record && !dispatch.decision.interrupts());
    }
}
