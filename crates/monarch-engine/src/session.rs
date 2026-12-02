//! Session lifecycle state machine.
//!
//! [`apply`] is a pure function from the stored session (if any) and one event to the new
//! session record. The engine applies events one at a time, so every session evolves
//! independently of the others. Rules, in order:
//!
//! 1. A session seen for the first time starts in [`SessionState::Detected`], unless the event
//!    itself determines a state (see the table in `docs/EVENT_SCHEMA.md`).
//! 2. **Stale events** (older than the session's latest event) are stored for the timeline but
//!    never move the state backwards. This makes out-of-order delivery after retries harmless.
//! 3. **Ended sessions** only change state on `session_started` (agents reuse the id when a
//!    session is resumed). Other late events are recorded without reopening the session.
//! 4. `build_completed` / `test_completed` / `activity_noted` are informational: they keep the
//!    current state, but a `disconnected` session that is heard from again becomes `detected`.

use monarch_events::{EventKind, SessionState};
use monarch_storage::SessionRecord;

use crate::normalize::NormalizedEvent;

/// The state an event moves a live (not ended) session to.
#[must_use]
pub fn next_state(current: SessionState, kind: EventKind) -> SessionState {
    use SessionState as S;
    match kind {
        EventKind::SessionStarted => S::Starting,
        EventKind::ActivityStarted | EventKind::ActivityCompleted => S::Running,
        EventKind::PermissionRequired => S::WaitingForInput,
        EventKind::TaskCompleted => S::Completed,
        EventKind::AgentError => S::Failed,
        EventKind::SessionEnded => match current {
            // Ending while the agent was busy or blocked on the user cuts the work short.
            S::Running | S::WaitingForInput | S::Interrupted => S::Interrupted,
            S::Failed => S::Failed,
            S::Detected | S::Starting | S::Completed | S::Disconnected => S::Completed,
        },
        EventKind::BuildCompleted | EventKind::TestCompleted | EventKind::ActivityNoted => {
            match current {
                S::Disconnected => S::Detected,
                other => other,
            }
        }
    }
}

/// Applies `event` to `previous` (the stored session, if any) and returns the new record.
///
/// `project_id` is the project resolved from the event's workspace, if it carried one.
#[must_use]
pub fn apply(
    previous: Option<&SessionRecord>,
    event: &NormalizedEvent,
    project_id: Option<i64>,
) -> SessionRecord {
    let at = event.occurred_at_ms;
    let Some(previous) = previous else {
        let state = next_state(SessionState::Detected, event.kind);
        return SessionRecord {
            agent: event.agent,
            session_id: event.session_id.clone(),
            project_id,
            workspace: event.workspace.clone(),
            state,
            current_tool: current_tool(None, event),
            started_at_ms: at,
            last_event_at_ms: at,
            state_changed_at_ms: at,
            ended_at_ms: (event.kind == EventKind::SessionEnded).then_some(at),
        };
    };

    let mut session = previous.clone();
    session.started_at_ms = session.started_at_ms.min(at);
    // The latest reported workspace wins (an agent may change directory), but a stale event
    // only fills in a missing one.
    let stale = at < previous.last_event_at_ms;
    if event.workspace.is_some() && (!stale || session.workspace.is_none()) {
        session.workspace.clone_from(&event.workspace);
        session.project_id = project_id;
    }
    if stale {
        return session;
    }
    session.last_event_at_ms = at;

    let ended = previous.ended_at_ms.is_some();
    if ended && event.kind != EventKind::SessionStarted {
        return session;
    }

    let state = next_state(previous.state, event.kind);
    if state != previous.state {
        session.state = state;
        session.state_changed_at_ms = at;
    }
    session.current_tool = current_tool(previous.current_tool.as_deref(), event);
    session.ended_at_ms = match event.kind {
        EventKind::SessionEnded => Some(at),
        EventKind::SessionStarted => None,
        _ => previous.ended_at_ms,
    };
    session
}

/// The tool in progress after `event`: set when an activity starts, cleared when work stops.
fn current_tool(previous: Option<&str>, event: &NormalizedEvent) -> Option<String> {
    match event.kind {
        EventKind::ActivityStarted | EventKind::PermissionRequired => event
            .tool_name
            .clone()
            .or_else(|| previous.map(str::to_owned)),
        EventKind::BuildCompleted | EventKind::TestCompleted | EventKind::ActivityNoted => {
            previous.map(str::to_owned)
        }
        EventKind::SessionStarted
        | EventKind::ActivityCompleted
        | EventKind::TaskCompleted
        | EventKind::AgentError
        | EventKind::SessionEnded => None,
    }
}

