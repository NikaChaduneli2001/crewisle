-- The model an agent is started with, in the words of `claude --model`. Without one the
-- account's own default counts.
ALTER TABLE agents ADD COLUMN model TEXT;
-- The model that Claude Code last said it uses, by its display name.
ALTER TABLE agents ADD COLUMN model_in_use TEXT;

-- How much of an account's subscription limits is used, as Claude Code last reported it.
CREATE TABLE account_limits (
    account_id  TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    period      TEXT NOT NULL CHECK (period IN ('five_hour', 'seven_day')),
    used        REAL NOT NULL,
    resets_at   TEXT NOT NULL,
    reported_at TEXT NOT NULL,
    PRIMARY KEY (account_id, period)
) STRICT, WITHOUT ROWID;
