//! Read models for analytics and summaries, the AI summary cache and notification context.
//!
//! Analytics are aggregated in SQL (one row per day/agent/project/kind/outcome) so the amount
//! of data read stays small however many events are stored. Day boundaries are computed with
//! a caller-supplied UTC offset, which keeps the queries deterministic and testable.

use monarch_events::{AgentKind, EventKind, Outcome};
use sqlx::Row;

use crate::activity::{
    EVENT_COLUMNS, PROJECT_COLUMNS, SESSION_COLUMNS, agent_column, corrupt, event_from_row,
    project_from_row, session_from_row,
};
use crate::{Database, ProjectRecord, SessionRecord, StorageError, StoredEvent};

/// States of a session that has not finished: the agent may still be working.
const LIVE_STATES: &str = "'detected', 'starting', 'running', 'waiting_for_input'";

/// Number of events of one kind and outcome, for one local day, agent and project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityCount {
    /// Local calendar day, `YYYY-MM-DD`.
    pub day: String,
    pub agent: AgentKind,
    pub project_id: Option<i64>,
    pub kind: EventKind,
    pub outcome: Option<Outcome>,
    pub count: i64,
}

/// Distinct sessions with at least one event on a local day, per agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailySessions {
    pub day: String,
    pub agent: AgentKind,
    pub sessions: i64,
}

/// Distinct sessions with at least one event in a range, per agent and project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTotal {
    pub agent: AgentKind,
    pub project_id: Option<i64>,
    pub sessions: i64,
}

/// A stored event together with the project of its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEvent {
    pub event: StoredEvent,
    pub project_id: Option<i64>,
}

/// Which events [`Database::events_between`] returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EventFilter {
    /// Only events of sessions in this project.
    pub project_id: Option<i64>,
    /// Only agent errors and events with a failure outcome.
    pub failures_only: bool,
}

/// A cached AI summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedSummary {
    pub text: String,
    pub created_at_ms: i64,
}

/// Identifies one AI summary in the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryKey<'a> {
    pub scope: &'a str,
    pub scope_key: &'a str,
    pub input_hash: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
}

