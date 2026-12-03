//! Local development analytics, computed only from recorded events.
//!
//! Definitions (also shown in the UI):
//! - **Tasks completed**: `task_completed` events (the agent reported it finished its task).
//! - **Failed tasks**: `agent_error` events (the agent stopped with an error).
//! - **Failures**: failed tasks plus failed tool steps, builds and test runs.
//! - **Sessions**: distinct sessions with at least one event in the period.
//! - **Active sessions**: sessions that have not finished right now.
//! - **Step success rate**: succeeded / (succeeded + failed) tool steps with a reported
//!   outcome. Steps without an outcome are not counted, and no rate is shown without data.
//!
//! Nothing is estimated: there are no progress or completion percentages.

use std::collections::{BTreeMap, HashMap};

use monarch_events::{AgentKind, EventKind, Outcome};
use monarch_storage::{ActivityCount, DailySessions, ProjectRecord, SessionRecord, SessionTotal};
use serde::Serialize;

use crate::time::DayRange;

/// Most projects listed.
pub const MAX_PROJECTS: usize = 20;
/// Longest analytics period, in days.
pub const MAX_DAYS: u32 = 90;

/// Event counters shared by every breakdown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    pub events: u64,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
    pub steps_succeeded: u64,
    pub steps_failed: u64,
    /// Tool steps that finished without a reported outcome.
    pub steps_unknown: u64,
    pub builds_passed: u64,
    pub builds_failed: u64,
    pub tests_passed: u64,
    pub tests_failed: u64,
    pub permission_requests: u64,
}

impl Counters {
    fn add(&mut self, kind: EventKind, outcome: Option<Outcome>, count: u64) {
        self.events += count;
        let failed = outcome == Some(Outcome::Failure);
        let passed = outcome == Some(Outcome::Success);
        match kind {
            EventKind::TaskCompleted => self.tasks_completed += count,
            EventKind::AgentError => self.tasks_failed += count,
            EventKind::PermissionRequired => self.permission_requests += count,
            EventKind::ActivityCompleted if failed => self.steps_failed += count,
            EventKind::ActivityCompleted if passed => self.steps_succeeded += count,
            EventKind::ActivityCompleted => self.steps_unknown += count,
            EventKind::BuildCompleted if failed => self.builds_failed += count,
            EventKind::BuildCompleted if passed => self.builds_passed += count,
            EventKind::TestCompleted if failed => self.tests_failed += count,
            EventKind::TestCompleted if passed => self.tests_passed += count,
            _ => {}
        }
    }

    /// Failed tasks, steps, builds and test runs.
    #[must_use]
    pub const fn failures(&self) -> u64 {
        self.tasks_failed + self.steps_failed + self.builds_failed + self.tests_failed
    }

