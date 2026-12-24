-- Nothing could write to the memory tables before this, so they are made anew.
DROP TABLE memory_updates;
DROP TABLE memory_entries;

-- Memory has no account column on purpose: it belongs to CLAWDESK, never to an account.
CREATE TABLE memory_entries (
    id         TEXT PRIMARY KEY NOT NULL,
    layer      TEXT NOT NULL CHECK (layer IN ('global', 'project', 'agent', 'session')),
    project_id TEXT REFERENCES projects (id) ON DELETE CASCADE,
    agent_id   TEXT REFERENCES agents (id) ON DELETE CASCADE,
    session_id TEXT REFERENCES agent_sessions (id) ON DELETE CASCADE,
    category   TEXT NOT NULL,
    title      TEXT NOT NULL CHECK (length(trim(title)) > 0),
    content    TEXT NOT NULL,
    -- The person's own words, when an agent learned it from them.
    said       TEXT,
    -- 'explicit' was said by the person, 'inferred' was concluded, 'manual' was typed by them.
    origin     TEXT NOT NULL CHECK (origin IN ('explicit', 'inferred', 'manual')),
    confidence REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0),
    -- Agents are given only what is active. What was dismissed stays, so it is not suggested again.
    status     TEXT NOT NULL CHECK (status IN ('active', 'suggested', 'dismissed', 'superseded')),
    learned_in TEXT REFERENCES agent_sessions (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (
        (layer = 'global'  AND project_id IS NULL     AND agent_id IS NULL     AND session_id IS NULL) OR
        (layer = 'project' AND project_id IS NOT NULL AND agent_id IS NULL     AND session_id IS NULL) OR
        (layer = 'agent'   AND project_id IS NOT NULL AND agent_id IS NOT NULL AND session_id IS NULL) OR
        (layer = 'session' AND project_id IS NOT NULL AND agent_id IS NOT NULL AND session_id IS NOT NULL)
    )
) STRICT;
CREATE INDEX idx_memory_scope ON memory_entries (layer, project_id, agent_id, status);
CREATE UNIQUE INDEX idx_memory_session ON memory_entries (session_id) WHERE session_id IS NOT NULL;

CREATE TABLE memory_updates (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    memory_id  TEXT NOT NULL REFERENCES memory_entries (id) ON DELETE CASCADE,
    action     TEXT NOT NULL CHECK (action IN (
                   'created', 'observed', 'confirmed', 'dismissed', 'edited', 'superseded', 'restored')),
    -- What it said before an edit, or why it was given up.
    detail     TEXT,
    session_id TEXT REFERENCES agent_sessions (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_memory_updates_entry ON memory_updates (memory_id, id DESC);

-- What a task was given in, and how it ended in Claude's words.
ALTER TABLE tasks ADD COLUMN session_id TEXT REFERENCES agent_sessions (id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN result TEXT;

-- When the session was last told what is remembered.
ALTER TABLE agent_sessions ADD COLUMN memory_at TEXT;