impl Database {
    /// Event counts in `[from_ms, to_ms)`, grouped by local day (shifted by
    /// `utc_offset_ms`), agent, project, kind and outcome.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn activity_counts(
        &self,
        from_ms: i64,
        to_ms: i64,
        utc_offset_ms: i64,
    ) -> Result<Vec<ActivityCount>, StorageError> {
        let rows = sqlx::query(
            "SELECT date((e.occurred_at_ms + ?) / 1000, 'unixepoch') AS day, e.agent, \
             s.project_id, e.kind, e.outcome, COUNT(*) AS count \
             FROM events e JOIN sessions s ON s.agent = e.agent AND s.session_id = e.session_id \
             WHERE e.occurred_at_ms >= ? AND e.occurred_at_ms < ? \
             GROUP BY day, e.agent, s.project_id, e.kind, e.outcome \
             ORDER BY day, e.agent",
        )
        .bind(utc_offset_ms)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let kind: String = row.try_get("kind")?;
                let outcome: Option<String> = row.try_get("outcome")?;
                Ok(ActivityCount {
                    day: row.try_get("day")?,
                    agent: agent_column(row)?,
                    project_id: row.try_get("project_id")?,
                    kind: EventKind::from_wire(&kind).ok_or_else(|| corrupt("kind", &kind))?,
                    outcome: outcome
                        .map(|value| {
                            Outcome::from_wire(&value).ok_or_else(|| corrupt("outcome", &value))
                        })
                        .transpose()?,
                    count: row.try_get("count")?,
                })
            })
            .collect()
    }

    /// Distinct sessions with events per local day and agent in `[from_ms, to_ms)`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown agent.
    pub async fn daily_sessions(
        &self,
        from_ms: i64,
        to_ms: i64,
        utc_offset_ms: i64,
    ) -> Result<Vec<DailySessions>, StorageError> {
        let rows = sqlx::query(
            "SELECT date((occurred_at_ms + ?) / 1000, 'unixepoch') AS day, agent, \
             COUNT(DISTINCT session_id) AS sessions FROM events \
             WHERE occurred_at_ms >= ? AND occurred_at_ms < ? \
             GROUP BY day, agent ORDER BY day, agent",
        )
        .bind(utc_offset_ms)
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(DailySessions {
                    day: row.try_get("day")?,
                    agent: agent_column(row)?,
                    sessions: row.try_get("sessions")?,
                })
            })
            .collect()
    }

    /// Distinct sessions with events in `[from_ms, to_ms)`, per agent and project.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown agent.
    pub async fn session_totals(
        &self,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<SessionTotal>, StorageError> {
        let rows = sqlx::query(
            "SELECT s.agent, s.project_id, COUNT(*) AS sessions FROM sessions s \
             WHERE EXISTS (SELECT 1 FROM events e WHERE e.agent = s.agent \
             AND e.session_id = s.session_id AND e.occurred_at_ms >= ? AND e.occurred_at_ms < ?) \
             GROUP BY s.agent, s.project_id",
        )
        .bind(from_ms)
        .bind(to_ms)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SessionTotal {
                    agent: agent_column(row)?,
                    project_id: row.try_get("project_id")?,
                    sessions: row.try_get("sessions")?,
                })
            })
            .collect()
    }

    /// Sessions that have not finished (detected, starting, running or waiting for input).
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn live_sessions(&self, limit: u32) -> Result<Vec<SessionRecord>, StorageError> {
        let sql = format!(
            "SELECT {SESSION_COLUMNS} FROM sessions WHERE state IN ({LIVE_STATES}) \
             ORDER BY last_event_at_ms DESC LIMIT ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(session_from_row).collect()
    }

    /// One session, outside a write transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or the row holds an unknown wire name.
    pub async fn find_session(
        &self,
        agent: AgentKind,
        session_id: &str,
    ) -> Result<Option<SessionRecord>, StorageError> {
        let sql =
            format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE agent = ? AND session_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(agent.as_str())
            .bind(session_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(session_from_row).transpose()
    }

    /// Projects by id. Unknown ids are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn projects_by_id(&self, ids: &[i64]) -> Result<Vec<ProjectRecord>, StorageError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        // Ids are bound as a JSON array, so the statement text never contains caller data.
        let json = format!(
            "[{}]",
            ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let sql = format!(
            "SELECT {PROJECT_COLUMNS} FROM projects \
             WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(json)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(project_from_row).collect()
    }

    /// The `limit` most recent events of one session, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn session_events(
        &self,
        agent: AgentKind,
        session_id: &str,
        limit: u32,
    ) -> Result<Vec<StoredEvent>, StorageError> {
        let sql = format!(
            "SELECT {EVENT_COLUMNS} FROM (SELECT * FROM events WHERE agent = ? AND session_id = ? \
             ORDER BY occurred_at_ms DESC, id DESC LIMIT ?) ORDER BY occurred_at_ms, id"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(agent.as_str())
            .bind(session_id)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(event_from_row).collect()
    }

    /// The `limit` most recent events in `[from_ms, to_ms)` matching `filter`, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn events_between(
        &self,
        from_ms: i64,
        to_ms: i64,
        filter: EventFilter,
        limit: u32,
    ) -> Result<Vec<ProjectEvent>, StorageError> {
        let sql = "SELECT * FROM (SELECT e.id, e.agent, e.event_id, e.session_id, e.kind, \
             e.occurred_at_ms, e.received_at_ms, e.tool_name, e.summary, e.outcome, \
             s.project_id AS session_project \
             FROM events e JOIN sessions s ON s.agent = e.agent AND s.session_id = e.session_id \
             WHERE e.occurred_at_ms >= ? AND e.occurred_at_ms < ? \
             AND (? IS NULL OR s.project_id = ?) \
             AND (? = 0 OR e.kind = 'agent_error' OR e.outcome = 'failure') \
             ORDER BY e.occurred_at_ms DESC, e.id DESC LIMIT ?) \
             ORDER BY occurred_at_ms, id";
        let rows = sqlx::query(sql)
            .bind(from_ms)
            .bind(to_ms)
            .bind(filter.project_id)
            .bind(filter.project_id)
            .bind(i64::from(filter.failures_only))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter()
            .map(|row| {
                Ok(ProjectEvent {
                    event: event_from_row(row)?,
                    project_id: row.try_get("session_project")?,
                })
            })
            .collect()
    }

    /// A cached AI summary for exactly this input, provider and model.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn cached_summary(
        &self,
        key: SummaryKey<'_>,
    ) -> Result<Option<CachedSummary>, StorageError> {
        let row = sqlx::query(
            "SELECT text, created_at_ms FROM ai_summaries WHERE scope = ? AND scope_key = ? \
             AND input_hash = ? AND provider = ? AND model = ?",
        )
        .bind(key.scope)
        .bind(key.scope_key)
        .bind(key.input_hash)
        .bind(key.provider)
        .bind(key.model)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(CachedSummary {
                text: row.try_get("text")?,
                created_at_ms: row.try_get("created_at_ms")?,
            })
        })
        .transpose()
    }

    /// Stores (or replaces) an AI summary, then keeps only the `keep` newest.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if a statement fails.
    pub async fn store_summary(
        &self,
        key: SummaryKey<'_>,
        text: &str,
        created_at_ms: i64,
        keep: u32,
    ) -> Result<(), StorageError> {
        sqlx::query(
            "INSERT INTO ai_summaries \
             (scope, scope_key, input_hash, provider, model, text, created_at_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (scope, scope_key, input_hash, provider, model) \
             DO UPDATE SET text = excluded.text, created_at_ms = excluded.created_at_ms",
        )
        .bind(key.scope)
        .bind(key.scope_key)
        .bind(key.input_hash)
        .bind(key.provider)
        .bind(key.model)
        .bind(text)
        .bind(created_at_ms)
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "DELETE FROM ai_summaries WHERE id NOT IN \
             (SELECT id FROM ai_summaries ORDER BY created_at_ms DESC, id DESC LIMIT ?)",
        )
        .bind(i64::from(keep))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Deletes every cached AI summary. Returns how many were deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the delete fails.
    pub async fn clear_summaries(&self) -> Result<u64, StorageError> {
        let result = sqlx::query("DELETE FROM ai_summaries")
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
    }

    /// Sets the locally built context of a notification. Returns whether it exists.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the update fails.
    pub async fn set_notification_observed_context(
        &self,
        id: i64,
        context: &str,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE notifications SET observed_context = ? WHERE id = ?")
            .bind(context)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Sets the AI interpretation of a notification. Returns whether it exists.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the update fails.
    pub async fn set_notification_ai_context(
        &self,
        id: i64,
        context: &str,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE notifications SET ai_context = ? WHERE id = ?")
            .bind(context)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use monarch_events::SessionState;

    use super::*;
    use crate::{NewEvent, NewNotification};

    const DAY: i64 = 86_400_000;
    /// 2026-12-01T00:00:00Z.
    const DEC_1: i64 = 1_796_083_200_000;

    fn session(agent: AgentKind, id: &str, project_id: Option<i64>) -> SessionRecord {
        SessionRecord {
            agent,
            session_id: id.into(),
            project_id,
            workspace: None,
            state: SessionState::Running,
            current_tool: None,
            started_at_ms: DEC_1,
            last_event_at_ms: DEC_1,
            state_changed_at_ms: DEC_1,
            ended_at_ms: None,
        }
    }

    struct Seed<'a> {
        agent: AgentKind,
        session: &'a str,
        kind: EventKind,
        at: i64,
        outcome: Option<Outcome>,
    }

    async fn seeded() -> (Database, i64) {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        let project = tx
            .upsert_project("c:/work/api", "C:\\work\\api", "api", DEC_1)
            .await
            .expect("project");
        let mut done = session(AgentKind::ClaudeCode, "c1", Some(project.id));
        done.state = SessionState::Completed;
        tx.save_session(&done).await.expect("session");
        tx.save_session(&session(AgentKind::Antigravity, "a1", None))
            .await
            .expect("session");
        let events = [
            Seed {
                agent: AgentKind::ClaudeCode,
                session: "c1",
                kind: EventKind::ActivityCompleted,
                at: DEC_1 + 1_000,
                outcome: Some(Outcome::Success),
            },
            Seed {
                agent: AgentKind::ClaudeCode,
                session: "c1",
                kind: EventKind::TestCompleted,
                at: DEC_1 + 2_000,
                outcome: Some(Outcome::Failure),
            },
            Seed {
                agent: AgentKind::ClaudeCode,
                session: "c1",
                kind: EventKind::TaskCompleted,
                at: DEC_1 + DAY + 1_000,
                outcome: None,
            },
            Seed {
                agent: AgentKind::Antigravity,
                session: "a1",
                kind: EventKind::AgentError,
                at: DEC_1 + DAY + 2_000,
                outcome: None,
            },
        ];
        for (n, seed) in events.iter().enumerate() {
            tx.insert_event(NewEvent {
                agent: seed.agent,
                event_id: format!("e{n}"),
                session_id: seed.session.into(),
                kind: seed.kind,
                occurred_at_ms: seed.at,
                received_at_ms: seed.at,
                tool_name: Some("Bash".into()),
                summary: Some(format!("step {n}")),
                outcome: seed.outcome,
            })
            .await
            .expect("event");
        }
        tx.commit().await.expect("commit");
        (db, project.id)
    }

    #[tokio::test]
    async fn counts_activity_per_local_day() {
        let (db, project) = seeded().await;
        let counts = db
            .activity_counts(DEC_1, DEC_1 + 2 * DAY, 0)
            .await
            .expect("counts");
        assert_eq!(counts.len(), 4);
        assert_eq!(counts[0].day, "2026-12-01");
        assert_eq!(counts[0].project_id, Some(project));
        assert!(
            counts
                .iter()
                .any(|c| c.kind == EventKind::TestCompleted && c.outcome == Some(Outcome::Failure))
        );
        let antigravity = counts
            .iter()
            .find(|c| c.agent == AgentKind::Antigravity)
            .expect("antigravity row");
        assert_eq!(
            (antigravity.day.as_str(), antigravity.project_id),
            ("2026-12-02", None)
        );

        // A negative offset (UTC-1) moves the first events of Dec 1 back to Nov 30.
        let shifted = db
            .activity_counts(DEC_1 - DAY, DEC_1 + 2 * DAY, -3_600_000)
            .await
            .expect("counts");
        assert_eq!(shifted[0].day, "2026-11-30");

        // The range end is exclusive.
        let first_day = db
            .activity_counts(DEC_1, DEC_1 + DAY, 0)
            .await
            .expect("counts");
        assert_eq!(first_day.iter().map(|c| c.count).sum::<i64>(), 2);
    }

    #[tokio::test]
    async fn counts_distinct_sessions() {
        let (db, project) = seeded().await;
        let daily = db
            .daily_sessions(DEC_1, DEC_1 + 2 * DAY, 0)
            .await
            .expect("daily");
        assert_eq!(
            daily
                .iter()
                .map(|d| (d.day.as_str(), d.agent, d.sessions))
                .collect::<Vec<_>>(),
            [
                ("2026-12-01", AgentKind::ClaudeCode, 1),
                ("2026-12-02", AgentKind::Antigravity, 1),
                ("2026-12-02", AgentKind::ClaudeCode, 1),
            ]
        );
        let mut totals = db
            .session_totals(DEC_1, DEC_1 + 2 * DAY)
            .await
            .expect("totals");
        totals.sort_by_key(|t| t.agent.as_str());
        assert_eq!(
            totals,
            [
                SessionTotal {
                    agent: AgentKind::Antigravity,
                    project_id: None,
                    sessions: 1
                },
                SessionTotal {
                    agent: AgentKind::ClaudeCode,
                    project_id: Some(project),
                    sessions: 1
                },
            ]
        );
        assert!(
            db.session_totals(DEC_1 + 5 * DAY, DEC_1 + 6 * DAY)
                .await
                .expect("totals")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn lists_live_sessions_and_projects() {
        let (db, project) = seeded().await;
        let live = db.live_sessions(10).await.expect("live");
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].session_id, "a1");
        let found = db
            .find_session(AgentKind::ClaudeCode, "c1")
            .await
            .expect("find")
            .expect("exists");
        assert_eq!(found.project_id, Some(project));
        assert_eq!(
            db.find_session(AgentKind::Vscode, "c1")
                .await
                .expect("find"),
            None
        );
        let projects = db.projects_by_id(&[project, 999]).await.expect("projects");
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "api");
        assert!(db.projects_by_id(&[]).await.expect("empty").is_empty());
    }

    #[tokio::test]
    async fn reads_timelines_and_failures() {
        let (db, project) = seeded().await;
        let timeline = db
            .session_events(AgentKind::ClaudeCode, "c1", 2)
            .await
            .expect("timeline");
        assert_eq!(
            timeline.iter().map(|e| e.kind).collect::<Vec<_>>(),
            [EventKind::TestCompleted, EventKind::TaskCompleted],
            "the most recent events, oldest first"
        );

        let all = db
            .events_between(DEC_1, DEC_1 + 2 * DAY, EventFilter::default(), 100)
            .await
            .expect("all");
        assert_eq!(all.len(), 4);
        let in_project = db
            .events_between(
                DEC_1,
                DEC_1 + 2 * DAY,
                EventFilter {
                    project_id: Some(project),
                    failures_only: false,
                },
                100,
            )
            .await
            .expect("project");
        assert_eq!(in_project.len(), 3);
        assert!(in_project.iter().all(|e| e.project_id == Some(project)));
        let failures = db
            .events_between(
                DEC_1,
                DEC_1 + 2 * DAY,
                EventFilter {
                    project_id: None,
                    failures_only: true,
                },
                100,
            )
            .await
            .expect("failures");
        assert_eq!(
            failures.iter().map(|e| e.event.kind).collect::<Vec<_>>(),
            [EventKind::TestCompleted, EventKind::AgentError]
        );
    }

    #[tokio::test]
    async fn caches_summaries_by_exact_input() {
        let (db, _) = seeded().await;
        let key = SummaryKey {
            scope: "session",
            scope_key: "claude_code:c1",
            input_hash: "abc",
            provider: "google",
            model: "m",
        };
        assert_eq!(db.cached_summary(key).await.expect("get"), None);
        db.store_summary(key, "first", 10, 10).await.expect("store");
        db.store_summary(key, "second", 11, 10)
            .await
            .expect("replace");
        assert_eq!(
            db.cached_summary(key).await.expect("get"),
            Some(CachedSummary {
                text: "second".into(),
                created_at_ms: 11
            })
        );
        let other_hash = SummaryKey {
            input_hash: "def",
            ..key
        };
        assert_eq!(db.cached_summary(other_hash).await.expect("get"), None);

        // Retention keeps the newest entries only.
        db.store_summary(other_hash, "newer", 12, 1)
            .await
            .expect("store");
        assert_eq!(db.cached_summary(key).await.expect("get"), None);
        assert!(db.cached_summary(other_hash).await.expect("get").is_some());
        assert_eq!(db.clear_summaries().await.expect("clear"), 1);
    }

    #[tokio::test]
    async fn stores_notification_context_separately() {
        let (db, _) = seeded().await;
        let record = db
            .insert_notification(&NewNotification {
                agent: AgentKind::ClaudeCode,
                session_id: "c1".into(),
                event_seq: 3,
                category: "task_completed".into(),
                priority: "high".into(),
                title: "t".into(),
                body: "b".into(),
                workspace: None,
                created_at_ms: 1,
            })
            .await
            .expect("insert")
            .expect("new");
        assert_eq!(record.observed_context, None);
        assert!(
            db.set_notification_observed_context(record.id, "Ran tests (failed)")
                .await
                .expect("observed")
        );
        assert!(
            db.set_notification_ai_context(record.id, "Tests failed after edits")
                .await
                .expect("ai")
        );
        let stored = db
            .notification(record.id)
            .await
            .expect("get")
            .expect("exists");
        assert_eq!(
            stored.observed_context.as_deref(),
            Some("Ran tests (failed)")
        );
        assert_eq!(
            stored.ai_context.as_deref(),
            Some("Tests failed after edits")
        );
        assert!(
            !db.set_notification_ai_context(999, "x")
                .await
                .expect("missing")
        );
    }
}
