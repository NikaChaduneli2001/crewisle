-- A team, and what it wrote, belongs to the conversation of its lead that it was made in. When the
-- lead goes on in another one, both are set aside under that conversation, until it goes back.
ALTER TABLE agents ADD COLUMN aside TEXT;
ALTER TABLE team_messages ADD COLUMN aside TEXT;
CREATE VIEW team_talk AS SELECT * FROM team_messages WHERE aside IS NULL;

-- Until now a note of Crewisle to the team stood where the lead had begun anew, and the team stayed.
-- The session before the last one that had begun by then is the one that was left.
CREATE TEMP TABLE begun_anew AS
    SELECT n.lead_id, max(n.id) AS note, ifnull((
        SELECT conversation_id FROM agent_sessions s
        WHERE s.agent_id = n.lead_id AND s.conversation_id != '' AND s.started_at < (
            SELECT max(started_at) FROM agent_sessions WHERE agent_id = n.lead_id AND started_at <= max(n.created_at))
        ORDER BY s.started_at DESC LIMIT 1), '') AS conversation
    FROM team_messages n WHERE n.sender = 'crewisle' AND n.recipient = 'team' GROUP BY n.lead_id;
-- Whom the lead has gone on with since then stays with it.
UPDATE agents SET aside = (SELECT conversation FROM begun_anew b WHERE b.lead_id = agents.lead_id)
WHERE lead_id IN (SELECT lead_id FROM begun_anew) AND NOT EXISTS (
    SELECT 1 FROM team_messages m JOIN begun_anew b ON b.lead_id = m.lead_id
    WHERE m.lead_id = agents.lead_id AND m.id > b.note AND agents.id IN (m.sender_id, m.recipient_id));
UPDATE team_messages SET aside = (SELECT conversation FROM begun_anew b WHERE b.lead_id = team_messages.lead_id)
WHERE id <= (SELECT note FROM begun_anew b WHERE b.lead_id = team_messages.lead_id);
DELETE FROM team_messages WHERE sender = 'crewisle' AND recipient = 'team';
DROP TABLE begun_anew;
