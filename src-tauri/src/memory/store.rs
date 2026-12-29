//! What is remembered, and the rules for changing it.

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    database::{now, Database},
    error::{AppError, AppResult},
    redact::redact,
};

const MAX_TITLE: usize = 120;
const MAX_CONTENT: usize = 4000;
/// How sure a first guess about the person is. Each further session that sees it again takes
/// away part of the doubt, but only the person can make it certain.
const FIRST_GUESS: f64 = 0.4;
const DOUBT_LEFT: f64 = 0.6;
/// How sure a note is that an agent made about its own work.
const NOTED: f64 = 0.7;
/// The share of common words from which two notes say the same.
const SAME: f64 = 0.8;
const RELATED: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// About the person, for every project.
    Global,
    Project,
    Agent,
    /// What happened in one run of an agent. Written by Crewisle from events.
    Session,
}

impl Layer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Project => "project",
            Self::Agent => "agent",
            Self::Session => "session",
        }
    }
}

pub struct Category {
    pub id: &'static str,
    pub layer: Layer,
    pub heading: &'static str,
    /// Tells an agent what belongs here.
    pub hint: &'static str,
}

/// The kinds of notes. The kind alone decides the layer.
pub const CATEGORIES: [Category; 11] = {
    use Layer::{Agent, Global, Project};
    const fn category(id: &'static str, layer: Layer, heading: &'static str, hint: &'static str) -> Category {
        Category { id, layer, heading, hint }
    }
    [
        category("coding", Global, "Coding", "languages, frameworks, style and architecture the person prefers"),
        category("communication", Global, "Communication", "how the person wants to be written to"),
        category("workflow", Global, "Ways of working", "how the person wants work to be done, in any project"),
        category("architecture", Project, "Architecture", "how the project is built, its technologies and data"),
        category("decision", Project, "Decisions", "a choice that was made, and why"),
        category("convention", Project, "Conventions", "rules of this project for code, names and interfaces"),
        category("known_issue", Project, "Known issues", "a problem that is not solved yet"),
        category("progress", Project, "Current progress", "what is done and what comes next"),
        category("discovery", Agent, "Discoveries", "something you found out that you will need again"),
        category("dead_end", Agent, "Dead ends", "what you tried, and why it did not work"),
        category("unfinished", Agent, "Unfinished work", "where you stopped, and the next step"),
    ]
};

pub fn category(id: &str) -> AppResult<&'static Category> {
    CATEGORIES.iter().find(|known| known.id == id).ok_or_else(|| AppError::Invalid(format!("There is no kind {id}")))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub layer: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub category: String,
    pub title: String,
    pub content: String,
    pub said: Option<String>,
    pub origin: String,
    pub confidence: f64,
    pub status: String,
    /// In how many sessions it came up.
    pub seen: u32,
    /// The agent that noted it.
    pub learned_by: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Entry {
    /// Enough of the id to name it in a conversation.
    pub fn short_id(&self) -> &str {
        &self.id[..8]
    }

    /// Only the person changes what they wrote themselves, and what is known about them.
    fn is_theirs(&self) -> bool {
        self.origin == "manual" || self.layer == "global"
    }
}

const SELECT: &str = "SELECT m.id, m.layer, m.project_id, iif(p.for_task, NULL, p.name) AS project_name, m.agent_id, a.name AS agent_name,
        m.category, m.title, m.content, m.said, m.origin, m.confidence, m.status,
        1 + (SELECT count(*) FROM memory_updates WHERE memory_id = m.id AND action = 'observed') AS seen,
        learner.name AS learned_by, m.created_at, m.updated_at
    FROM memory_entries m
    LEFT JOIN projects p ON p.id = m.project_id
    LEFT JOIN agents a ON a.id = m.agent_id
    LEFT JOIN agent_sessions s ON s.id = m.learned_in
    LEFT JOIN agents learner ON learner.id = s.agent_id";

/// Everything one agent may know: about the person, its project and itself, and what others noted
/// that work on the same task with it.
const VISIBLE: &str = "(m.layer = 'global' OR (m.layer = 'project' AND m.project_id = ?1)
        OR (m.layer = 'agent' AND m.agent_id IN (
            SELECT other.id FROM agents me JOIN agents other ON ifnull(other.lead_id, other.id) = ifnull(me.lead_id, me.id)
            WHERE me.id = ?2)))";

