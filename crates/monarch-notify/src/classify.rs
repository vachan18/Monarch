//! Turns a stored event into an [`Alert`]: its category and the text shown and spoken.
//!
//! Spoken text is deliberately generic ("Claude Code has completed its task."). It never
//! contains summaries, paths or tool output, so nothing sensitive is read aloud.

use monarch_events::{AgentKind, EventKind, Outcome};
use monarch_storage::{ProjectRecord, SessionRecord, StoredEvent};

use crate::model::Category;

/// Longest notification body, in characters.
pub const MAX_BODY_CHARS: usize = 240;

/// A notification candidate derived from one event, before preferences are applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub category: Category,
    pub agent: AgentKind,
    pub session_id: String,
    pub event_seq: i64,
    pub occurred_at_ms: i64,
    pub workspace: Option<String>,
    pub title: String,
    pub body: String,
    pub speech: String,
}

/// User-facing agent name.
#[must_use]
pub const fn agent_label(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "Claude Code",
        AgentKind::Antigravity => "Antigravity",
        AgentKind::Vscode => "VS Code",
    }
}

/// The category of an event.
#[must_use]
pub fn category_of(kind: EventKind, outcome: Option<Outcome>) -> Category {
    let failed = outcome == Some(Outcome::Failure);
    match kind {
        EventKind::SessionStarted => Category::AgentStarted,
        EventKind::ActivityStarted => Category::ToolActivity,
        EventKind::ActivityNoted => Category::FileActivity,
        EventKind::ActivityCompleted if failed => Category::ToolFailed,
        EventKind::ActivityCompleted => Category::ToolCompleted,
        EventKind::PermissionRequired => Category::PermissionRequired,
        EventKind::TaskCompleted => Category::TaskCompleted,
        EventKind::AgentError => Category::AgentError,
        EventKind::SessionEnded => Category::SessionEnded,
        EventKind::BuildCompleted if failed => Category::BuildFailed,
        EventKind::BuildCompleted => Category::BuildCompleted,
        EventKind::TestCompleted if failed => Category::TestsFailed,
        EventKind::TestCompleted => Category::TestsCompleted,
    }
}

/// Builds the alert for `event`. `project` names the workspace in the body when known.
#[must_use]
pub fn classify(
    event: &StoredEvent,
    session: &SessionRecord,
    project: Option<&ProjectRecord>,
) -> Alert {
    let category = category_of(event.kind, event.outcome);
    let agent = agent_label(event.agent);
    let success = event.outcome == Some(Outcome::Success);
    let tool = event.tool_name.as_deref();

    let (title, speech) = match category {
        Category::PermissionRequired => (
            format!("{agent} needs your approval"),
            format!("{agent} requires your attention."),
        ),
        Category::AgentError => (
            format!("{agent} stopped with an error"),
            format!("{agent} has stopped with an error."),
        ),
        Category::TaskCompleted => (
            format!("{agent} finished its task"),
            format!("{agent} has completed its task."),
        ),
        Category::BuildFailed => (
            "Build failed".to_owned(),
            "Your build has failed.".to_owned(),
        ),
        Category::BuildCompleted if success => (
            "Build succeeded".to_owned(),
            "Your build has succeeded.".to_owned(),
        ),
        Category::BuildCompleted => (
            "Build finished".to_owned(),
            "Your build has finished.".to_owned(),
        ),
        Category::TestsFailed => (
            "Tests failed".to_owned(),
            "Your tests have failed.".to_owned(),
        ),
        Category::TestsCompleted if success => (
            "Tests passed".to_owned(),
            "Your tests have passed.".to_owned(),
        ),
        Category::TestsCompleted => (
            "Tests finished".to_owned(),
            "Your tests have finished.".to_owned(),
        ),
        Category::AgentStarted => (format!("{agent} started"), format!("{agent} has started.")),
        Category::SessionEnded => (
            format!("{agent} session ended"),
            format!("{agent} session has ended."),
        ),
        Category::ToolCompleted => (
            tool.map_or_else(
                || format!("{agent} finished a step"),
                |t| format!("{t} finished"),
            ),
            format!("{agent} finished a step."),
        ),
        Category::ToolFailed => (
            tool.map_or_else(|| format!("{agent} step failed"), |t| format!("{t} failed")),
            format!("A {agent} step has failed."),
        ),
        Category::ToolActivity => (
            tool.map_or_else(|| format!("{agent} is working"), |t| format!("Running {t}")),
            format!("{agent} is working."),
        ),
        Category::FileActivity => ("File activity".to_owned(), "A file was saved.".to_owned()),
    };

    let project_name = project.map(|p| p.name.as_str());
    let mut parts: Vec<&str> = Vec::with_capacity(3);
    if let Some(name) = project_name {
        parts.push(name);
    }
    if let Some(summary) = event.summary.as_deref().map(str::trim)
        && !summary.is_empty()
    {
        parts.push(summary);
    }
    let detail = parts.join(" · ");
    let body = if category == Category::PermissionRequired {
        // Monarch never answers permission prompts; the user must respond in the agent.
        let hint = format!("Respond in {agent} to continue.");
        if detail.is_empty() {
            hint
        } else {
            format!("{detail}. {hint}")
        }
    } else if detail.is_empty() {
        title.clone()
    } else {
        detail
    };

    Alert {
        category,
        agent: event.agent,
        session_id: event.session_id.clone(),
        event_seq: event.seq,
        occurred_at_ms: event.occurred_at_ms,
        workspace: project
            .map(|p| p.path.clone())
            .or_else(|| session.workspace.clone()),
        title: single_line(&title, 120),
        body: single_line(&body, MAX_BODY_CHARS),
        speech,
    }
}

