ALTER TABLE task ADD COLUMN repeat_rule TEXT;                    -- a subset of RRULE; NULL: does not repeat
ALTER TABLE task ADD COLUMN repeat_from TEXT;                    -- 'due' or 'done'; NULL without a rule
ALTER TABLE task ADD COLUMN next_id TEXT REFERENCES task(id);    -- the one created when this one was completed
