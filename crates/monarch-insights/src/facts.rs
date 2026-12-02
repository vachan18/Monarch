//! Observed facts: what Monarch recorded, described without interpretation.
//!
//! Everything here is computed locally from stored events. It is the content of every summary
//! when AI is off, the "Observed" section when AI is on, and the only input the AI receives.

use std::collections::HashMap;

use monarch_events::{AgentKind, EventKind, Outcome};
use monarch_storage::StoredEvent;
use serde::Serialize;

use crate::sanitize::{Sanitizer, truncate};

/// Longest event detail kept, in characters.
pub const MAX_DETAIL_CHARS: usize = 140;
/// Longest observed notification context, in characters.
pub const MAX_CONTEXT_CHARS: usize = 240;

/// User-facing agent name.
#[must_use]
pub const fn agent_label(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "Claude Code",
        AgentKind::Antigravity => "Antigravity",
        AgentKind::Vscode => "VS Code",
    }
}

/// One event, reduced to sanitized facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactEvent {
    pub at_ms: i64,
    pub agent: AgentKind,
    pub kind: EventKind,
    pub outcome: Option<Outcome>,
    pub tool: Option<String>,
    /// The event summary, redacted and shortened.
    pub detail: Option<String>,
    pub project: Option<String>,
}

impl FactEvent {
    #[must_use]
    pub fn new(event: &StoredEvent, project: Option<&str>, sanitizer: &Sanitizer) -> Self {
        let clean = |text: &str| {
            let text = sanitizer.text(text, MAX_DETAIL_CHARS);
            (!text.is_empty()).then_some(text)
        };
        Self {
            at_ms: event.occurred_at_ms,
            agent: event.agent,
            kind: event.kind,
            outcome: event.outcome,
            tool: event.tool_name.as_deref().and_then(&clean),
            detail: event.summary.as_deref().and_then(clean),
            project: project.and_then(clean),
        }
    }

    fn failed(&self) -> bool {
        self.outcome == Some(Outcome::Failure)
    }

    /// A short factual description, for example `Bash failed: npm test`. Without
    /// `with_detail`, the event summary is left out.
    #[must_use]
    pub fn describe(&self, with_detail: bool) -> String {
        let tool = self.tool.as_deref();
        let detail = if with_detail {
            self.detail.as_deref()
        } else {
            None
        };
        let base = match self.kind {
            EventKind::SessionStarted => "Session started".to_owned(),
            EventKind::SessionEnded => "Session ended".to_owned(),
            EventKind::ActivityStarted => tool.map_or_else(
                || "Started work".to_owned(),
                |tool| format!("Started {tool}"),
            ),
            EventKind::ActivityCompleted => {
                let verb = match self.outcome {
                    Some(Outcome::Failure) => "failed",
                    Some(Outcome::Success) => "succeeded",
                    None => "finished",
                };
                format!("{} {verb}", tool.unwrap_or("Step"))
            }
            EventKind::ActivityNoted => "Noted".to_owned(),
            EventKind::PermissionRequired => "Waiting for permission or input".to_owned(),
            EventKind::TaskCompleted => "Task completed".to_owned(),
            EventKind::AgentError => "Agent error".to_owned(),
            EventKind::BuildCompleted => format!("Build {}", outcome_word(self.outcome)),
            EventKind::TestCompleted => format!("Tests {}", outcome_word(self.outcome)),
        };
        match detail {
            Some(detail) => format!("{base}: {detail}"),
            None => base,
        }
    }

    /// Whether this event says something about the work (not just "a tool started").
    fn notable(&self) -> bool {
        !matches!(
            self.kind,
            EventKind::ActivityStarted | EventKind::SessionStarted
        )
    }
}

const fn outcome_word(outcome: Option<Outcome>) -> &'static str {
    match outcome {
        Some(Outcome::Success) => "passed",
        Some(Outcome::Failure) => "failed",
        None => "finished",
    }
}

/// Passed / failed / unknown counts of builds or test runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    pub passed: u64,
    pub failed: u64,
    pub unknown: u64,
}

