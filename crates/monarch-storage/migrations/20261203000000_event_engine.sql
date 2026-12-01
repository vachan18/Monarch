-- Event engine (Phase 2): projects, session lifecycle state and event outcomes.
--
-- Append-only: do not edit once released (see 20261201000000_initial_schema.sql).
-- `state`, `kind` and `outcome` hold snake_case wire names from docs/EVENT_SCHEMA.md and are
-- validated in Rust, not with CHECK constraints.

-- A project is a workspace directory. `path_key` is the normalized path used for matching
-- (separators unified, trailing separators removed, case-folded for Windows paths); `path` is
-- the path as first reported, for display.
CREATE TABLE projects (
    id                   INTEGER PRIMARY KEY,
    path_key             TEXT    NOT NULL UNIQUE,
    path                 TEXT    NOT NULL,
    name                 TEXT    NOT NULL,
    first_seen_at_ms     INTEGER NOT NULL,
    last_activity_at_ms  INTEGER NOT NULL
) STRICT;

CREATE INDEX idx_projects_last_activity ON projects (last_activity_at_ms DESC);

-- A column with REFERENCES must default to NULL when added to an existing table.
ALTER TABLE sessions ADD COLUMN project_id INTEGER REFERENCES projects (id) ON DELETE SET NULL;
ALTER TABLE sessions ADD COLUMN state TEXT NOT NULL DEFAULT 'detected';
ALTER TABLE sessions ADD COLUMN state_changed_at_ms INTEGER NOT NULL DEFAULT 0;
-- Tool of the activity in progress, cleared when it completes.
ALTER TABLE sessions ADD COLUMN current_tool TEXT;

CREATE INDEX idx_sessions_project ON sessions (project_id);
-- Inactivity sweeps look up live sessions by state.
CREATE INDEX idx_sessions_state ON sessions (state, last_event_at_ms);

ALTER TABLE events ADD COLUMN outcome TEXT;

-- Schema version 2 renamed the event kinds. No released build wrote events, but development
-- databases may hold version 1 rows; map them so existing data stays readable.
UPDATE events
SET kind = CASE kind
    WHEN 'prompt_submitted' THEN 'activity_started'
    WHEN 'tool_started'     THEN 'activity_started'
    WHEN 'tool_completed'   THEN 'activity_completed'
    WHEN 'notification'     THEN 'permission_required'
    WHEN 'turn_completed'   THEN 'task_completed'
    ELSE kind
END;

-- Pre-existing sessions have no tracked state. Ended ones are complete; for the others DevPulse
-- cannot know whether the agent is still running.
UPDATE sessions
SET state = CASE WHEN ended_at_ms IS NULL THEN 'disconnected' ELSE 'completed' END,
    state_changed_at_ms = last_event_at_ms;