/// Collapses whitespace (including newlines and control characters) and truncates to
/// `max_chars` characters with an ellipsis.
#[must_use]
pub fn single_line(text: &str, max_chars: usize) -> String {
    let collapsed = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut truncated: String = collapsed
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect();
    truncated.truncate(truncated.trim_end().len());
    truncated.push('…');
    truncated
}

#[cfg(test)]
mod tests {
    use monarch_events::SessionState;

    use super::*;

    pub(crate) fn event(kind: EventKind, outcome: Option<Outcome>) -> StoredEvent {
        StoredEvent {
            seq: 7,
            agent: AgentKind::ClaudeCode,
            event_id: "e1".into(),
            session_id: "s1".into(),
            kind,
            occurred_at_ms: 1_000,
            received_at_ms: 1_000,
            tool_name: None,
            summary: None,
            outcome,
        }
    }

    pub(crate) fn session() -> SessionRecord {
        SessionRecord {
            agent: AgentKind::ClaudeCode,
            session_id: "s1".into(),
            project_id: None,
            workspace: Some("C:\\work\\demo".into()),
            state: SessionState::Running,
            current_tool: None,
            started_at_ms: 1,
            last_event_at_ms: 1,
            state_changed_at_ms: 1,
            ended_at_ms: None,
        }
    }

    fn project() -> ProjectRecord {
        ProjectRecord {
            id: 1,
            path: "C:\\work\\demo".into(),
            name: "demo".into(),
            first_seen_at_ms: 1,
            last_activity_at_ms: 1,
        }
    }

    #[test]
    fn categorizes_every_event_kind() {
        use Category as C;
        let cases = [
            (EventKind::SessionStarted, None, C::AgentStarted),
            (EventKind::ActivityStarted, None, C::ToolActivity),
            (EventKind::ActivityNoted, None, C::FileActivity),
            (EventKind::ActivityCompleted, None, C::ToolCompleted),
            (
                EventKind::ActivityCompleted,
                Some(Outcome::Failure),
                C::ToolFailed,
            ),
            (EventKind::PermissionRequired, None, C::PermissionRequired),
            (EventKind::TaskCompleted, None, C::TaskCompleted),
            (EventKind::AgentError, None, C::AgentError),
            (EventKind::SessionEnded, None, C::SessionEnded),
            (
                EventKind::BuildCompleted,
                Some(Outcome::Failure),
                C::BuildFailed,
            ),
            (
                EventKind::BuildCompleted,
                Some(Outcome::Success),
                C::BuildCompleted,
            ),
            (
                EventKind::TestCompleted,
                Some(Outcome::Failure),
                C::TestsFailed,
            ),
            (EventKind::TestCompleted, None, C::TestsCompleted),
        ];
        for (kind, outcome, category) in cases {
            assert_eq!(category_of(kind, outcome), category, "{kind:?} {outcome:?}");
        }
    }

    #[test]
    fn speech_matches_the_product_examples() {
        let speech = |kind, outcome| classify(&event(kind, outcome), &session(), None).speech;
        assert_eq!(
            speech(EventKind::TaskCompleted, None),
            "Claude Code has completed its task."
        );
        assert_eq!(
            speech(EventKind::BuildCompleted, Some(Outcome::Failure)),
            "Your build has failed."
        );
        assert_eq!(
            speech(EventKind::TestCompleted, Some(Outcome::Success)),
            "Your tests have passed."
        );
        assert_eq!(
            speech(EventKind::TestCompleted, None),
            "Your tests have finished.",
            "an unknown outcome is never announced as a pass"
        );
        let mut antigravity = event(EventKind::PermissionRequired, None);
        antigravity.agent = AgentKind::Antigravity;
        assert_eq!(
            classify(&antigravity, &session(), None).speech,
            "Antigravity requires your attention."
        );
    }

    #[test]
    fn permission_body_points_to_the_agent_and_never_reads_summaries_aloud() {
        let mut e = event(EventKind::PermissionRequired, None);
        e.summary = Some("Needs permission: rm -rf build\nsecond line".into());
        let alert = classify(&e, &session(), Some(&project()));
        assert_eq!(alert.title, "Claude Code needs your approval");
        assert_eq!(
            alert.body,
            "demo · Needs permission: rm -rf build second line. Respond in Claude Code to continue."
        );
        assert!(!alert.speech.contains("rm"));
        assert_eq!(alert.workspace.as_deref(), Some("C:\\work\\demo"));
        assert_eq!(alert.event_seq, 7);
    }

    #[test]
    fn body_falls_back_to_the_title() {
        let alert = classify(&event(EventKind::TaskCompleted, None), &session(), None);
        assert_eq!(alert.body, alert.title);
        assert_eq!(alert.workspace.as_deref(), Some("C:\\work\\demo"));
    }

    #[test]
    fn single_line_collapses_and_truncates() {
        assert_eq!(single_line("  a\n\tb\u{7}c  ", 10), "a b c");
        let long = "x".repeat(300);
        let out = single_line(&long, 10);
        assert_eq!(out.chars().count(), 10);
        assert!(out.ends_with('…'));
        assert_eq!(single_line("ééééé", 3), "éé…");
    }
}
