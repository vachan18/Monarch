-- Notification history (Phase 6).
--
-- Append-only: do not edit once released (see 20261201000000_initial_schema.sql).
-- `category` and `priority` hold snake_case wire names owned by the `monarch-notify` crate and
-- are validated in Rust, not with CHECK constraints.

CREATE TABLE notifications (
    id             INTEGER PRIMARY KEY,
    agent          TEXT    NOT NULL,
    session_id     TEXT    NOT NULL,
    -- The event that raised the notification. Unique, so a redelivered or replayed event can
    -- never create a second history entry.
    event_seq      INTEGER NOT NULL UNIQUE REFERENCES events (id) ON DELETE CASCADE,
    category       TEXT    NOT NULL,
    priority       TEXT    NOT NULL,
    title          TEXT    NOT NULL,
    body           TEXT    NOT NULL,
    workspace      TEXT,
    created_at_ms  INTEGER NOT NULL,
    read_at_ms     INTEGER,
    FOREIGN KEY (agent, session_id) REFERENCES sessions (agent, session_id) ON DELETE CASCADE
) STRICT;

-- History list (newest first) and retention pruning.
CREATE INDEX idx_notifications_created ON notifications (created_at_ms DESC, id DESC);
-- Foreign-key lookups when a session is deleted.
CREATE INDEX idx_notifications_session ON notifications (agent, session_id);
