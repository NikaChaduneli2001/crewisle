//! What an agent is told of the memory when its conversation starts, and when it changes.
//! The tool adds it to the conversation as the answer to a hook, so no file is written.

use rusqlite::{params, OptionalExtension};

use super::store::{self, clip, Entry, Scope, CATEGORIES};
use crate::{
    cli::Provider,
    database::{now, Database},
    error::AppResult,
};

/// Claude Code takes at most 10,000 characters from a hook, and Codex as many bytes. Longer
/// answers are cut to a preview.
const MAX_CONTEXT: usize = 9_500;
const MAX_NOTE: usize = 420;
const MAX_SESSION: usize = 500;

/// What to tell an agent as its conversation starts or goes on. `source` is the tool's own
/// word for how: a resumed conversation still holds what it was told before.
pub fn at_start(db: &Database, scope: &Scope, conversation: &str, source: &str) -> AppResult<Option<String>> {
    let told: Option<String> = db.lock()?.query_row(
        "SELECT max(memory_at) FROM agent_sessions WHERE conversation_id = ?1 AND agent_id = ?2",
        [conversation, scope.agent_id],
        |row| row.get(0),
    )?;
    let text = match told.filter(|_| matches!(source, "resume" | "fork")) {
        Some(since) => changes(db, scope, &since)?,
        None => full(db, scope)?,
    };
    mark(db, scope)?;
    Ok(text)
}

/// What to tell an agent that is already running, along with the person's next words.
pub fn at_prompt(db: &Database, scope: &Scope) -> AppResult<Option<String>> {
    let told: Option<Option<String>> = db
        .lock()?
        .query_row("SELECT memory_at FROM agent_sessions WHERE id = ?1", [scope.session_id], |row| row.get(0))
        .optional()?;
    let Some(since) = told.flatten() else { return Ok(None) };
    let text = changes(db, scope, &since)?;
    if text.is_some() {
        mark(db, scope)?;
    }
    Ok(text)
}

fn mark(db: &Database, scope: &Scope) -> AppResult<()> {
    db.lock()?.execute("UPDATE agent_sessions SET memory_at = ?2 WHERE id = ?1", params![scope.session_id, now()])?;
    Ok(())
}

fn changes(db: &Database, scope: &Scope, since: &str) -> AppResult<Option<String>> {
    let changed = store::changed_since(db, scope, since)?;
    if changed.is_empty() {
        return Ok(None);
    }
    let mut text = Budget::new(measure(db, scope)?, "The memory that Crewisle keeps for this person's agents has changed.\n");
    for entry in &changed {
        text.add(&if entry.status == "active" { line(entry, scope) } else { format!("- No longer true: {}\n", entry.title) });
    }
    Ok(Some(text.finish()))
}

