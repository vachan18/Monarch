//! SQLite persistence for DevPulse.
//!
//! Opening a [`Database`] applies all pending migrations from `migrations/`, which are embedded
//! into the binary at compile time. Queries are added alongside the features that need them.

use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use thiserror::Error;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// File-backed pools are small: DevPulse is a single-user desktop app and SQLite serializes
/// writes anyway. WAL mode lets readers proceed while one writer is active.
const MAX_FILE_CONNECTIONS: u32 = 4;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("failed to open the database: {0}")]
    Open(#[source] sqlx::Error),
    #[error("failed to apply database migrations: {0}")]
    Migrate(#[from] MigrateError),
}

/// Handle to the DevPulse database. Cheap to clone; clones share one connection pool.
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

    /// Waits for in-flight queries and closes all connections, checkpointing the WAL.
    pub async fn close(&self) {
        self.pool.close().await;
    }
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
        assert_eq!(table_names(&db).await, ["events", "sessions"]);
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
    async fn file_database_persists_and_reopens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("devpulse.db");

        let db = Database::open(&path).await.expect("first open");
        insert_session(&db, "s1").await;
        db.close().await;

        // Reopening must not re-run applied migrations or lose data.
        let db = Database::open(&path).await.expect("second open");
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(sessions, 1);

        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&db.pool)
            .await
            .expect("journal mode");
        assert_eq!(journal_mode, "wal");
        db.close().await;
    }
}
