//! Agent activity: projects, sessions and events written by the event engine.
//!
//! Writes go through [`WriteTx`], a `BEGIN IMMEDIATE` transaction, so one event's session,
//! project and event rows are stored atomically. Reads are plain queries on [`Database`].

use monarch_events::{AgentKind, EventKind, Outcome, SessionState};
use serde::Serialize;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, Sqlite, Transaction};

use crate::{Database, StorageError};

/// A workspace directory that agent sessions ran in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub first_seen_at_ms: i64,
    pub last_activity_at_ms: i64,
}

/// Current state of one agent session, keyed by `(agent, session_id)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub agent: AgentKind,
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub state: SessionState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_tool: Option<String>,
    pub started_at_ms: i64,
    pub last_event_at_ms: i64,
    pub state_changed_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
}

/// An event to store. `received_at_ms` is when Monarch accepted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    pub agent: AgentKind,
    pub event_id: String,
    pub session_id: String,
    pub kind: EventKind,
    pub occurred_at_ms: i64,
    pub received_at_ms: i64,
    pub tool_name: Option<String>,
    pub summary: Option<String>,
    pub outcome: Option<Outcome>,
}

/// A stored event. `seq` is its row id: it increases with every stored event and is what
/// reconnecting clients use to ask for the events they missed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredEvent {
    pub seq: i64,
    pub agent: AgentKind,
    pub event_id: String,
    pub session_id: String,
    pub kind: EventKind,
    pub occurred_at_ms: i64,
    pub received_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
}

impl StoredEvent {
    fn from_new(seq: i64, event: NewEvent) -> Self {
        Self {
            seq,
            agent: event.agent,
            event_id: event.event_id,
            session_id: event.session_id,
            kind: event.kind,
            occurred_at_ms: event.occurred_at_ms,
            received_at_ms: event.received_at_ms,
            tool_name: event.tool_name,
            summary: event.summary,
            outcome: event.outcome,
        }
    }
}

pub(crate) const SESSION_COLUMNS: &str = "agent, session_id, project_id, workspace, state, current_tool, \
     started_at_ms, last_event_at_ms, state_changed_at_ms, ended_at_ms";
pub(crate) const PROJECT_COLUMNS: &str = "id, path, name, first_seen_at_ms, last_activity_at_ms";
pub(crate) const EVENT_COLUMNS: &str = "id, agent, event_id, session_id, kind, occurred_at_ms, \
     received_at_ms, tool_name, summary, outcome";

/// An open write transaction. Dropping it without [`WriteTx::commit`] rolls back.
pub struct WriteTx {
    tx: Transaction<'static, Sqlite>,
}

impl Database {
    /// Starts a write transaction that holds SQLite's write lock from the start, so it cannot
    /// fail half-way with `SQLITE_BUSY` when another connection writes concurrently.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the transaction cannot be started.
    pub async fn begin_write(&self) -> Result<WriteTx, StorageError> {
        let tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        Ok(WriteTx { tx })
    }

    /// Sessions ordered by most recent activity first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn recent_sessions(&self, limit: u32) -> Result<Vec<SessionRecord>, StorageError> {
        let sql = format!(
            "SELECT {SESSION_COLUMNS} FROM sessions \
             ORDER BY last_event_at_ms DESC, agent, session_id LIMIT ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(session_from_row).collect()
    }

    /// Projects ordered by most recent activity first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn recent_projects(&self, limit: u32) -> Result<Vec<ProjectRecord>, StorageError> {
        let sql = format!(
            "SELECT {PROJECT_COLUMNS} FROM projects \
             ORDER BY last_activity_at_ms DESC, id LIMIT ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(project_from_row).collect()
    }

