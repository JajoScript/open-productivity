CREATE TABLE task (
    id TEXT PRIMARY KEY,            -- UUID v7
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    created_at INTEGER NOT NULL,    -- milliseconds, like updated_at of setting
    updated_at INTEGER NOT NULL,
    completed_at INTEGER,           -- NULL = pending
    deleted_at INTEGER              -- NULL = live; deletion mark
) STRICT;