fn from_row(row: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get("id")?,
        layer: row.get("layer")?,
        project_id: row.get("project_id")?,
        project_name: row.get("project_name")?,
        agent_id: row.get("agent_id")?,
        agent_name: row.get("agent_name")?,
        category: row.get("category")?,
        title: row.get("title")?,
        content: row.get("content")?,
        said: row.get("said")?,
        origin: row.get("origin")?,
        confidence: row.get("confidence")?,
        status: row.get("status")?,
        seen: row.get("seen")?,
        learned_by: row.get("learned_by")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn query(connection: &Connection, rest: &str, arguments: impl rusqlite::Params) -> AppResult<Vec<Entry>> {
    let mut statement = connection.prepare(&format!("{SELECT} {rest}"))?;
    let entries = statement.query_map(arguments, from_row)?;
    Ok(entries.collect::<Result<_, _>>()?)
}

fn get(connection: &Connection, id: &str) -> AppResult<Entry> {
    let found = connection.query_row(&format!("{SELECT} WHERE m.id = ?1"), [id], from_row).optional()?;
    found.ok_or_else(|| AppError::Invalid("This memory no longer exists".into()))
}

fn log(connection: &Connection, id: &str, action: &str, detail: Option<&str>, session_id: Option<&str>) -> AppResult<()> {
    connection.execute(
        "INSERT INTO memory_updates (memory_id, action, detail, session_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, action, detail, session_id, now()],
    )?;
    Ok(())
}

/// The agent on whose behalf something is read or written.
#[derive(Debug, Clone, Copy)]
pub struct Scope<'a> {
    pub project_id: &'a str,
    pub agent_id: &'a str,
    pub session_id: &'a str,
    /// It belongs to no project, and finds what is known about any of them.
    pub sees_all: bool,
}

pub fn visible(db: &Database, scope: &Scope) -> AppResult<Vec<Entry>> {
    let connection = db.lock()?;
    query(&connection, &format!("WHERE {VISIBLE} ORDER BY m.updated_at DESC"), [scope.project_id, scope.agent_id])
}

/// What others changed since then. What this agent saved itself it already knows.
pub fn changed_since(db: &Database, scope: &Scope, since: &str) -> AppResult<Vec<Entry>> {
    let connection = db.lock()?;
    let rest = format!(
        "WHERE {VISIBLE} AND m.updated_at > ?3 AND m.status IN ('active', 'superseded') AND s.agent_id IS NOT ?2
         ORDER BY m.updated_at"
    );
    query(&connection, &rest, [scope.project_id, scope.agent_id, since])
}

/// The latest sessions in the agent's project, other than its present one. What a helper did is
/// part of what its lead did.
pub fn recent_sessions(db: &Database, scope: &Scope, own: bool, limit: u32) -> AppResult<Vec<Entry>> {
    let connection = db.lock()?;
    query(
        &connection,
        "WHERE m.layer = 'session' AND m.project_id = ?1 AND (m.agent_id = ?2) = ?3 AND m.session_id != ?4
               AND (?3 OR m.agent_id NOT IN (SELECT id FROM agents WHERE lead_id IS NOT NULL))
         ORDER BY m.updated_at DESC LIMIT ?5",
        params![scope.project_id, scope.agent_id, own, scope.session_id, limit],
    )
}

/// Notes and sessions that contain at least one of the words, best match first. An agent
/// finds only what it may know, sessions of its whole project included, or everything if it `sees_all`.
pub fn search(db: &Database, scope: Option<&Scope>, text: &str, limit: usize) -> AppResult<Vec<Entry>> {
    let wanted = words(text);
    let entries = {
        let connection = db.lock()?;
        match scope {
            Some(scope) => query(
                &connection,
                &format!(
                    "WHERE m.status = 'active' AND (?3 OR {VISIBLE} OR (m.layer = 'session' AND m.project_id = ?1))
                     ORDER BY m.updated_at DESC"
                ),
                params![scope.project_id, scope.agent_id, scope.sees_all],
            )?,
            None => query(&connection, "WHERE m.status != 'dismissed' ORDER BY m.updated_at DESC", [])?,
        }
    };
    let mut found: Vec<_> = entries
        .into_iter()
        .map(|entry| {
            let text = format!("{} {}", entry.title, entry.content).to_lowercase();
            (wanted.iter().filter(|word| text.contains(word.as_str())).count(), entry)
        })
        // A person who types several words means all of them.
        .filter(|(count, _)| *count > 0 && (scope.is_some() || *count == wanted.len()))
        .collect();
    found.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    Ok(found.into_iter().take(limit).map(|(_, entry)| entry).collect())
}