impl Tally {
    fn add(&mut self, outcome: Option<Outcome>) {
        match outcome {
            Some(Outcome::Success) => self.passed += 1,
            Some(Outcome::Failure) => self.failed += 1,
            None => self.unknown += 1,
        }
    }

    fn total(self) -> u64 {
        self.passed + self.failed + self.unknown
    }

    fn describe(self, noun: &str) -> Option<String> {
        if self.total() == 0 {
            return None;
        }
        let mut parts = Vec::new();
        if self.passed > 0 {
            parts.push(format!("{} passed", self.passed));
        }
        if self.failed > 0 {
            parts.push(format!("{} failed", self.failed));
        }
        if self.unknown > 0 {
            parts.push(format!("{} with unknown result", self.unknown));
        }
        Some(format!("{noun}: {}.", parts.join(", ")))
    }
}

/// Counts and highlights of a set of events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Digest {
    pub events: u64,
    pub first_at_ms: Option<i64>,
    pub last_at_ms: Option<i64>,
    pub agents: Vec<(AgentKind, u64)>,
    pub projects: Vec<(String, u64)>,
    pub tools: Vec<(String, u64)>,
    pub steps_completed: u64,
    pub steps_failed: u64,
    pub tasks_completed: u64,
    pub agent_errors: u64,
    pub permission_requests: u64,
    pub sessions_started: u64,
    pub sessions_ended: u64,
    pub builds: Tally,
    pub tests: Tally,
    /// Most recent failures, newest last.
    pub failures: Vec<String>,
}

/// Most tools and projects listed by name.
const TOP: usize = 5;
/// Most failures listed.
const MAX_FAILURES: usize = 5;

impl Digest {
    /// Digest including event details in the failure list (for local display).
    #[must_use]
    pub fn from_events(events: &[FactEvent]) -> Self {
        Self::build(events, true)
    }

    /// Digest whose failure list includes event details only if `with_detail` (what is sent
    /// to an AI provider follows the user's "share event details" choice).
    #[must_use]
    pub fn build(events: &[FactEvent], with_detail: bool) -> Self {
        let mut digest = Self {
            events: events.len() as u64,
            first_at_ms: events.iter().map(|e| e.at_ms).min(),
            last_at_ms: events.iter().map(|e| e.at_ms).max(),
            ..Self::default()
        };
        let mut agents: HashMap<AgentKind, u64> = HashMap::new();
        let mut projects: HashMap<&str, u64> = HashMap::new();
        let mut tools: HashMap<&str, u64> = HashMap::new();
        for event in events {
            *agents.entry(event.agent).or_default() += 1;
            if let Some(project) = &event.project {
                *projects.entry(project).or_default() += 1;
            }
            match event.kind {
                EventKind::ActivityCompleted => {
                    if let Some(tool) = &event.tool {
                        *tools.entry(tool).or_default() += 1;
                    }
                    if event.failed() {
                        digest.steps_failed += 1;
                    } else {
                        digest.steps_completed += 1;
                    }
                }
                EventKind::TaskCompleted => digest.tasks_completed += 1,
                EventKind::AgentError => digest.agent_errors += 1,
                EventKind::PermissionRequired => digest.permission_requests += 1,
                EventKind::SessionStarted => digest.sessions_started += 1,
                EventKind::SessionEnded => digest.sessions_ended += 1,
                EventKind::BuildCompleted => digest.builds.add(event.outcome),
                EventKind::TestCompleted => digest.tests.add(event.outcome),
                EventKind::ActivityStarted | EventKind::ActivityNoted => {}
            }
            if event.failed() || event.kind == EventKind::AgentError {
                digest.failures.push(event.describe(with_detail));
            }
        }
        let skip = digest.failures.len().saturating_sub(MAX_FAILURES);
        digest.failures.drain(..skip);
        let mut agents: Vec<(AgentKind, u64)> = agents.into_iter().collect();
        agents.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.as_str().cmp(b.0.as_str())));
        digest.agents = agents;
        digest.projects = ranked(projects.into_iter().map(|(k, v)| (k.to_owned(), v)), TOP);
        digest.tools = ranked(tools.into_iter().map(|(k, v)| (k.to_owned(), v)), TOP);
        digest
    }

    /// Observed facts as short sentences. Empty when there were no events.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        if self.events == 0 {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let agents = self
            .agents
            .iter()
            .map(|(agent, n)| format!("{} ({n})", agent_label(*agent)))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!(
            "{} recorded event{} from {agents}.",
            self.events,
            plural(self.events)
        ));
        if !self.projects.is_empty() {
            lines.push(format!("Projects: {}.", counted(&self.projects)));
        }
        let mut outcomes = Vec::new();
        if self.tasks_completed > 0 {
            outcomes.push(format!(
                "{} task{} completed",
                self.tasks_completed,
                plural(self.tasks_completed)
            ));
        }
        if self.agent_errors > 0 {
            outcomes.push(format!(
                "{} agent error{}",
                self.agent_errors,
                plural(self.agent_errors)
            ));
        }
        if self.permission_requests > 0 {
            outcomes.push(format!(
                "{} permission or input request{}",
                self.permission_requests,
                plural(self.permission_requests)
            ));
        }
        if !outcomes.is_empty() {
            lines.push(format!("{}.", capitalize(&outcomes.join(", "))));
        }
        if self.steps_completed + self.steps_failed > 0 {
            let mut line = format!(
                "Tool steps: {} completed, {} failed.",
                self.steps_completed, self.steps_failed
            );
            if !self.tools.is_empty() {
                line.push_str(&format!(" Most used: {}.", counted(&self.tools)));
            }
            lines.push(line);
        }
        lines.extend(self.builds.describe("Builds"));
        lines.extend(self.tests.describe("Test runs"));
        if self.sessions_started + self.sessions_ended > 0 {
            lines.push(format!(
                "Sessions: {} started, {} ended.",
                self.sessions_started, self.sessions_ended
            ));
        }
        if !self.failures.is_empty() {
            lines.push(format!("Recent failures: {}.", self.failures.join("; ")));
        }
        lines
    }
}

