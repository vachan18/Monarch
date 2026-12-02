//! Notification history written by the desktop notification service.
//!
//! `category` and `priority` are stored as the wire names defined by `monarch-notify`; this
//! crate treats them as opaque text so storage does not depend on notification policy.

use monarch_events::AgentKind;
use serde::Serialize;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::{Database, StorageError};

/// A notification to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNotification {
    pub agent: AgentKind,
    pub session_id: String,
    /// Sequence number of the event that raised it; at most one notification per event.
    pub event_seq: i64,
    pub category: String,
    pub priority: String,
    pub title: String,
    pub body: String,
    pub workspace: Option<String>,
    pub created_at_ms: i64,
}

/// A stored notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationRecord {
    pub id: i64,
    pub agent: AgentKind,
    pub session_id: String,
    pub event_seq: i64,
    pub category: String,
    pub priority: String,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub created_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_at_ms: Option<i64>,
    /// Context built locally from recorded events (observed facts), added after the alert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_context: Option<String>,
    /// Optional AI interpretation of the same events, added after the alert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_context: Option<String>,
}

const COLUMNS: &str = "id, agent, session_id, event_seq, category, priority, title, body, \
     workspace, created_at_ms, read_at_ms, observed_context, ai_context";

impl Database {
    /// Stores a notification. Returns `None` if the event already has one.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the insert fails, for example because the event or
    /// session does not exist.
    pub async fn insert_notification(
        &self,
        notification: &NewNotification,
    ) -> Result<Option<NotificationRecord>, StorageError> {
        let sql = format!(
            "INSERT INTO notifications \
             (agent, session_id, event_seq, category, priority, title, body, workspace, created_at_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (event_seq) DO NOTHING RETURNING {COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(notification.agent.as_str())
            .bind(&notification.session_id)
            .bind(notification.event_seq)
            .bind(&notification.category)
            .bind(&notification.priority)
            .bind(&notification.title)
            .bind(&notification.body)
            .bind(&notification.workspace)
            .bind(notification.created_at_ms)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(notification_from_row).transpose()
    }

    /// The `limit` most recent notifications, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or a row holds an unknown agent.
    pub async fn recent_notifications(
        &self,
        limit: u32,
    ) -> Result<Vec<NotificationRecord>, StorageError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM notifications ORDER BY created_at_ms DESC, id DESC LIMIT ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(notification_from_row).collect()
    }

    /// One notification by id.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query fails or the row holds an unknown agent.
    pub async fn notification(&self, id: i64) -> Result<Option<NotificationRecord>, StorageError> {
        let sql = format!("SELECT {COLUMNS} FROM notifications WHERE id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(notification_from_row).transpose()
    }

    /// Marks one notification read (keeping the first read time) or unread. Returns whether
    /// it exists.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the update fails.
    pub async fn set_notification_read(
        &self,
        id: i64,
        read: bool,
        now_ms: i64,
    ) -> Result<bool, StorageError> {
        let read_at = read.then_some(now_ms);
        let result = sqlx::query(
            "UPDATE notifications SET read_at_ms = CASE WHEN ? IS NULL THEN NULL \
             ELSE COALESCE(read_at_ms, ?) END WHERE id = ?",
        )
        .bind(read_at)
        .bind(read_at)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Marks every unread notification read. Returns how many changed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the update fails.
    pub async fn mark_all_notifications_read(&self, now_ms: i64) -> Result<u64, StorageError> {
        let result =
            sqlx::query("UPDATE notifications SET read_at_ms = ? WHERE read_at_ms IS NULL")
                .bind(now_ms)
                .execute(&self.pool)
                .await?;
        Ok(result.rows_affected())
    }

    /// Deletes one notification. Returns whether it existed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the delete fails.
    pub async fn delete_notification(&self, id: i64) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM notifications WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Deletes every notification. Returns how many were deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the delete fails.
    pub async fn clear_notifications(&self) -> Result<u64, StorageError> {
        let result = sqlx::query("DELETE FROM notifications")
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
    }

    /// Keeps only the `keep` most recent notifications. Returns how many were deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the delete fails.
    pub async fn prune_notifications(&self, keep: u32) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "DELETE FROM notifications WHERE id NOT IN \
             (SELECT id FROM notifications ORDER BY created_at_ms DESC, id DESC LIMIT ?)",
        )
        .bind(i64::from(keep))
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected())
    }
}

fn notification_from_row(row: &SqliteRow) -> Result<NotificationRecord, StorageError> {
    let agent: String = row.try_get("agent")?;
    Ok(NotificationRecord {
        id: row.try_get("id")?,
        agent: AgentKind::from_wire(&agent).ok_or_else(|| {
            StorageError::Corrupt(format!("unknown value `{agent}` in column `agent`"))
        })?,
        session_id: row.try_get("session_id")?,
        event_seq: row.try_get("event_seq")?,
        category: row.try_get("category")?,
        priority: row.try_get("priority")?,
        title: row.try_get("title")?,
        body: row.try_get("body")?,
        workspace: row.try_get("workspace")?,
        created_at_ms: row.try_get("created_at_ms")?,
        read_at_ms: row.try_get("read_at_ms")?,
        observed_context: row.try_get("observed_context")?,
        ai_context: row.try_get("ai_context")?,
    })
}