/// Every note, without the sessions.
pub fn notes(db: &Database) -> AppResult<Vec<Entry>> {
    let connection = db.lock()?;
    query(&connection, "WHERE m.layer != 'session' AND m.status != 'dismissed' ORDER BY m.updated_at DESC", [])
}

pub fn sessions(db: &Database, agent_id: Option<&str>) -> AppResult<Vec<Entry>> {
    let connection = db.lock()?;
    query(
        &connection,
        "WHERE m.layer = 'session' AND (?1 IS NULL OR m.agent_id = ?1) ORDER BY m.created_at DESC",
        [agent_id],
    )
}

pub struct Note<'a> {
    pub category: &'static Category,
    pub title: &'a str,
    pub content: &'a str,
    /// What the person said, word for word, that it comes from.
    pub said: Option<&'a str>,
    /// The id of the note it takes the place of.
    pub replaces: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Saved,
    Updated,
    /// About the person, and waits for their confirmation.
    Suggested,
    Known,
    /// The person said before that it is not so.
    Declined,
}

pub struct Remembered {
    pub outcome: Outcome,
    pub entry: Entry,
    /// Notes that may say something different about the same.
    pub related: Vec<Entry>,
}

/// Takes in what an agent wants to keep. About the person it keeps only what they really
/// said. Anything else about them is a guess that waits for their confirmation, however sure
/// the agent sounds: it may have read it in a file or on a web page.
pub fn remember(db: &Database, scope: &Scope, note: &Note) -> AppResult<Remembered> {
    let (title, content) = clean(note.title, note.content)?;
    let layer = note.category.layer;
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    let said = match note.said {
        Some(words) if has_said(&transaction, scope.agent_id, words)? => Some(redact(words.trim())),
        _ => None,
    };
    let is_guess = layer == Layer::Global && said.is_none();
    let replaced = note.replaces.map(|id| find(&transaction, scope, id)).transpose()?;
    if let Some(old) = &replaced {
        if old.layer != layer.as_str() {
            return Err(AppError::Invalid("A note can only replace one of the same kind of memory".into()));
        }
        if old.is_theirs() && said.is_none() {
            return Err(theirs());
        }
    }

    let known = query(
        &transaction,
        &format!("WHERE {VISIBLE} AND m.layer = ?3 ORDER BY m.updated_at DESC"),
        [scope.project_id, scope.agent_id, layer.as_str()],
    )?;
    let new_words = words(&format!("{title} {content}"));
    let likeness = |entry: &Entry| alike(&new_words, &words(&format!("{} {}", entry.title, entry.content)));
    let twin = known.iter().find(|it| plain(&it.title) == plain(&title)).or_else(|| known.iter().find(|it| likeness(it) >= SAME));

    let (id, outcome) = match twin {
        Some(twin) if twin.status == "dismissed" && is_guess => (twin.id.clone(), Outcome::Declined),
        Some(twin) if is_guess && twin.status == "active" => (twin.id.clone(), Outcome::Known),
        Some(twin) if is_guess => {
            let seen_here = "SELECT EXISTS (SELECT 1 FROM memory_updates
                             WHERE memory_id = ?1 AND session_id = ?2 AND action IN ('created', 'observed'))";
            if !transaction.query_row(seen_here, [&twin.id, scope.session_id], |row| row.get::<_, bool>(0))? {
                transaction.execute(
                    "UPDATE memory_entries SET confidence = 1 - (1 - confidence) * ?2, status = 'suggested', updated_at = ?3
                     WHERE id = ?1",
                    params![twin.id, DOUBT_LEFT, now()],
                )?;
                log(&transaction, &twin.id, "observed", None, Some(scope.session_id))?;
            }
            (twin.id.clone(), Outcome::Suggested)
        }
        Some(twin) if twin.status == "active" && twin.content == content => (twin.id.clone(), Outcome::Known),
        Some(twin) if twin.is_theirs() && said.is_none() => return Err(theirs()),
        Some(twin) => {
            let origin = if said.is_some() { "explicit" } else { "inferred" };
            transaction.execute(
                "UPDATE memory_entries SET title = ?2, content = ?3, category = ?4, said = ifnull(?5, said), origin = ?6,
                        confidence = ?7, status = 'active', learned_in = ?8, updated_at = ?9 WHERE id = ?1",
                params![twin.id, title, content, note.category.id, said, origin, sureness(&said), scope.session_id, now()],
            )?;
            log(&transaction, &twin.id, "edited", Some(&twin.content), Some(scope.session_id))?;
            (twin.id.clone(), Outcome::Updated)
        }
        None => {
            let id = Uuid::new_v4().to_string();
            transaction.execute(
                "INSERT INTO memory_entries (id, layer, project_id, agent_id, category, title, content, said, origin,
                        confidence, status, learned_in, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
                params![
                    id,
                    layer.as_str(),
                    (layer != Layer::Global).then_some(scope.project_id),
                    (layer == Layer::Agent).then_some(scope.agent_id),
                    note.category.id,
                    title,
                    content,
                    said,
                    if said.is_some() { "explicit" } else { "inferred" },
                    if is_guess { FIRST_GUESS } else { sureness(&said) },
                    if is_guess { "suggested" } else { "active" },
                    scope.session_id,
                    now()
                ],
            )?;
            log(&transaction, &id, "created", None, Some(scope.session_id))?;
            (id, if is_guess { Outcome::Suggested } else { Outcome::Saved })
        }
    };
    if let Some(old) = replaced.filter(|old| old.id != id) {
        give_up(&transaction, &old.id, Some(&title), Some(scope.session_id))?;
    }
    let is_open = |entry: &&Entry| entry.id != id && entry.status == "active" && note.replaces.is_none_or(|old| !entry.id.starts_with(old));
    let related = known.iter().filter(is_open).filter(|entry| likeness(entry) >= RELATED).take(3).cloned().collect();
    let entry = get(&transaction, &id)?;
    transaction.commit()?;
    Ok(Remembered { outcome, entry, related })
}

