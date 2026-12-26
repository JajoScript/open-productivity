ALTER TABLE task ADD COLUMN note TEXT NOT NULL DEFAULT '';
ALTER TABLE task ADD COLUMN due_date TEXT;      -- 'YYYY-MM-DD', local
ALTER TABLE task ADD COLUMN due_time TEXT       -- 'HH:MM', only with due_date
    CHECK (due_time IS NULL OR due_date IS NOT NULL);
ALTER TABLE task ADD COLUMN urgent INTEGER NOT NULL DEFAULT 0 CHECK (urgent IN (0, 1));
ALTER TABLE task ADD COLUMN important INTEGER NOT NULL DEFAULT 0 CHECK (important IN (0, 1));