#[cfg(test)]
mod tests {
    use monarch_events::{EventKind, SessionState};

    use super::*;
    use crate::{NewEvent, SessionRecord};

    async fn db_with_events(count: i64) -> (Database, Vec<i64>) {
        let db = Database::open_in_memory().await.expect("open");
        let mut tx = db.begin_write().await.expect("begin");
        tx.save_session(&SessionRecord {
            agent: AgentKind::ClaudeCode,
            session_id: "s1".into(),
            project_id: None,
            workspace: None,
            state: SessionState::Running,
            current_tool: None,
            started_at_ms: 1,
            last_event_at_ms: 1,
            state_changed_at_ms: 1,
            ended_at_ms: None,
        })
        .await
        .expect("session");
        let mut seqs = Vec::new();
        for n in 0..count {
            let stored = tx
                .insert_event(NewEvent {
                    agent: AgentKind::ClaudeCode,
                    event_id: format!("e{n}"),
                    session_id: "s1".into(),
                    kind: EventKind::TaskCompleted,
                    occurred_at_ms: 10 + n,
                    received_at_ms: 10 + n,
                    tool_name: None,
                    summary: None,
                    outcome: None,
                })
                .await
                .expect("event")
                .expect("new event");
            seqs.push(stored.seq);
        }
        tx.commit().await.expect("commit");
        (db, seqs)
    }

    fn new(event_seq: i64, created_at_ms: i64) -> NewNotification {
        NewNotification {
            agent: AgentKind::ClaudeCode,
            session_id: "s1".into(),
            event_seq,
            category: "task_completed".into(),
            priority: "high".into(),
            title: "Claude Code finished".into(),
            body: "demo".into(),
            workspace: Some("C:\\demo".into()),
            created_at_ms,
        }
    }

    #[tokio::test]
    async fn insert_is_idempotent_per_event() {
        let (db, seqs) = db_with_events(1).await;
        let first = db
            .insert_notification(&new(seqs[0], 100))
            .await
            .expect("insert")
            .expect("stored");
        assert_eq!(first.priority, "high");
        assert_eq!(first.read_at_ms, None);
        assert_eq!(
            db.insert_notification(&new(seqs[0], 200))
                .await
                .expect("insert again"),
            None
        );
        assert_eq!(db.recent_notifications(10).await.expect("list").len(), 1);
    }

    #[tokio::test]
    async fn notifications_require_an_existing_event() {
        let (db, _) = db_with_events(0).await;
        assert!(db.insert_notification(&new(999, 1)).await.is_err());
    }

    #[tokio::test]
    async fn lists_newest_first_and_prunes_the_oldest() {
        let (db, seqs) = db_with_events(5).await;
        for (n, seq) in seqs.iter().enumerate() {
            let at = 100 + i64::try_from(n).expect("small");
            db.insert_notification(&new(*seq, at))
                .await
                .expect("insert");
        }
        let list = db.recent_notifications(3).await.expect("list");
        let times: Vec<_> = list.iter().map(|n| n.created_at_ms).collect();
        assert_eq!(times, [104, 103, 102]);

        assert_eq!(db.prune_notifications(2).await.expect("prune"), 3);
        let times: Vec<_> = db
            .recent_notifications(10)
            .await
            .expect("list")
            .iter()
            .map(|n| n.created_at_ms)
            .collect();
        assert_eq!(times, [104, 103]);
    }

    #[tokio::test]
    async fn read_state_dismiss_and_clear() {
        let (db, seqs) = db_with_events(3).await;
        let mut ids = Vec::new();
        for seq in &seqs {
            ids.push(
                db.insert_notification(&new(*seq, 100))
                    .await
                    .expect("insert")
                    .expect("stored")
                    .id,
            );
        }

        assert!(
            db.set_notification_read(ids[0], true, 500)
                .await
                .expect("read")
        );
        // Reading again keeps the first read time.
        db.set_notification_read(ids[0], true, 900)
            .await
            .expect("read again");
        let first = db.notification(ids[0]).await.expect("get").expect("exists");
        assert_eq!(first.read_at_ms, Some(500));
        db.set_notification_read(ids[0], false, 900)
            .await
            .expect("unread");
        assert_eq!(
            db.notification(ids[0])
                .await
                .expect("get")
                .expect("exists")
                .read_at_ms,
            None
        );
        assert!(
            !db.set_notification_read(9999, true, 1)
                .await
                .expect("missing")
        );

        assert_eq!(db.mark_all_notifications_read(700).await.expect("all"), 3);
        assert_eq!(db.mark_all_notifications_read(800).await.expect("none"), 0);

        assert!(db.delete_notification(ids[1]).await.expect("delete"));
        assert!(!db.delete_notification(ids[1]).await.expect("delete again"));
        assert_eq!(db.clear_notifications().await.expect("clear"), 2);
        assert!(db.recent_notifications(10).await.expect("list").is_empty());
    }
}