    /// Measured share of tool steps that succeeded, if any step reported an outcome.
    #[must_use]
    pub fn step_success_rate(&self) -> Option<f64> {
        let known = self.steps_succeeded + self.steps_failed;
        #[allow(clippy::cast_precision_loss)] // Counts are far below 2^52.
        (known > 0).then(|| self.steps_succeeded as f64 / known as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStats {
    pub agent: AgentKind,
    pub sessions: u64,
    pub active_sessions: u64,
    #[serde(flatten)]
    pub counters: Counters,
    pub failures: u64,
    pub step_success_rate: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStats {
    /// `None` for activity outside any known project.
    pub project_id: Option<i64>,
    pub name: String,
    pub sessions: u64,
    #[serde(flatten)]
    pub counters: Counters,
    pub failures: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayStats {
    /// Local day, `YYYY-MM-DD`.
    pub day: String,
    pub sessions: u64,
    pub events: u64,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
    pub failures: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekStats {
    pub first_day: String,
    pub last_day: String,
    pub events: u64,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
    pub failures: u64,
}

/// Analytics for a period of whole local days ending today.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analytics {
    pub first_day: String,
    pub last_day: String,
    pub days: u32,
    pub totals: Counters,
    pub failures: u64,
    pub sessions: u64,
    /// Sessions that have not finished, right now (independent of the period).
    pub active_sessions: u64,
    pub step_success_rate: Option<f64>,
    pub agents: Vec<AgentStats>,
    pub projects: Vec<ProjectStats>,
    pub daily: Vec<DayStats>,
    /// Consecutive 7-day periods ending today (the oldest may be shorter).
    pub weekly: Vec<WeekStats>,
}

/// Everything [`build`] needs, as read from storage.
pub struct Inputs<'a> {
    pub range: DayRange,
    pub counts: &'a [ActivityCount],
    pub daily_sessions: &'a [DailySessions],
    pub session_totals: &'a [SessionTotal],
    pub live_sessions: &'a [SessionRecord],
    pub projects: &'a [ProjectRecord],
}

#[must_use]
pub fn build(inputs: &Inputs<'_>) -> Analytics {
    let labels = inputs.range.labels();
    let mut totals = Counters::default();
    let mut by_agent: HashMap<AgentKind, Counters> = HashMap::new();
    let mut by_project: HashMap<Option<i64>, Counters> = HashMap::new();
    let mut by_day: BTreeMap<&str, Counters> = labels
        .iter()
        .map(|day| (day.as_str(), Counters::default()))
        .collect();

    for row in inputs.counts {
        let count = u64::try_from(row.count).unwrap_or(0);
        totals.add(row.kind, row.outcome, count);
        by_agent
            .entry(row.agent)
            .or_default()
            .add(row.kind, row.outcome, count);
        by_project
            .entry(row.project_id)
            .or_default()
            .add(row.kind, row.outcome, count);
        if let Some(day) = by_day.get_mut(row.day.as_str()) {
            day.add(row.kind, row.outcome, count);
        }
    }

    let mut day_sessions: HashMap<&str, u64> = HashMap::new();
    for row in inputs.daily_sessions {
        *day_sessions.entry(row.day.as_str()).or_default() +=
            u64::try_from(row.sessions).unwrap_or(0);
    }
    let mut agent_sessions: HashMap<AgentKind, u64> = HashMap::new();
    let mut project_sessions: HashMap<Option<i64>, u64> = HashMap::new();
    for row in inputs.session_totals {
        let n = u64::try_from(row.sessions).unwrap_or(0);
        *agent_sessions.entry(row.agent).or_default() += n;
        *project_sessions.entry(row.project_id).or_default() += n;
    }
    let mut live: HashMap<AgentKind, u64> = HashMap::new();
    for session in inputs.live_sessions {
        *live.entry(session.agent).or_default() += 1;
    }

    let agents = [
        AgentKind::ClaudeCode,
        AgentKind::Antigravity,
        AgentKind::Vscode,
    ]
    .into_iter()
    .map(|agent| {
        let counters = by_agent.get(&agent).copied().unwrap_or_default();
        AgentStats {
            agent,
            sessions: agent_sessions.get(&agent).copied().unwrap_or(0),
            active_sessions: live.get(&agent).copied().unwrap_or(0),
            failures: counters.failures(),
            step_success_rate: counters.step_success_rate(),
            counters,
        }
    })
    .collect();

    let names: HashMap<i64, &str> = inputs
        .projects
        .iter()
        .map(|p| (p.id, p.name.as_str()))
        .collect();
    let mut projects: Vec<ProjectStats> = by_project
        .into_iter()
        .map(|(project_id, counters)| ProjectStats {
            project_id,
            name: project_id
                .and_then(|id| names.get(&id).copied())
                .unwrap_or("No project")
                .to_owned(),
            sessions: project_sessions.get(&project_id).copied().unwrap_or(0),
            failures: counters.failures(),
            counters,
        })
        .collect();
    projects.sort_by(|a, b| {
        b.counters
            .events
            .cmp(&a.counters.events)
            .then_with(|| a.name.cmp(&b.name))
    });
    projects.truncate(MAX_PROJECTS);

    let daily: Vec<DayStats> = by_day
        .iter()
        .map(|(day, c)| DayStats {
            day: (*day).to_owned(),
            sessions: day_sessions.get(day).copied().unwrap_or(0),
            events: c.events,
            tasks_completed: c.tasks_completed,
            tasks_failed: c.tasks_failed,
            failures: c.failures(),
        })
        .collect();

    // Weeks end today, so the most recent week is always complete.
    let mut weekly: Vec<WeekStats> = daily
        .rchunks(7)
        .map(|week| WeekStats {
            first_day: week.first().map(|d| d.day.clone()).unwrap_or_default(),
            last_day: week.last().map(|d| d.day.clone()).unwrap_or_default(),
            events: week.iter().map(|d| d.events).sum(),
            tasks_completed: week.iter().map(|d| d.tasks_completed).sum(),
            tasks_failed: week.iter().map(|d| d.tasks_failed).sum(),
            failures: week.iter().map(|d| d.failures).sum(),
        })
        .collect();
    weekly.reverse();

    Analytics {
        first_day: labels.first().cloned().unwrap_or_default(),
        last_day: labels.last().cloned().unwrap_or_default(),
        days: inputs.range.days,
        failures: totals.failures(),
        step_success_rate: totals.step_success_rate(),
        totals,
        sessions: agent_sessions.values().sum(),
        active_sessions: inputs.live_sessions.len() as u64,
        agents,
        projects,
        daily,
        weekly,
    }
}

#[cfg(test)]
mod tests {
    use monarch_events::SessionState;

    use super::*;

    fn count(
        day: &str,
        agent: AgentKind,
        project_id: Option<i64>,
        kind: EventKind,
        outcome: Option<Outcome>,
        count: i64,
    ) -> ActivityCount {
        ActivityCount {
            day: day.into(),
            agent,
            project_id,
            kind,
            outcome,
            count,
        }
    }

    fn live(agent: AgentKind) -> SessionRecord {
        SessionRecord {
            agent,
            session_id: "live".into(),
            project_id: None,
            workspace: None,
            state: SessionState::Running,
            current_tool: None,
            started_at_ms: 1,
            last_event_at_ms: 1,
            state_changed_at_ms: 1,
            ended_at_ms: None,
        }
    }

    fn range(days: u32) -> DayRange {
        // Ends 2026-12-02 (day 20789).
        DayRange {
            first_day: 20_789 - i64::from(days) + 1,
            days,
            utc_offset_ms: 0,
        }
    }

    #[test]
    fn aggregates_totals_agents_projects_and_days() {
        use AgentKind::{Antigravity as A, ClaudeCode as C};
        let counts = [
            count("2026-12-01", C, Some(1), EventKind::TaskCompleted, None, 2),
            count(
                "2026-12-01",
                C,
                Some(1),
                EventKind::ActivityCompleted,
                Some(Outcome::Success),
                8,
            ),
            count(
                "2026-12-01",
                C,
                Some(1),
                EventKind::ActivityCompleted,
                Some(Outcome::Failure),
                2,
            ),
            count(
                "2026-12-01",
                C,
                Some(1),
                EventKind::ActivityCompleted,
                None,
                5,
            ),
            count("2026-12-02", A, None, EventKind::AgentError, None, 1),
            count(
                "2026-12-02",
                C,
                Some(1),
                EventKind::TestCompleted,
                Some(Outcome::Failure),
                1,
            ),
        ];
        let daily_sessions = [
            DailySessions {
                day: "2026-12-01".into(),
                agent: C,
                sessions: 2,
            },
            DailySessions {
                day: "2026-12-02".into(),
                agent: A,
                sessions: 1,
            },
            DailySessions {
                day: "2026-12-02".into(),
                agent: C,
                sessions: 1,
            },
        ];
        let totals = [
            SessionTotal {
                agent: C,
                project_id: Some(1),
                sessions: 2,
            },
            SessionTotal {
                agent: A,
                project_id: None,
                sessions: 1,
            },
        ];
        let projects = [ProjectRecord {
            id: 1,
            path: "C:\\work\\api".into(),
            name: "api".into(),
            first_seen_at_ms: 1,
            last_activity_at_ms: 1,
        }];
        let analytics = build(&Inputs {
            range: range(2),
            counts: &counts,
            daily_sessions: &daily_sessions,
            session_totals: &totals,
            live_sessions: &[live(A)],
            projects: &projects,
        });

        assert_eq!(
            (analytics.first_day.as_str(), analytics.last_day.as_str()),
            ("2026-12-01", "2026-12-02")
        );
        assert_eq!(analytics.totals.tasks_completed, 2);
        assert_eq!(analytics.totals.tasks_failed, 1);
        assert_eq!(analytics.failures, 1 + 2 + 1);
        assert_eq!(analytics.sessions, 3);
        assert_eq!(analytics.active_sessions, 1);
        assert_eq!(
            analytics.step_success_rate,
            Some(0.8),
            "unknown outcomes are excluded"
        );

        let claude = &analytics.agents[0];
        assert_eq!(
            (claude.agent, claude.sessions, claude.active_sessions),
            (C, 2, 0)
        );
        let antigravity = &analytics.agents[1];
        assert_eq!(
            (
                antigravity.sessions,
                antigravity.active_sessions,
                antigravity.counters.tasks_failed
            ),
            (1, 1, 1)
        );
        assert_eq!(antigravity.step_success_rate, None, "no rate without data");
        assert_eq!(analytics.agents[2].counters, Counters::default());

        assert_eq!(analytics.projects[0].name, "api");
        assert_eq!(analytics.projects[0].sessions, 2);
        assert_eq!(analytics.projects[1].name, "No project");

        assert_eq!(
            analytics
                .daily
                .iter()
                .map(|d| (d.day.as_str(), d.sessions, d.failures))
                .collect::<Vec<_>>(),
            [("2026-12-01", 2, 2), ("2026-12-02", 2, 2)]
        );
    }

    #[test]
    fn fills_empty_days_and_groups_weeks_ending_today() {
        let analytics = build(&Inputs {
            range: range(10),
            counts: &[count(
                "2026-12-02",
                AgentKind::Vscode,
                None,
                EventKind::TaskCompleted,
                None,
                4,
            )],
            daily_sessions: &[],
            session_totals: &[],
            live_sessions: &[],
            projects: &[],
        });
        assert_eq!(analytics.daily.len(), 10);
        assert!(analytics.daily[..9].iter().all(|d| d.events == 0));
        assert_eq!(analytics.weekly.len(), 2);
        assert_eq!(analytics.weekly[0].first_day, "2026-11-23");
        assert_eq!(analytics.weekly[0].last_day, "2026-11-25");
        assert_eq!(analytics.weekly[1].first_day, "2026-11-26");
        assert_eq!(analytics.weekly[1].last_day, "2026-12-02");
        assert_eq!(analytics.weekly[1].tasks_completed, 4);
        assert_eq!(analytics.step_success_rate, None);
    }
}
