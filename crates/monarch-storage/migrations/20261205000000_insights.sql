-- Intelligence (Phase 6): AI summary cache and notification context.
--
-- Append-only: do not edit once released (see 20261201000000_initial_schema.sql).

-- Context attached to a notification after it was shown. `observed_context` is built locally
-- from recorded events (facts); `ai_context` is an optional AI interpretation of the same facts.
-- They are separate columns so the UI can always label which is which.
ALTER TABLE notifications ADD COLUMN observed_context TEXT;
ALTER TABLE notifications ADD COLUMN ai_context TEXT;

-- AI summaries keyed by what was summarized. `input_hash` identifies the exact redacted facts
-- sent to the provider, so unchanged activity is never summarized (or billed) twice.
CREATE TABLE ai_summaries (
    id             INTEGER PRIMARY KEY,
    scope          TEXT    NOT NULL,
    scope_key      TEXT    NOT NULL,
    input_hash     TEXT    NOT NULL,
    provider       TEXT    NOT NULL,
    model          TEXT    NOT NULL,
    text           TEXT    NOT NULL,
    created_at_ms  INTEGER NOT NULL,
    UNIQUE (scope, scope_key, input_hash, provider, model)
) STRICT;

-- Retention pruning (oldest first).
CREATE INDEX idx_ai_summaries_created ON ai_summaries (created_at_ms);