    /// Up to `limit` events with `seq > after_seq`, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn events_after(
        &self,
        after_seq: i64,
        limit: u32,
    ) -> Result<Vec<StoredEvent>, StorageError> {
        let sql = format!("SELECT {EVENT_COLUMNS} FROM events WHERE id > ? ORDER BY id LIMIT ?");
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(after_seq)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(event_from_row).collect()
    }

    /// The `limit` most recent events, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown wire name.
    pub async fn recent_events(&self, limit: u32) -> Result<Vec<StoredEvent>, StorageError> {
        let sql = format!(
            "SELECT {EVENT_COLUMNS} FROM (SELECT * FROM events ORDER BY id DESC LIMIT ?) ORDER BY id"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(event_from_row).collect()
    }

    /// When the most recent event of any `agent` session occurred, if there is one. Uses the
    /// `(agent, session_id)` primary key, so it reads only that agent's sessions.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn last_agent_event_at_ms(
        &self,
        agent: AgentKind,
    ) -> Result<Option<i64>, StorageError> {
        let at: Option<i64> =
            sqlx::query_scalar("SELECT MAX(last_event_at_ms) FROM sessions WHERE agent = ?")
                .bind(agent.as_str())
                .fetch_one(&self.pool)
                .await?;
        Ok(at)
    }

    /// The highest stored event `seq`, or 0 if there are no events.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn latest_event_seq(&self) -> Result<i64, StorageError> {
        let seq: Option<i64> = sqlx::query_scalar("SELECT MAX(id) FROM events")
            .fetch_one(&self.pool)
            .await?;
        Ok(seq.unwrap_or(0))
    }

    /// Marks sessions that have not ended, are in one of `states` and have had no event since
    /// before `idle_before_ms` as [`SessionState::Disconnected`]. Returns the updated sessions.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the update fails or a row holds an unknown wire name.
    pub async fn mark_sessions_disconnected(
        &self,
        states: &[SessionState],
        idle_before_ms: i64,
        now_ms: i64,
    ) -> Result<Vec<SessionRecord>, StorageError> {
        if states.is_empty() {
            return Ok(Vec::new());
        }
        // Only `?` placeholders are interpolated; every value is bound.
        let placeholders = vec!["?"; states.len()].join(", ");
        let sql = format!(
            "UPDATE sessions SET state = ?, current_tool = NULL, state_changed_at_ms = ? \
             WHERE ended_at_ms IS NULL AND last_event_at_ms < ? AND state IN ({placeholders}) \
             RETURNING {SESSION_COLUMNS}"
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(SessionState::Disconnected.as_str())
            .bind(now_ms)
            .bind(idle_before_ms);
        for state in states {
            query = query.bind(state.as_str());
        }
        let rows = query.fetch_all(&self.pool).await?;
        rows.iter().map(session_from_row).collect()
    }

    /// Deletes activity from before `before_ms`: events (with their notifications), then
    /// sessions and projects that have no newer activity. Returns the number of deleted events.
    ///
    /// The newest event always stays: `seq` is the row id, and SQLite would hand out used ids
    /// again if the highest one were deleted, which breaks replay for connected clients.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if a query fails; nothing is deleted then.
    pub async fn prune_history(&self, before_ms: i64) -> Result<u64, StorageError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let events = sqlx::query(
            "DELETE FROM events \
             WHERE occurred_at_ms < ? AND id < (SELECT MAX(id) FROM events)",
        )
        .bind(before_ms)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        sqlx::query(
            "DELETE FROM sessions WHERE last_event_at_ms < ? AND NOT EXISTS \
             (SELECT 1 FROM events WHERE events.agent = sessions.agent \
             AND events.session_id = sessions.session_id)",
        )
        .bind(before_ms)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM projects WHERE last_activity_at_ms < ? AND NOT EXISTS \
             (SELECT 1 FROM sessions WHERE sessions.project_id = projects.id)",
        )
        .bind(before_ms)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(events)
    }
}