/// Context for a notification: the latest notable steps before the event that raised it,
/// for example `Edit succeeded: auth.ts · Tests failed`. `None` without such steps.
#[must_use]
pub fn observed_context(events_before: &[FactEvent]) -> Option<String> {
    let steps: Vec<String> = events_before
        .iter()
        .rev()
        .filter(|e| e.notable())
        .take(4)
        .map(|e| e.describe(true))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if steps.is_empty() {
        return None;
    }
    Some(truncate(
        &format!("Recent steps: {}", steps.join(" · ")),
        MAX_CONTEXT_CHARS,
    ))
}

fn ranked<K: Ord>(items: impl Iterator<Item = (K, u64)>, top: usize) -> Vec<(K, u64)> {
    let mut items: Vec<(K, u64)> = items.collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(top);
    items
}

fn counted(items: &[(String, u64)]) -> String {
    items
        .iter()
        .map(|(name, n)| format!("{name} ×{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

const fn plural(n: u64) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn fact(kind: EventKind, tool: Option<&str>, outcome: Option<Outcome>) -> FactEvent {
        FactEvent {
            at_ms: 1_000,
            agent: AgentKind::ClaudeCode,
            kind,
            outcome,
            tool: tool.map(str::to_owned),
            detail: None,
            project: Some("api".into()),
        }
    }

    fn with_detail(mut event: FactEvent, detail: &str) -> FactEvent {
        event.detail = Some(detail.into());
        event
    }

    #[test]
    fn sanitizes_stored_events() {
        let stored = StoredEvent {
            seq: 1,
            agent: AgentKind::ClaudeCode,
            event_id: "e".into(),
            session_id: "s".into(),
            kind: EventKind::ActivityCompleted,
            occurred_at_ms: 5,
            received_at_ms: 5,
            tool_name: Some("Edit".into()),
            summary: Some("Edit C:\\Users\\bob\\api\\auth.ts token=supersecretvalue".into()),
            outcome: Some(Outcome::Success),
        };
        let fact = FactEvent::new(&stored, Some("api"), &Sanitizer::without_env());
        let detail = fact.detail.expect("detail");
        assert!(detail.starts_with("Edit auth.ts"), "{detail}");
        assert!(!detail.contains("bob") && !detail.contains("supersecret"));
    }

    #[test]
    fn describes_events_factually() {
        let failed = with_detail(
            fact(
                EventKind::ActivityCompleted,
                Some("Bash"),
                Some(Outcome::Failure),
            ),
            "npm test",
        );
        assert_eq!(failed.describe(true), "Bash failed: npm test");
        assert_eq!(failed.describe(false), "Bash failed");
        assert_eq!(
            fact(EventKind::TestCompleted, None, None).describe(true),
            "Tests finished",
            "an unknown outcome is never reported as a pass"
        );
        assert_eq!(
            fact(EventKind::BuildCompleted, None, Some(Outcome::Success)).describe(true),
            "Build passed"
        );
    }

    #[test]
    fn digests_counts_and_failures() {
        let events = vec![
            fact(EventKind::SessionStarted, None, None),
            fact(
                EventKind::ActivityCompleted,
                Some("Edit"),
                Some(Outcome::Success),
            ),
            fact(EventKind::ActivityCompleted, Some("Edit"), None),
            fact(
                EventKind::ActivityCompleted,
                Some("Bash"),
                Some(Outcome::Failure),
            ),
            fact(EventKind::TestCompleted, None, Some(Outcome::Failure)),
            fact(EventKind::TestCompleted, None, Some(Outcome::Success)),
            fact(EventKind::TaskCompleted, None, None),
        ];
        let digest = Digest::from_events(&events);
        assert_eq!(digest.events, 7);
        assert_eq!(digest.steps_completed, 2);
        assert_eq!(digest.steps_failed, 1);
        assert_eq!(
            digest.tools,
            [("Edit".to_owned(), 2), ("Bash".to_owned(), 1)]
        );
        assert_eq!(
            digest.tests,
            Tally {
                passed: 1,
                failed: 1,
                unknown: 0
            }
        );
        assert_eq!(digest.failures, ["Bash failed", "Tests failed"]);
        assert_eq!(
            digest.lines(),
            [
                "7 recorded events from Claude Code (7).",
                "Projects: api ×7.",
                "1 task completed.",
                "Tool steps: 2 completed, 1 failed. Most used: Edit ×2, Bash ×1.",
                "Test runs: 1 passed, 1 failed.",
                "Sessions: 1 started, 0 ended.",
                "Recent failures: Bash failed; Tests failed.",
            ]
        );
        assert!(Digest::from_events(&[]).lines().is_empty());
    }

    #[test]
    fn keeps_only_the_latest_failures() {
        let events: Vec<_> = (0..8)
            .map(|n| {
                with_detail(
                    fact(
                        EventKind::ActivityCompleted,
                        Some("Bash"),
                        Some(Outcome::Failure),
                    ),
                    &format!("run {n}"),
                )
            })
            .collect();
        let digest = Digest::from_events(&events);
        assert_eq!(digest.failures.len(), MAX_FAILURES);
        assert_eq!(
            digest.failures.last().map(String::as_str),
            Some("Bash failed: run 7")
        );
    }

    #[test]
    fn notification_context_lists_recent_notable_steps() {
        let events = vec![
            fact(EventKind::ActivityStarted, Some("Edit"), None),
            with_detail(
                fact(
                    EventKind::ActivityCompleted,
                    Some("Edit"),
                    Some(Outcome::Success),
                ),
                "auth.ts",
            ),
            fact(EventKind::ActivityStarted, Some("Bash"), None),
            fact(EventKind::TestCompleted, None, Some(Outcome::Failure)),
        ];
        assert_eq!(
            observed_context(&events).as_deref(),
            Some("Recent steps: Edit succeeded: auth.ts · Tests failed")
        );
        assert_eq!(
            observed_context(&[fact(EventKind::ActivityStarted, Some("Bash"), None)]),
            None
        );
    }
}
