CREATE TABLE device (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    counter INTEGER NOT NULL CHECK (counter > 0)
) STRICT;

-- A single row: which workspace this is and who made the last change.
CREATE TABLE workspace_state (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    workspace_id TEXT NOT NULL,
    last_device TEXT NOT NULL,
    last_changed_at INTEGER NOT NULL
) STRICT;
