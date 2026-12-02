//! SQLite persistence for Monarch.
//!
//! Opening a [`Database`] applies all pending migrations from `migrations/`, which are embedded
//! into the binary at compile time. Queries are added alongside the features that need them.

mod activity;
mod insights;
mod notifications;

pub use activity::{NewEvent, ProjectRecord, SessionRecord, StoredEvent, WriteTx};
pub use insights::{
    ActivityCount, CachedSummary, DailySessions, EventFilter, ProjectEvent, SessionTotal,
    SummaryKey,
};
pub use notifications::{NewNotification, NotificationRecord};

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use thiserror::Error;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// File-backed pools are small: Monarch is a single-user desktop app and SQLite serializes
/// writes anyway. WAL mode lets readers proceed while one writer is active.
const MAX_FILE_CONNECTIONS: u32 = 4;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("failed to open the database: {0}")]
    Open(#[source] sqlx::Error),
    #[error("failed to apply database migrations: {0}")]
    Migrate(#[from] MigrateError),
    #[error("database query failed: {0}")]
    Query(#[from] sqlx::Error),
    /// A stored value cannot be read back, for example an unknown enum wire name written by a
    /// newer Monarch version.
    #[error("stored data is not readable: {0}")]
    Corrupt(String),
}

/// Handle to the Monarch database. Cheap to clone; clones share one connection pool.
#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Opens (creating if necessary) the database file at `path` and applies pending migrations.
    ///
    /// The parent directory must already exist.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Open`] if the file cannot be opened and
    /// [`StorageError::Migrate`] if a migration fails or an applied migration was modified.
    pub async fn open(path: &Path) -> Result<Self, StorageError> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(BUSY_TIMEOUT);
        let pool = SqlitePoolOptions::new()
            .max_connections(MAX_FILE_CONNECTIONS)
            .connect_with(options)
            .await
            .map_err(StorageError::Open)?;
        Self::migrate(pool).await
    }

    /// Opens a private in-memory database with all migrations applied. Intended for tests.
    ///
    /// # Errors
    ///
    /// See [`Database::open`].
    pub async fn open_in_memory() -> Result<Self, StorageError> {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        // Every in-memory connection is a separate database, so the pool must hold exactly one
        // connection and never recycle it.
        let pool = SqlitePoolOptions::new()
            .min_connections(1)
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .map_err(StorageError::Open)?;
        Self::migrate(pool).await
    }

    async fn migrate(pool: SqlitePool) -> Result<Self, StorageError> {
        if let Err(error) = MIGRATOR.run(&pool).await {
            pool.close().await;
            return Err(error.into());
        }
        Ok(Self { pool })
    }

    /// Returns the stored value of the application setting `key`, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn get_setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        let value: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(key)
                .fetch_optional(&self.pool)
                .await?;
        Ok(value)
    }

    /// Inserts or replaces the application setting `key`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Query`] if the query fails.
    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), StorageError> {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at_ms) VALUES (?, ?, ?)              ON CONFLICT (key) DO UPDATE SET              value = excluded.value, updated_at_ms = excluded.updated_at_ms",
        )
        .bind(key)
        .bind(value)
        .bind(now_ms())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Waits for in-flight queries and closes all connections, checkpointing the WAL.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Milliseconds since the Unix epoch; 0 if the system clock is before 1970.
