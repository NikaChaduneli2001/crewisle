-- Timestamps are UTC RFC 3339 text with millisecond precision, so they sort lexically.
-- No table holds credentials: Claude Code keeps those in the macOS Keychain, per config directory.

CREATE TABLE accounts (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL CHECK (length(trim(name)) > 0),
    config_dir   TEXT NOT NULL UNIQUE,
    auth_status  TEXT NOT NULL DEFAULT 'unknown'
                 CHECK (auth_status IN ('unknown', 'signed_out', 'signed_in', 'error')),
    email        TEXT,
    plan         TEXT,
    is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    checked_at   TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX idx_accounts_single_default ON accounts (is_default) WHERE is_default = 1;

CREATE TABLE projects (
    id             TEXT PRIMARY KEY NOT NULL,
    name           TEXT NOT NULL CHECK (length(trim(name)) > 0),
    path           TEXT NOT NULL UNIQUE,
    execution_mode TEXT CHECK (execution_mode IN ('shared', 'worktree')),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
) STRICT;

CREATE TABLE project_accounts (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    PRIMARY KEY (project_id, account_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_project_accounts_account ON project_accounts (account_id);

-- An account with agents cannot be deleted from under them (RESTRICT).
CREATE TABLE agents (
    id             TEXT PRIMARY KEY NOT NULL,
    name           TEXT NOT NULL CHECK (length(trim(name)) > 0),
    project_id     TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    account_id     TEXT NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    execution_mode TEXT NOT NULL CHECK (execution_mode IN ('shared', 'worktree')),
    worktree_path  TEXT,
    branch         TEXT,
    status         TEXT NOT NULL DEFAULT 'idle' CHECK (status IN (
                       'idle', 'starting', 'running', 'waiting_approval',
                       'waiting_input', 'completed', 'failed', 'stopped')),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    CHECK (execution_mode = 'worktree' OR worktree_path IS NULL)
) STRICT;
CREATE INDEX idx_agents_project ON agents (project_id);
CREATE INDEX idx_agents_account ON agents (account_id);
CREATE INDEX idx_agents_status ON agents (status);

-- One row per launched process. pid and pid_started_at together identify an orphan
-- after a crash, because macOS reuses pids.
CREATE TABLE agent_sessions (
    id                TEXT PRIMARY KEY NOT NULL,
    agent_id          TEXT NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    account_id        TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    claude_session_id TEXT,
    pid               INTEGER,
    pid_started_at    TEXT,
    exit_code         INTEGER,
    end_reason        TEXT CHECK (end_reason IN ('exited', 'stopped', 'crashed', 'orphaned')),
    summary           TEXT,
    started_at        TEXT NOT NULL,
    ended_at          TEXT
) STRICT;
CREATE INDEX idx_sessions_agent ON agent_sessions (agent_id, started_at DESC);
CREATE INDEX idx_sessions_open ON agent_sessions (agent_id) WHERE ended_at IS NULL;

CREATE TABLE tasks (
    id           TEXT PRIMARY KEY NOT NULL,
    project_id   TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    agent_id     TEXT REFERENCES agents (id) ON DELETE SET NULL,
    title        TEXT NOT NULL CHECK (length(trim(title)) > 0),
    status       TEXT NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'active', 'completed', 'failed', 'cancelled')),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    completed_at TEXT
) STRICT;
CREATE INDEX idx_tasks_project ON tasks (project_id, status);
CREATE INDEX idx_tasks_agent ON tasks (agent_id, status);

-- Events outlive what they describe, so the feed stays truthful after a removal.
-- certainty separates what a hook or process reported from what CLAWDESK inferred.
CREATE TABLE agent_events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT NOT NULL,
    certainty  TEXT NOT NULL DEFAULT 'confirmed' CHECK (certainty IN ('confirmed', 'inferred')),
    summary    TEXT NOT NULL,
    metadata   TEXT CHECK (metadata IS NULL OR json_valid(metadata)),
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    agent_id   TEXT REFERENCES agents (id) ON DELETE SET NULL,
    session_id TEXT REFERENCES agent_sessions (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_events_agent ON agent_events (agent_id, id DESC);
CREATE INDEX idx_events_project ON agent_events (project_id, id DESC);

CREATE TABLE approvals (
    id          TEXT PRIMARY KEY NOT NULL,
    agent_id    TEXT NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    session_id  TEXT REFERENCES agent_sessions (id) ON DELETE CASCADE,
    tool_name   TEXT NOT NULL,
    request     TEXT NOT NULL CHECK (json_valid(request)),
    status      TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'approved', 'rejected', 'expired')),
    decided_via TEXT CHECK (decided_via IN ('island', 'terminal', 'approvals')),
    created_at  TEXT NOT NULL,
    decided_at  TEXT,
    CHECK ((status = 'pending') = (decided_at IS NULL))
) STRICT;
CREATE INDEX idx_approvals_pending ON approvals (created_at) WHERE status = 'pending';
CREATE INDEX idx_approvals_agent ON approvals (agent_id, created_at DESC);

-- Memory has no account column on purpose: it belongs to CLAWDESK, never to an account.
CREATE TABLE memory_entries (
    id           TEXT PRIMARY KEY NOT NULL,
    layer        TEXT NOT NULL CHECK (layer IN ('global', 'project', 'agent', 'session')),
    project_id   TEXT REFERENCES projects (id) ON DELETE CASCADE,
    agent_id     TEXT REFERENCES agents (id) ON DELETE CASCADE,
    session_id   TEXT REFERENCES agent_sessions (id) ON DELETE CASCADE,
    category     TEXT NOT NULL,
    title        TEXT NOT NULL,
    summary      TEXT NOT NULL,
    file_path    TEXT,
    origin       TEXT NOT NULL CHECK (origin IN ('explicit', 'inferred', 'manual')),
    confidence   REAL NOT NULL DEFAULT 1.0 CHECK (confidence BETWEEN 0.0 AND 1.0),
    status       TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suggested', 'superseded')),
    content_hash TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    CHECK (
        (layer = 'global'  AND project_id IS NULL     AND agent_id IS NULL     AND session_id IS NULL) OR
        (layer = 'project' AND project_id IS NOT NULL AND agent_id IS NULL     AND session_id IS NULL) OR
        (layer = 'agent'   AND project_id IS NOT NULL AND agent_id IS NOT NULL AND session_id IS NULL) OR
        (layer = 'session' AND project_id IS NOT NULL AND agent_id IS NOT NULL AND session_id IS NOT NULL)
    )
) STRICT;
CREATE INDEX idx_memory_scope ON memory_entries (layer, project_id, agent_id, status);
CREATE UNIQUE INDEX idx_memory_dedupe ON memory_entries (
    layer, ifnull(project_id, ''), ifnull(agent_id, ''), ifnull(session_id, ''), content_hash
);

CREATE TABLE memory_updates (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    memory_id        TEXT NOT NULL REFERENCES memory_entries (id) ON DELETE CASCADE,
    action           TEXT NOT NULL CHECK (action IN ('created', 'edited', 'confirmed', 'superseded')),
    previous_summary TEXT,
    source_event_id  INTEGER REFERENCES agent_events (id) ON DELETE SET NULL,
    created_at       TEXT NOT NULL
) STRICT;
CREATE INDEX idx_memory_updates_entry ON memory_updates (memory_id, id DESC);

CREATE TABLE application_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL CHECK (json_valid(value)),
    updated_at TEXT NOT NULL
) STRICT, WITHOUT ROWID;
