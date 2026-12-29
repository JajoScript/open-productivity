ALTER TABLE task ADD COLUMN progress TEXT NOT NULL DEFAULT 'todo';  -- 'todo' or 'doing'; anything else reads as 'todo' and stays as it is
