-- How hard an agent thinks, in the words of `claude --effort`. Without one it is up to the
-- account and the model.
ALTER TABLE agents ADD COLUMN effort TEXT CHECK (effort IN ('low', 'medium', 'high', 'xhigh', 'max'));
-- The level that Claude Code last said it uses. Some models have none.
ALTER TABLE agents ADD COLUMN effort_in_use TEXT;

-- The model a session was started with. A resumed conversation keeps it unless told otherwise.
ALTER TABLE agent_sessions ADD COLUMN model TEXT;
UPDATE agent_sessions SET model = (SELECT model FROM agents WHERE id = agent_id);
