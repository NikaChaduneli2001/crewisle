-- Whose command line tool an account signs in to and its agents run.
ALTER TABLE accounts ADD COLUMN provider TEXT NOT NULL DEFAULT 'claude' CHECK (provider IN ('claude', 'codex'));

-- Codex has a level above max. A check can't be changed, so the column is made anew.
ALTER TABLE agents ADD COLUMN chosen_effort TEXT
    CHECK (chosen_effort IN ('low', 'medium', 'high', 'xhigh', 'max', 'ultra'));
UPDATE agents SET chosen_effort = effort;
ALTER TABLE agents DROP COLUMN effort;
ALTER TABLE agents RENAME COLUMN chosen_effort TO effort;

ALTER TABLE agent_sessions RENAME COLUMN claude_session_id TO conversation_id;

-- Some ChatGPT plans count by the day or the month.
CREATE TABLE limits (
    account_id  TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    period      TEXT NOT NULL CHECK (period IN ('five_hour', 'day', 'seven_day', 'month')),
    used        REAL NOT NULL,
    resets_at   TEXT NOT NULL,
    reported_at TEXT NOT NULL,
    PRIMARY KEY (account_id, period)
) STRICT, WITHOUT ROWID;
INSERT INTO limits SELECT account_id, period, used, resets_at, reported_at FROM account_limits;
DROP TABLE account_limits;
ALTER TABLE limits RENAME TO account_limits;
