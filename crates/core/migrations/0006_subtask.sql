ALTER TABLE task ADD COLUMN parent_id TEXT REFERENCES task(id);  -- NULL: a task of its own