#[cfg(test)]
mod tests {
    use monarch_events::AgentKind;

    use super::*;

    fn event(kind: EventKind, at: i64) -> NormalizedEvent {
        NormalizedEvent {
            agent: AgentKind::ClaudeCode,
            event_id: format!("e-{at}"),
            session_id: "s1".into(),
            kind,
            occurred_at_ms: at,
            received_at_ms: at,
            workspace: None,
            project: None,
            tool_name: None,
            summary: None,
            outcome: None,
        }
    }

    fn run(events: &[NormalizedEvent]) -> SessionRecord {
        let mut session: Option<SessionRecord> = None;
        for event in events {
            session = Some(apply(session.as_ref(), event, None));
        }
        session.expect("at least one event")
    }

    #[test]
    fn full_lifecycle() {
        use EventKind as K;
        let mut tool = event(K::ActivityStarted, 2);
        tool.tool_name = Some("Bash".into());
        let steps = [
            (event(K::SessionStarted, 1), SessionState::Starting),
            (tool, SessionState::Running),
            (
                event(K::PermissionRequired, 3),
                SessionState::WaitingForInput,
            ),
            (event(K::ActivityCompleted, 4), SessionState::Running),
            (event(K::TestCompleted, 5), SessionState::Running),
            (event(K::TaskCompleted, 6), SessionState::Completed),
            (event(K::SessionEnded, 7), SessionState::Completed),
        ];
        let mut session = None;
        for (event, expected) in &steps {
            let next = apply(session.as_ref(), event, None);
            assert_eq!(next.state, *expected, "after {:?}", event.kind);
            session = Some(next);
        }
        let session = session.expect("session");
        assert_eq!(session.started_at_ms, 1);
        assert_eq!(session.ended_at_ms, Some(7));
        assert_eq!(session.current_tool, None);
    }

    #[test]
    fn tracks_the_current_tool() {
        let mut started = event(EventKind::ActivityStarted, 1);
        started.tool_name = Some("Edit".into());
        let session = run(&[started.clone()]);
        assert_eq!(session.current_tool.as_deref(), Some("Edit"));

        // A permission prompt for the same tool keeps it visible.
        let session = run(&[started.clone(), event(EventKind::PermissionRequired, 2)]);
        assert_eq!(session.current_tool.as_deref(), Some("Edit"));

        let session = run(&[started, event(EventKind::ActivityCompleted, 2)]);
        assert_eq!(session.current_tool, None);
    }

    #[test]
    fn first_event_without_start_is_detected_or_its_own_state() {
        assert_eq!(
            run(&[event(EventKind::BuildCompleted, 1)]).state,
            SessionState::Detected
        );
        assert_eq!(
            run(&[event(EventKind::ActivityStarted, 1)]).state,
            SessionState::Running
        );
        assert_eq!(
            run(&[event(EventKind::PermissionRequired, 1)]).state,
            SessionState::WaitingForInput
        );
    }

    #[test]
    fn session_end_outcome_depends_on_prior_state() {
        use EventKind as K;
        let cases = [
            (K::ActivityStarted, SessionState::Interrupted),
            (K::PermissionRequired, SessionState::Interrupted),
            (K::AgentError, SessionState::Failed),
            (K::TaskCompleted, SessionState::Completed),
            (K::SessionStarted, SessionState::Completed),
        ];
        for (before, expected) in cases {
            let session = run(&[event(before, 1), event(K::SessionEnded, 2)]);
            assert_eq!(session.state, expected, "ended after {before:?}");
            assert_eq!(session.ended_at_ms, Some(2));
        }
    }

    #[test]
    fn errors_fail_the_session_until_work_resumes() {
        use EventKind as K;
        let session = run(&[event(K::ActivityStarted, 1), event(K::AgentError, 2)]);
        assert_eq!(session.state, SessionState::Failed);
        let session = run(&[
            event(K::ActivityStarted, 1),
            event(K::AgentError, 2),
            event(K::ActivityStarted, 3),
        ]);
        assert_eq!(session.state, SessionState::Running);
    }