impl WriteTx {
    /// Whether an event with this `(agent, event_id)` is already stored.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn event_exists(
        &mut self,
        agent: AgentKind,
        event_id: &str,
    ) -> Result<bool, StorageError> {
        let found: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM events WHERE agent = ? AND event_id = ?")
                .bind(agent.as_str())
                .bind(event_id)
                .fetch_optional(&mut *self.tx)
                .await?;
        Ok(found.is_some())
    }

    /// The stored session, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or the row holds an unknown wire name.
    pub async fn session(
        &mut self,
        agent: AgentKind,
        session_id: &str,
    ) -> Result<Option<SessionRecord>, StorageError> {
        let sql =
            format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE agent = ? AND session_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(agent.as_str())
            .bind(session_id)
            .fetch_optional(&mut *self.tx)
            .await?;
        row.as_ref().map(session_from_row).transpose()
    }

    /// Creates the project for `path_key`, or moves its last activity forward.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn upsert_project(
        &mut self,
        path_key: &str,
        path: &str,
        name: &str,
        activity_at_ms: i64,
    ) -> Result<ProjectRecord, StorageError> {
        let sql = format!(
            "INSERT INTO projects (path_key, path, name, first_seen_at_ms, last_activity_at_ms) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (path_key) DO UPDATE SET \
             last_activity_at_ms = MAX(last_activity_at_ms, excluded.last_activity_at_ms) \
             RETURNING {PROJECT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(path_key)
            .bind(path)
            .bind(name)
            .bind(activity_at_ms)
            .bind(activity_at_ms)
            .fetch_one(&mut *self.tx)
            .await?;
        project_from_row(&row)
    }

    /// Inserts or fully replaces the session row.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails (for example, an unknown project id).
    pub async fn save_session(&mut self, session: &SessionRecord) -> Result<(), StorageError> {
        sqlx::query(
            "INSERT INTO sessions (agent, session_id, project_id, workspace, state, current_tool, \
             started_at_ms, last_event_at_ms, state_changed_at_ms, ended_at_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (agent, session_id) DO UPDATE SET \
             project_id = excluded.project_id, workspace = excluded.workspace, \
             state = excluded.state, current_tool = excluded.current_tool, \
             started_at_ms = excluded.started_at_ms, last_event_at_ms = excluded.last_event_at_ms, \
             state_changed_at_ms = excluded.state_changed_at_ms, ended_at_ms = excluded.ended_at_ms",
        )
        .bind(session.agent.as_str())
        .bind(&session.session_id)
        .bind(session.project_id)
        .bind(&session.workspace)
        .bind(session.state.as_str())
        .bind(&session.current_tool)
        .bind(session.started_at_ms)
        .bind(session.last_event_at_ms)
        .bind(session.state_changed_at_ms)
        .bind(session.ended_at_ms)
        .execute(&mut *self.tx)
        .await?;
        Ok(())
    }

    /// Stores an event. Its session must already be saved. Returns `None` without changing
    /// anything if the same `(agent, event_id)` is already stored.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the insert fails.
    pub async fn insert_event(
        &mut self,
        event: NewEvent,
    ) -> Result<Option<StoredEvent>, StorageError> {
        let seq: Option<i64> = sqlx::query_scalar(
            "INSERT INTO events (agent, event_id, session_id, kind, occurred_at_ms, \
             received_at_ms, tool_name, summary, outcome) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (agent, event_id) DO NOTHING RETURNING id",
        )
        .bind(event.agent.as_str())
        .bind(&event.event_id)
        .bind(&event.session_id)
        .bind(event.kind.as_str())
        .bind(event.occurred_at_ms)
        .bind(event.received_at_ms)
        .bind(&event.tool_name)
        .bind(&event.summary)
        .bind(event.outcome.map(Outcome::as_str))
        .fetch_optional(&mut *self.tx)
        .await?;
        Ok(seq.map(|seq| StoredEvent::from_new(seq, event)))
    }

    /// Commits all changes made in this transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the commit fails; nothing is stored then.
    pub async fn commit(self) -> Result<(), StorageError> {
        self.tx.commit().await?;
        Ok(())
    }
}

pub(crate) fn corrupt(column: &'static str, value: &str) -> StorageError {
    StorageError::Corrupt(format!("unknown value `{value}` in column `{column}`"))
}

pub(crate) fn agent_column(row: &SqliteRow) -> Result<AgentKind, StorageError> {
    let value: String = row.try_get("agent")?;
    AgentKind::from_wire(&value).ok_or_else(|| corrupt("agent", &value))
}

pub(crate) fn session_from_row(row: &SqliteRow) -> Result<SessionRecord, StorageError> {
    let state: String = row.try_get("state")?;
    Ok(SessionRecord {
        agent: agent_column(row)?,
        session_id: row.try_get("session_id")?,
        project_id: row.try_get("project_id")?,
        workspace: row.try_get("workspace")?,
        state: SessionState::from_wire(&state).ok_or_else(|| corrupt("state", &state))?,
        current_tool: row.try_get("current_tool")?,
        started_at_ms: row.try_get("started_at_ms")?,
        last_event_at_ms: row.try_get("last_event_at_ms")?,
        state_changed_at_ms: row.try_get("state_changed_at_ms")?,
        ended_at_ms: row.try_get("ended_at_ms")?,
    })
}

pub(crate) fn project_from_row(row: &SqliteRow) -> Result<ProjectRecord, StorageError> {
    Ok(ProjectRecord {
        id: row.try_get("id")?,
        path: row.try_get("path")?,
        name: row.try_get("name")?,
        first_seen_at_ms: row.try_get("first_seen_at_ms")?,
        last_activity_at_ms: row.try_get("last_activity_at_ms")?,
    })
}