fn now_ms() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn table_names(db: &Database) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT name FROM sqlite_master \
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%' \
             ORDER BY name",
        )
        .fetch_all(&db.pool)
        .await
        .expect("query sqlite_master")
    }

    async fn insert_session(db: &Database, session_id: &str) {
        sqlx::query(
            "INSERT INTO sessions (agent, session_id, started_at_ms, last_event_at_ms) \
             VALUES ('claude_code', ?, 1, 1)",
        )
        .bind(session_id)
        .execute(&db.pool)
        .await
        .expect("insert session");
    }

    async fn insert_event(db: &Database, event_id: &str, session_id: &str) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO events \
             (agent, event_id, session_id, kind, occurred_at_ms, received_at_ms) \
             VALUES ('claude_code', ?, ?, 'tool_started', 1, 1)",
        )
        .bind(event_id)
        .bind(session_id)
        .execute(&db.pool)
        .await
        .map(|_| ())
    }

    #[tokio::test]
    async fn migrations_create_the_schema() {
        let db = Database::open_in_memory().await.expect("open");
        assert_eq!(
            table_names(&db).await,
            [
                "ai_summaries",
                "app_settings",
                "events",
                "notifications",
                "projects",
                "sessions"
            ]
        );
    }

    #[tokio::test]
    async fn duplicate_events_are_rejected() {
        let db = Database::open_in_memory().await.expect("open");
        insert_session(&db, "s1").await;
        insert_event(&db, "e1", "s1").await.expect("first insert");

        let duplicate = insert_event(&db, "e1", "s1").await;
        assert!(duplicate.is_err(), "same (agent, event_id) must be unique");
    }

    #[tokio::test]
    async fn events_require_an_existing_session() {
        let db = Database::open_in_memory().await.expect("open");
        let orphan = insert_event(&db, "e1", "missing-session").await;
        assert!(orphan.is_err(), "foreign keys must be enforced");
    }

    #[tokio::test]
    async fn deleting_a_session_deletes_its_events() {
        let db = Database::open_in_memory().await.expect("open");
        insert_session(&db, "s1").await;
        insert_event(&db, "e1", "s1").await.expect("insert");

        sqlx::query("DELETE FROM sessions WHERE session_id = 's1'")
            .execute(&db.pool)
            .await
            .expect("delete session");
        let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events")
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(remaining, 0);
    }

    #[tokio::test]
    async fn settings_round_trip_and_overwrite() {
        let db = Database::open_in_memory().await.expect("open");
        assert_eq!(db.get_setting("desktop").await.expect("get"), None);

        db.set_setting("desktop", r#"{"a":1}"#)
            .await
            .expect("insert");
        db.set_setting("desktop", r#"{"a":2}"#)
            .await
            .expect("update");
        db.set_setting("other", "x").await.expect("insert other");

        assert_eq!(
            db.get_setting("desktop").await.expect("get").as_deref(),
            Some(r#"{"a":2}"#)
        );
        assert_eq!(
            db.get_setting("other").await.expect("get").as_deref(),
            Some("x")
        );
    }

    #[tokio::test]
    async fn file_database_persists_and_reopens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("monarch.db");

        let db = Database::open(&path).await.expect("first open");
        insert_session(&db, "s1").await;
        db.set_setting("desktop", "{}").await.expect("set setting");
        db.close().await;

        // Reopening must not re-run applied migrations or lose data.
        let db = Database::open(&path).await.expect("second open");
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(sessions, 1);
        assert_eq!(
            db.get_setting("desktop").await.expect("get").as_deref(),
            Some("{}")
        );

        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&db.pool)
            .await
            .expect("journal mode");
        assert_eq!(journal_mode, "wal");
        db.close().await;
    }

    #[tokio::test]
    async fn event_engine_migration_preserves_version_1_data() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("monarch.db");

        // Build a database as the previous release left it: only the earlier migrations.
        let old_migrations = dir.path().join("old-migrations");
        std::fs::create_dir(&old_migrations).expect("create dir");
        for name in [
            "20261201000000_initial_schema.sql",
            "20261202000000_app_settings.sql",
        ] {
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("migrations")
                    .join(name),
                old_migrations.join(name),
            )
            .expect("copy migration");
        }
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .expect("connect");
        Migrator::new(old_migrations.as_path())
            .await
            .expect("load old migrations")
            .run(&pool)
            .await
            .expect("apply old migrations");
        sqlx::query(
            "INSERT INTO sessions (agent, session_id, started_at_ms, last_event_at_ms, ended_at_ms)              VALUES ('claude_code', 'live', 1, 7, NULL), ('claude_code', 'done', 1, 9, 9)",
        )
        .execute(&pool)
        .await
        .expect("insert sessions");
        sqlx::query(
            "INSERT INTO events (agent, event_id, session_id, kind, occurred_at_ms, received_at_ms)              VALUES ('claude_code', 'e1', 'live', 'tool_started', 2, 2),                     ('claude_code', 'e2', 'live', 'turn_completed', 3, 3),                     ('claude_code', 'e3', 'done', 'session_ended', 9, 9)",
        )
        .execute(&pool)
        .await
        .expect("insert events");
        pool.close().await;

        let db = Database::open(&path).await.expect("upgrade");
        let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM events ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .expect("kinds");
        assert_eq!(
            kinds,
            ["activity_started", "task_completed", "session_ended"]
        );

        let sessions = db.recent_sessions(10).await.expect("sessions");
        let states: Vec<_> = sessions
            .iter()
            .map(|s| (s.session_id.as_str(), s.state))
            .collect();
        assert_eq!(
            states,
            [
                ("done", monarch_events::SessionState::Completed),
                ("live", monarch_events::SessionState::Disconnected)
            ]
        );
        assert_eq!(db.events_after(0, 10).await.expect("events").len(), 3);
        db.close().await;
    }
}
