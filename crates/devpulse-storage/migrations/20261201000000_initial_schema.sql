-- Initial DevPulse schema.
--
-- Migrations are immutable once released: sqlx stores a checksum of every applied file and
-- refuses to start if it changes. Add a new migration instead of editing this one.
--
-- `agent` and `kind` hold the snake_case wire names from the event schema
-- (see docs/EVENT_SCHEMA.md). They are validated in Rust, not with CHECK constraints, so adding
-- an agent or event kind does not require rebuilding these tables.

CREATE TABLE sessions (
    agent             TEXT    NOT NULL,
    session_id        TEXT    NOT NULL,
    workspace         TEXT,
    started_at_ms     INTEGER NOT NULL,
    last_event_at_ms  INTEGER NOT NULL,
    ended_at_ms       INTEGER,
    PRIMARY KEY (agent, session_id)
) STRICT;

-- Recent activity across all agents (dashboard ordering).
CREATE INDEX idx_sessions_last_event ON sessions (last_event_at_ms DESC);

CREATE TABLE events (
    id                INTEGER PRIMARY KEY,
    agent             TEXT    NOT NULL,
    event_id          TEXT    NOT NULL,
    session_id        TEXT    NOT NULL,
    kind              TEXT    NOT NULL,
    occurred_at_ms    INTEGER NOT NULL,
    received_at_ms    INTEGER NOT NULL,
    tool_name         TEXT,
    summary           TEXT,
    -- Adapters may redeliver after a reconnect; the same event is stored once.
    UNIQUE (agent, event_id),
    FOREIGN KEY (agent, session_id) REFERENCES sessions (agent, session_id) ON DELETE CASCADE
) STRICT;

-- Timeline of one session; also serves the foreign-key lookup on session deletes.
CREATE INDEX idx_events_session_time ON events (agent, session_id, occurred_at_ms);
-- Retention cleanup and global "latest events" queries.
CREATE INDEX idx_events_occurred ON events (occurred_at_ms);
