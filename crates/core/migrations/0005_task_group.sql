CREATE TABLE task_group (
  id TEXT PRIMARY KEY,                    -- UUID v7
  name TEXT NOT NULL CHECK (length(trim(name)) > 0),
  parent_id TEXT REFERENCES task_group(id),  -- NULL: top level
  position INTEGER NOT NULL,              -- among siblings
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
ALTER TABLE task ADD COLUMN group_id TEXT REFERENCES task_group(id);  -- NULL: Entrada
ALTER TABLE task ADD COLUMN position INTEGER NOT NULL DEFAULT 0;      -- within its group or Entrada

-- The tasks there already are keep the order they were written in; deleted ones are
-- numbered apart so that the others have no gaps.
UPDATE task SET position = numbered.n
FROM (
  SELECT id, row_number() OVER (
    PARTITION BY deleted_at IS NOT NULL ORDER BY created_at, id
  ) - 1 AS n
  FROM task
) AS numbered
WHERE task.id = numbered.id;