fn sureness(said: &Option<String>) -> f64 {
    if said.is_some() { 1.0 } else { NOTED }
}

fn theirs() -> AppError {
    AppError::Invalid("Only the person can change this note. Tell them if it is wrong: they can edit it under Memory.".into())
}

/// Marks a note as no longer true. It stays, so the person can bring it back.
pub fn retire(db: &Database, scope: &Scope, id: &str, reason: &str) -> AppResult<Entry> {
    let connection = db.lock()?;
    let entry = find(&connection, scope, id)?;
    if entry.is_theirs() {
        return Err(theirs());
    }
    give_up(&connection, &entry.id, Some(&redact(reason)), Some(scope.session_id))?;
    Ok(entry)
}

fn give_up(connection: &Connection, id: &str, reason: Option<&str>, session_id: Option<&str>) -> AppResult<()> {
    connection.execute(
        "UPDATE memory_entries SET status = 'superseded', learned_in = ifnull(?2, learned_in), updated_at = ?3 WHERE id = ?1",
        params![id, session_id, now()],
    )?;
    log(connection, id, "superseded", reason, session_id)
}

/// Finds a current note by its short id, among those the agent may know.
fn find(connection: &Connection, scope: &Scope, id: &str) -> AppResult<Entry> {
    let id = id.trim().trim_matches(['[', ']']);
    let known = query(
        connection,
        &format!("WHERE {VISIBLE} AND m.status IN ('active', 'suggested') AND substr(m.id, 1, length(?3)) = ?3"),
        [scope.project_id, scope.agent_id, id],
    )?;
    match <[Entry; 1]>::try_from(known) {
        Ok([entry]) if id.len() >= 8 => Ok(entry),
        _ => Err(AppError::Invalid(format!("There is no note with the id {id}"))),
    }
}

