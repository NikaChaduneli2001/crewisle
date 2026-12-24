//! Sums up a session from what was recorded about it. Nothing here is a model's guess: the
//! instructions, how each ended, and the files are what the agent reported.

use rusqlite::{params, Connection};
use uuid::Uuid;

use super::store::clip;
use crate::{
    database::{now, Database},
    error::AppResult,
    hooks::describe::short,
};

const MAX_TASKS: usize = 12;
const MAX_FILES: usize = 12;
const MAX_LINES: usize = 5;
const MAX_RESULT: usize = 400;

/// Writes or refreshes the record of a session. One that the person edited stays as it is.
pub fn record(db: &Database, session_id: &str) -> AppResult<()> {
    let connection = db.lock()?;
    let Some((title, content)) = summary(&connection, session_id)? else { return Ok(()) };
    connection.execute(
        "INSERT INTO memory_entries (id, layer, project_id, agent_id, session_id, category, title, content, origin,
                confidence, status, learned_in, created_at, updated_at)
         SELECT ?1, 'session', a.project_id, a.id, s.id, 'session', ?3, ?4, 'inferred', 1, 'active', s.id, ?5, ?5
         FROM agent_sessions s JOIN agents a ON a.id = s.agent_id WHERE s.id = ?2
         ON CONFLICT (session_id) WHERE session_id IS NOT NULL DO UPDATE
         SET content = excluded.content, updated_at = excluded.updated_at
         WHERE origin != 'manual' AND content != excluded.content",
        params![Uuid::new_v4().to_string(), session_id, title, content, now()],
    )?;
    Ok(())
}

fn summary(connection: &Connection, session_id: &str) -> AppResult<Option<(String, String)>> {
    let mut statement =
        connection.prepare("SELECT title, status, result FROM tasks WHERE session_id = ?1 ORDER BY created_at, rowid")?;
    let tasks: Vec<(String, String, Option<String>)> =
        statement.query_map([session_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<Result<_, _>>()?;
    let Some((first, ..)) = tasks.first() else { return Ok(None) };

    let mut lines = Vec::new();
    if tasks.len() > MAX_TASKS {
        lines.push(format!("{} earlier instructions are left out.", tasks.len() - MAX_TASKS));
    }
    for (title, status, result) in tasks.iter().skip(tasks.len().saturating_sub(MAX_TASKS)) {
        let state = match status.as_str() {
            "completed" => "Done.",
            "failed" => "Failed.",
            "cancelled" => "Interrupted by the next instruction.",
            _ => "Not finished.",
        };
        let result = result.as_deref().map(|text| clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), MAX_RESULT));
        lines.push(format!("- “{}” {state} {}", short(title), result.unwrap_or_default()).trim_end().to_owned());
    }
    for (label, kinds, limit) in [
        ("Changed", "'file.edited'", MAX_FILES),
        ("Asked and answered", "'agent.answered'", MAX_LINES),
        ("Failed", "'tool.failed'", MAX_LINES),
    ] {
        let found = summaries(connection, session_id, kinds)?;
        if !found.is_empty() {
            let more = found.len().saturating_sub(limit);
            let shown = found.into_iter().take(limit).collect::<Vec<_>>().join(", ");
            lines.push(format!("{label}: {shown}{}", if more > 0 { format!(" and {more} more") } else { String::new() }));
        }
    }
    Ok(Some((short(first), lines.join("\n"))))
}

fn summaries(connection: &Connection, session_id: &str, kinds: &str) -> AppResult<Vec<String>> {
    let mut statement = connection.prepare(&format!(
        "SELECT summary FROM agent_events WHERE session_id = ?1 AND kind IN ({kinds}) GROUP BY summary ORDER BY min(id)"
    ))?;
    let found = statement.query_map([session_id], |row| row.get::<_, String>(0))?;
    let plain = |line: String| line.trim_start_matches("Edit: ").trim_start_matches("Answered: ").to_owned();
    Ok(found.map(|line| line.map(plain)).collect::<Result<_, _>>()?)
}