/// Everything the agent should know. Nothing when nothing is remembered.
pub fn full(db: &Database, scope: &Scope) -> AppResult<Option<String>> {
    let entries = store::visible(db, scope)?;
    let (agent, project): (String, Option<String>) = db.lock()?.query_row(
        "SELECT a.name, iif(p.for_task, NULL, p.name) FROM agents a JOIN projects p ON p.id = a.project_id WHERE a.id = ?1",
        [scope.agent_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let active = |layer: &str| -> Vec<&Entry> {
        entries.iter().filter(|entry| entry.layer == layer && entry.status == "active").collect()
    };
    let mut text = Budget::new(
        measure(db, scope)?,
        "# Memory\n\nCrewisle keeps this memory for all agents of this person, whichever account they use. It comes \
         from earlier work and can be out of date: what the person says now, and what is in the project, counts more.\n",
    );
    let empty = text.used;

    text.section("## The person", &active("global"), scope);
    let guesses: Vec<_> = entries.iter().filter(|entry| entry.status == "suggested").map(|entry| entry.title.as_str()).collect();
    if !guesses.is_empty() {
        text.add(&format!("\nGuesses about them that they have not confirmed, so not to act on: {}.\n", clip(&guesses.join("; "), MAX_NOTE)));
    }

    let notes = active("project");
    if !notes.is_empty() {
        text.add(&project.map_or("\n## This task\n".into(), |project| format!("\n## The project {project}\n")));
    }
    for category in &CATEGORIES {
        let here: Vec<_> = notes.iter().filter(|entry| entry.category == category.id).copied().collect();
        text.section(&format!("### {}", category.heading), &here, scope);
    }

    let (own, team): (Vec<_>, Vec<_>) = active("agent").into_iter().partition(|entry| entry.agent_id.as_deref() == Some(scope.agent_id));
    text.section(&format!("## Your own notes, {agent}"), &own, scope);
    text.section("## What others of your team noted", &team, scope);
    let unfinished = unfinished(db, scope)?;
    if !unfinished.is_empty() {
        text.add("\n### Instructions you did not finish\nThey are here for your information. Go on with one only if the person asks for it.\n");
        for task in unfinished {
            text.add(&format!("- {}\n", clip(&task, MAX_NOTE)));
        }
    }
    for (heading, own, limit) in [("## Your earlier sessions", true, 3), ("## What other agents did in this project", false, 5)] {
        let sessions = store::recent_sessions(db, scope, own, limit)?;
        if !sessions.is_empty() {
            text.add(&format!("\n{heading}\n"));
        }
        for session in sessions {
            let day = &session.updated_at[..10];
            let who = session.agent_name.filter(|_| !own).map(|name| format!(", {name}")).unwrap_or_default();
            text.add(&format!("{day}{who}:\n{}\n", clip(&session.content, MAX_SESSION)));
        }
    }
    Ok((text.used > empty).then(|| text.finish()))
}

/// Instructions of ended sessions that the agent neither completed nor failed.
fn unfinished(db: &Database, scope: &Scope) -> AppResult<Vec<String>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(
        "SELECT t.title FROM tasks t JOIN agent_sessions s ON s.id = t.session_id
         WHERE t.agent_id = ?1 AND t.status = 'active' AND s.id != ?2 AND s.ended_at IS NOT NULL
         ORDER BY t.created_at DESC LIMIT 3",
    )?;
    let titles = statement.query_map([scope.agent_id, scope.session_id], |row| row.get(0))?;
    Ok(titles.collect::<Result<_, _>>()?)
}

fn line(entry: &Entry, scope: &Scope) -> String {
    let content = clip(&entry.content.split_whitespace().collect::<Vec<_>>().join(" "), MAX_NOTE);
    let said = entry.said.as_ref().map(|said| format!(" They said: “{}”", clip(said, MAX_NOTE))).unwrap_or_default();
    let by = entry.agent_name.as_ref().filter(|_| entry.agent_id.as_deref() != Some(scope.agent_id));
    let by = by.map(|name| format!("{name} noted, ")).unwrap_or_default();
    format!("- [{}] {by}{}: {content}{said}\n", entry.short_id(), entry.title)
}

/// How the tool that the agent runs counts the length of a text.
type Measure = fn(&str) -> usize;

fn measure(db: &Database, scope: &Scope) -> AppResult<Measure> {
    let sql = "SELECT c.provider FROM agents a JOIN accounts c ON c.id = a.account_id WHERE a.id = ?1";
    let provider: String = db.lock()?.query_row(sql, [scope.agent_id], |row| row.get(0))?;
    Ok(match Provider::parse(&provider) {
        Provider::Claude => |text| text.chars().count(),
        Provider::Codex => str::len,
    })
}

/// Text that stops growing at the limit, and says so.
struct Budget {
    measure: Measure,
    text: String,
    used: usize,
    left_out: usize,
}

impl Budget {
    fn new(measure: Measure, start: &str) -> Self {
        Self { measure, text: start.into(), used: measure(start), left_out: 0 }
    }

    fn add(&mut self, part: &str) {
        let size = (self.measure)(part);
        if self.used + size > MAX_CONTEXT {
            self.left_out += 1;
            return;
        }
        self.text.push_str(part);
        self.used += size;
    }

    fn section(&mut self, heading: &str, entries: &[&Entry], scope: &Scope) {
        if !entries.is_empty() {
            self.add(&format!("\n{heading}\n"));
        }
        for entry in entries {
            self.add(&line(entry, scope));
        }
    }

    fn finish(mut self) -> String {
        if self.left_out > 0 {
            self.text.push_str(&format!("\n{} more did not fit here. The tool search_memory finds them.\n", self.left_out));
        }
        self.text
    }
}
