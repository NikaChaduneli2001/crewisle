-- An agent that another one brought in for a part of its task. It works in that one's folder and
-- is removed with it.
ALTER TABLE agents ADD COLUMN lead_id TEXT REFERENCES agents (id) ON DELETE CASCADE;
-- What in the task called for it, in the words of the agent that brought it in.
ALTER TABLE agents ADD COLUMN purpose TEXT;
CREATE INDEX idx_agents_lead ON agents (lead_id) WHERE lead_id IS NOT NULL;

-- Another agent gave this task, so its words are not the person's.
ALTER TABLE tasks ADD COLUMN by_agent INTEGER NOT NULL DEFAULT 0 CHECK (by_agent IN (0, 1));

-- What the agents of a team and the person wrote each other. A team goes by the agent that leads it.
CREATE TABLE team_messages (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    lead_id        TEXT NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    -- 'created' is no message: the sender brought the recipient in. Someone waits for what comes
    -- of a 'task' or a 'question', which a 'report' or an 'answer' settles. A 'note' needs neither.
    kind           TEXT NOT NULL CHECK (kind IN ('created', 'task', 'question', 'answer', 'report', 'note')),
    sender         TEXT NOT NULL CHECK (sender IN ('person', 'agent', 'crewisle')),
    sender_id      TEXT REFERENCES agents (id) ON DELETE SET NULL,
    -- As it was called then, for when it is gone.
    sender_name    TEXT,
    recipient      TEXT NOT NULL CHECK (recipient IN ('person', 'agent', 'team')),
    recipient_id   TEXT REFERENCES agents (id) ON DELETE SET NULL,
    recipient_name TEXT,
    reply_to       INTEGER REFERENCES team_messages (id) ON DELETE SET NULL,
    text           TEXT NOT NULL,
    -- Answers that the person can choose from.
    options        TEXT CHECK (options IS NULL OR json_valid(options)),
    created_at     TEXT NOT NULL,
    -- When it was typed into the recipient's prompt.
    delivered_at   TEXT,
    -- When what it asks for had come, or was given up.
    settled_at     TEXT
) STRICT;
CREATE INDEX idx_team_messages ON team_messages (lead_id, id);

-- Which agent of a team changed a file last.
CREATE TABLE team_files (
    lead_id  TEXT NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    path     TEXT NOT NULL,
    agent_id TEXT NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    PRIMARY KEY (lead_id, path)
) STRICT, WITHOUT ROWID;