    #[test]
    fn stale_events_do_not_move_state_backwards() {
        use EventKind as K;
        let session = run(&[
            event(K::SessionStarted, 1),
            event(K::TaskCompleted, 10),
            event(K::ActivityStarted, 5),
        ]);
        assert_eq!(session.state, SessionState::Completed);
        assert_eq!(session.last_event_at_ms, 10);
        assert_eq!(session.state_changed_at_ms, 10);
    }

    #[test]
    fn stale_event_extends_start_time_and_fills_missing_workspace() {
        let mut early = event(EventKind::ActivityStarted, 1);
        early.workspace = Some("C:\\repo".into());
        let session = apply(
            Some(&run(&[event(EventKind::TaskCompleted, 10)])),
            &early,
            Some(7),
        );
        assert_eq!(session.started_at_ms, 1);
        assert_eq!(session.workspace.as_deref(), Some("C:\\repo"));
        assert_eq!(session.project_id, Some(7));
        assert_eq!(session.state, SessionState::Completed);
    }

    #[test]
    fn ended_sessions_only_reopen_on_session_started() {
        use EventKind as K;
        let ended = run(&[event(K::SessionStarted, 1), event(K::SessionEnded, 2)]);
        let late = apply(Some(&ended), &event(K::ActivityStarted, 3), None);
        assert_eq!(late.state, SessionState::Completed);
        assert_eq!(late.ended_at_ms, Some(2));
        assert_eq!(late.last_event_at_ms, 3);

        let resumed = apply(Some(&ended), &event(K::SessionStarted, 4), None);
        assert_eq!(resumed.state, SessionState::Starting);
        assert_eq!(resumed.ended_at_ms, None);
    }

    #[test]
    fn noted_activity_never_changes_the_state() {
        use EventKind as K;
        let completed = run(&[event(K::SessionStarted, 1), event(K::TaskCompleted, 2)]);
        let noted = apply(Some(&completed), &event(K::ActivityNoted, 3), None);
        assert_eq!(noted.state, SessionState::Completed);
        assert_eq!(noted.state_changed_at_ms, 2);
        assert_eq!(noted.last_event_at_ms, 3);
        // So a session closed after only noted activity ends as completed, not interrupted.
        let closed = apply(Some(&noted), &event(K::SessionEnded, 4), None);
        assert_eq!(closed.state, SessionState::Completed);

        let mut running = run(&[event(K::ActivityStarted, 1)]);
        running.current_tool = Some("Task".to_owned());
        let still = apply(Some(&running), &event(K::ActivityNoted, 2), None);
        assert_eq!(still.state, SessionState::Running);
        assert_eq!(still.current_tool.as_deref(), Some("Task"));

        let fresh = apply(None, &event(K::ActivityNoted, 1), None);
        assert_eq!(fresh.state, SessionState::Detected);
    }

    #[test]
    fn disconnected_sessions_recover_on_new_events() {
        let mut session = run(&[event(EventKind::ActivityStarted, 1)]);
        session.state = SessionState::Disconnected;
        assert_eq!(
            apply(Some(&session), &event(EventKind::TestCompleted, 2), None).state,
            SessionState::Detected
        );
        assert_eq!(
            apply(Some(&session), &event(EventKind::ActivityNoted, 2), None).state,
            SessionState::Detected
        );
        assert_eq!(
            apply(Some(&session), &event(EventKind::ActivityStarted, 2), None).state,
            SessionState::Running
        );
    }

    #[test]
    fn unchanged_state_keeps_its_change_time() {
        let session = run(&[
            event(EventKind::ActivityStarted, 1),
            event(EventKind::ActivityCompleted, 2),
            event(EventKind::ActivityStarted, 3),
        ]);
        assert_eq!(session.state_changed_at_ms, 1);
        assert_eq!(session.last_event_at_ms, 3);
    }

    #[test]
    fn latest_workspace_wins() {
        let mut first = event(EventKind::SessionStarted, 1);
        first.workspace = Some("C:\\a".into());
        let mut second = event(EventKind::ActivityStarted, 2);
        second.workspace = Some("C:\\b".into());
        let session = apply(Some(&apply(None, &first, Some(1))), &second, Some(2));
        assert_eq!(session.workspace.as_deref(), Some("C:\\b"));
        assert_eq!(session.project_id, Some(2));
    }
}