/// Whether the person really sent these words to the agent. Case, spaces and punctuation
/// don't count.
fn has_said(connection: &Connection, agent_id: &str, quote: &str) -> AppResult<bool> {
    let quote = plain(quote);
    if quote.chars().count() < 6 {
        return Ok(false);
    }
    let mut statement =
        connection.prepare(
            "SELECT title, created_at FROM tasks WHERE agent_id = ?1 AND by_agent = 0
             UNION ALL
             SELECT text, created_at FROM team_messages WHERE recipient_id = ?1 AND sender = 'person' AND kind = 'answer'
             ORDER BY created_at DESC LIMIT 200",
        )?;
    let sent = statement.query_map([agent_id], |row| row.get::<_, String>(0))?;
    for text in sent {
        if format!(" {} ", plain(&text?)).contains(&format!(" {quote} ")) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn plain(text: &str) -> String {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

fn words(text: &str) -> HashSet<String> {
    plain(text).split(' ').filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

fn alike(one: &HashSet<String>, two: &HashSet<String>) -> f64 {
    let common = one.intersection(two).count();
    common as f64 / (one.len() + two.len() - common).max(1) as f64
}

fn clean(title: &str, content: &str) -> AppResult<(String, String)> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(AppError::Invalid("A memory needs a title".into()));
    }
    Ok((clip(&redact(&title), MAX_TITLE), clip(&redact(content.trim()), MAX_CONTENT)))
}

pub fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// What the person writes or changes themselves.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub category: String,
    pub title: String,
    pub content: String,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
}

pub fn add(db: &Database, draft: &Draft) -> AppResult<()> {
    let (title, content) = clean(&draft.title, &draft.content)?;
    let category = category(&draft.category)?;
    let connection = db.lock()?;
    let id = Uuid::new_v4().to_string();
    connection.execute(
        "INSERT INTO memory_entries (id, layer, project_id, agent_id, category, title, content, origin, confidence,
                status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'manual', 1, 'active', ?8, ?8)",
        params![id, category.layer.as_str(), draft.project_id, draft.agent_id, category.id, title, content, now()],
    )?;
    log(&connection, &id, "created", None, None)
}

/// Changes a note, which makes it the person's own. A guess that they put right is confirmed.
pub fn edit(db: &Database, id: &str, title: &str, content: &str) -> AppResult<()> {
    let (title, content) = clean(title, content)?;
    let connection = db.lock()?;
    let before = get(&connection, id)?;
    connection.execute(
        "UPDATE memory_entries SET title = ?2, content = ?3, origin = 'manual', said = NULL, confidence = 1,
                status = 'active', learned_in = NULL, updated_at = ?4 WHERE id = ?1",
        params![id, title, content, now()],
    )?;
    log(&connection, id, "edited", Some(&before.content), None)
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Confirm,
    Dismiss,
    /// Brings back what an agent gave up.
    Restore,
}

pub fn judge(db: &Database, id: &str, verdict: Verdict) -> AppResult<()> {
    let connection = db.lock()?;
    let (from, status, action) = match verdict {
        Verdict::Confirm => ("suggested", "active", "confirmed"),
        Verdict::Dismiss => ("suggested", "dismissed", "dismissed"),
        Verdict::Restore => ("superseded", "active", "restored"),
    };
    let changed = connection.execute(
        "UPDATE memory_entries SET status = ?3, confidence = iif(?4 = 'confirmed', 1, confidence), learned_in = NULL,
                updated_at = ?5 WHERE id = ?1 AND status = ?2",
        params![id, from, status, action, now()],
    )?;
    if changed == 0 {
        return Err(AppError::Invalid("This memory has changed in the meantime".into()));
    }
    log(&connection, id, action, None, None)
}

/// Deletes one memory for good. For a session this includes what its tasks came to.
pub fn delete(db: &Database, id: &str) -> AppResult<()> {
    let connection = db.lock()?;
    connection.execute(
        "UPDATE tasks SET result = NULL WHERE session_id = (SELECT session_id FROM memory_entries WHERE id = ?1)",
        [id],
    )?;
    connection.execute("DELETE FROM memory_entries WHERE id = ?1", [id])?;
    Ok(())
}

/// Deletes everything remembered about the person, about a project with its agents, or by one
/// agent. Without either it deletes only what is about the person.
pub fn forget(db: &Database, project_id: Option<&str>, agent_id: Option<&str>) -> AppResult<()> {
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    let (what, id) = match (project_id, agent_id) {
        (_, Some(agent)) => ("agent_id = ?1", agent),
        (Some(project), None) => ("project_id = ?1", project),
        (None, None) => ("layer = ?1", "global"),
    };
    if project_id.or(agent_id).is_some() {
        transaction.execute(&format!("UPDATE tasks SET result = NULL WHERE {what}"), [id])?;
    }
    transaction.execute(&format!("DELETE FROM memory_entries WHERE {what}"), [id])?;
    Ok(transaction.commit()?)
}
