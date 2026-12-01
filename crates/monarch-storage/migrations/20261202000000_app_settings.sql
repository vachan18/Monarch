-- Application settings as a small key/value store.
--
-- Values are JSON documents owned by the component that writes them (for example the desktop
-- shell's window and tray preferences). Readers must tolerate missing keys and unknown fields so
-- settings survive upgrades and downgrades without a schema change.

CREATE TABLE app_settings (
    key            TEXT    NOT NULL PRIMARY KEY,
    value          TEXT    NOT NULL,
    updated_at_ms  INTEGER NOT NULL
) STRICT;