pub(crate) fn event_from_row(row: &SqliteRow) -> Result<StoredEvent, StorageError> {
    let kind: String = row.try_get("kind")?;
    let outcome: Option<String> = row.try_get("outcome")?;
    let outcome = match outcome {
        Some(value) => Some(Outcome::from_wire(&value).ok_or_else(|| corrupt("outcome", &value))?),
        None => None,
    };
    Ok(StoredEvent {
        seq: row.try_get("id")?,
        agent: agent_column(row)?,
        event_id: row.try_get("event_id")?,
        session_id: row.try_get("session_id")?,
        kind: EventKind::from_wire(&kind).ok_or_else(|| corrupt("kind", &kind))?,
        occurred_at_ms: row.try_get("occurred_at_ms")?,
        received_at_ms: row.try_get("received_at_ms")?,
        tool_name: row.try_get("tool_name")?,
        summary: row.try_get("summary")?,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, state: SessionState, last_event_at_ms: i64) -> SessionRecord {
        SessionRecord {
            agent: AgentKind::ClaudeCode,
            session_id: id.into(),
            project_id: None,
            workspace: None,
            state,
            current_tool: Some("Bash".into()),
            started_at_ms: 1,
            last_event_at_ms,
            state_changed_at_ms: 1,
            ended_at_ms: None,
        }
    }

    fn event(event_id: &str, session_id: &str) -> NewEvent {
        NewEvent {
            agent: AgentKind::ClaudeCode,
            event_id: event_id.into(),
            session_id: session_id.into(),
            kind: EventKind::TestCompleted,
            occurred_at_ms: 10,
            received_at_ms: 11,
            tool_name: Some("Bash".into()),
            summary: Some("tests".into()),
            outcome: Some(Outcome::Failure),
        }
    }

    #[tokio::test]
    async fn write_transaction_round_trips_sessions_projects_and_events() {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        let project = tx
            .upsert_project("c:/work/demo", "C:\\Work\\demo", "demo", 5)
            .await
            .expect("project");
        let mut record = session("s1", SessionState::Running, 10);
        record.project_id = Some(project.id);
        tx.save_session(&record).await.expect("save session");
        let stored = tx
            .insert_event(event("e1", "s1"))
            .await
            .expect("insert")
            .expect("new event");
        tx.commit().await.expect("commit");

        assert_eq!(db.recent_sessions(10).await.expect("sessions"), [record]);
        assert_eq!(
            db.events_after(0, 10).await.expect("events"),
            std::slice::from_ref(&stored)
        );
        assert_eq!(db.latest_event_seq().await.expect("seq"), stored.seq);

        // Same path key: the project is reused and only moves forward in time.
        let mut tx = db.begin_write().await.expect("begin");
        let again = tx
            .upsert_project("c:/work/demo", "c:/work/demo", "demo", 3)
            .await
            .expect("project");
        tx.commit().await.expect("commit");
        assert_eq!(again, project);
    }

    #[tokio::test]
    async fn duplicate_event_insert_returns_none() {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        tx.save_session(&session("s1", SessionState::Running, 10))
            .await
            .expect("save");
        assert!(
            tx.insert_event(event("e1", "s1"))
                .await
                .expect("insert")
                .is_some()
        );
        assert!(
            tx.event_exists(AgentKind::ClaudeCode, "e1")
                .await
                .expect("exists")
        );
        assert!(
            !tx.event_exists(AgentKind::Vscode, "e1")
                .await
                .expect("exists")
        );
        assert!(
            tx.insert_event(event("e1", "s1"))
                .await
                .expect("insert")
                .is_none()
        );
        tx.commit().await.expect("commit");
        assert_eq!(db.events_after(0, 10).await.expect("events").len(), 1);
    }

    #[tokio::test]
    async fn last_agent_event_is_per_agent() {
        let db = Database::open_in_memory().await.expect("open");
        assert_eq!(
            db.last_agent_event_at_ms(AgentKind::ClaudeCode)
                .await
                .expect("query"),
            None
        );
        let mut tx = db.begin_write().await.expect("begin");
        tx.save_session(&session("s1", SessionState::Running, 10))
            .await
            .expect("save");
        tx.save_session(&session("s2", SessionState::Completed, 30))
            .await
            .expect("save");
        let mut other = session("s3", SessionState::Running, 99);
        other.agent = AgentKind::Vscode;
        tx.save_session(&other).await.expect("save");
        tx.commit().await.expect("commit");

        assert_eq!(
            db.last_agent_event_at_ms(AgentKind::ClaudeCode)
                .await
                .expect("query"),
            Some(30)
        );
    }

    #[tokio::test]
    async fn dropped_transaction_rolls_back() {
        let db = Database::open_in_memory().await.expect("open");
        {
            let mut tx = db.begin_write().await.expect("begin");
            tx.save_session(&session("s1", SessionState::Running, 10))
                .await
                .expect("save");
        }
        assert!(db.recent_sessions(10).await.expect("sessions").is_empty());
    }

    #[tokio::test]
    async fn marks_only_idle_live_sessions_disconnected() {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        tx.save_session(&session("idle-running", SessionState::Running, 10))
            .await
            .expect("save");
        tx.save_session(&session("fresh-running", SessionState::Running, 100))
            .await
            .expect("save");
        tx.save_session(&session("idle-waiting", SessionState::WaitingForInput, 10))
            .await
            .expect("save");
        let mut ended = session("ended", SessionState::Running, 10);
        ended.ended_at_ms = Some(10);
        tx.save_session(&ended).await.expect("save");
        tx.commit().await.expect("commit");

        let updated = db
            .mark_sessions_disconnected(&[SessionState::Running], 50, 200)
            .await
            .expect("sweep");
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].session_id, "idle-running");
        assert_eq!(updated[0].state, SessionState::Disconnected);
        assert_eq!(updated[0].current_tool, None);
        assert_eq!(updated[0].state_changed_at_ms, 200);

        assert!(
            db.mark_sessions_disconnected(&[], i64::MAX, 200)
                .await
                .expect("sweep")
                .is_empty()
        );
    }

    /// Stores one event at `at_ms` in its own project; the session's last activity is `last_ms`.
    async fn store_activity(db: &Database, session_id: &str, at_ms: i64, last_ms: i64) {
        let mut tx = db.begin_write().await.expect("begin");
        let project = tx
            .upsert_project(session_id, session_id, session_id, last_ms)
            .await
            .expect("project");
        let mut record = session(session_id, SessionState::Completed, last_ms);
        record.project_id = Some(project.id);
        tx.save_session(&record).await.expect("save");
        let mut new = event(&format!("{session_id}-{at_ms}"), session_id);
        new.occurred_at_ms = at_ms;
        tx.insert_event(new).await.expect("insert");
        tx.commit().await.expect("commit");
    }

    async fn remaining(db: &Database) -> (Vec<String>, Vec<String>, Vec<String>) {
        let events = db.events_after(0, 100).await.expect("events");
        let sessions = db.recent_sessions(100).await.expect("sessions");
        let projects = db.recent_projects(100).await.expect("projects");
        (
            events.into_iter().map(|e| e.event_id).collect(),
            sessions.into_iter().map(|s| s.session_id).collect(),
            projects.into_iter().map(|p| p.name).collect(),
        )
    }

    #[tokio::test]
    async fn prune_history_deletes_only_activity_before_the_cutoff() {
        let db = Database::open_in_memory().await.expect("open");
        store_activity(&db, "old", 10, 10).await;
        // A session that started before the cutoff but is still active after it.
        store_activity(&db, "long", 20, 20).await;
        store_activity(&db, "long", 100, 100).await;
        store_activity(&db, "new", 200, 200).await;

        assert_eq!(db.prune_history(100).await.expect("prune"), 2);

        let (events, sessions, projects) = remaining(&db).await;
        assert_eq!(events, ["long-100", "new-200"]);
        assert_eq!(sessions, ["new", "long"]);
        assert_eq!(projects, ["new", "long"]);
        assert_eq!(db.prune_history(100).await.expect("prune"), 0);
    }

    #[tokio::test]
    async fn prune_history_never_reuses_event_seqs() {
        let db = Database::open_in_memory().await.expect("open");
        store_activity(&db, "a", 10, 10).await;
        store_activity(&db, "b", 20, 20).await;
        let latest = db.latest_event_seq().await.expect("seq");

        assert_eq!(db.prune_history(1_000).await.expect("prune"), 1);

        let (events, sessions, projects) = remaining(&db).await;
        assert_eq!(events, ["b-20"], "the newest event stays");
        assert_eq!((sessions, projects), (vec!["b".into()], vec!["b".into()]));
        store_activity(&db, "c", 2_000, 2_000).await;
        assert!(db.latest_event_seq().await.expect("seq") > latest);
    }

    #[tokio::test]
    async fn events_after_pages_in_order() {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        tx.save_session(&session("s1", SessionState::Running, 10))
            .await
            .expect("save");
        for id in ["e1", "e2", "e3"] {
            tx.insert_event(event(id, "s1")).await.expect("insert");
        }
        tx.commit().await.expect("commit");

        let first = db.events_after(0, 2).await.expect("page");
        assert_eq!(
            first
                .iter()
                .map(|e| e.event_id.as_str())
                .collect::<Vec<_>>(),
            ["e1", "e2"]
        );
        let rest = db.events_after(first[1].seq, 10).await.expect("page");
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].event_id, "e3");

        let recent = db.recent_events(2).await.expect("recent");
        assert_eq!(
            recent
                .iter()
                .map(|e| e.event_id.as_str())
                .collect::<Vec<_>>(),
            ["e2", "e3"]
        );
    }
}
