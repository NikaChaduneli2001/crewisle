//! What the database knows about agents, their sessions, tasks and approvals.

use std::{
    env,
    path::{Path, PathBuf},
};

use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use uuid::Uuid;

use super::progress::{Step, Writing};
use crate::{
    cli::Provider,
    database::{now, Database},
    error::{AppError, AppResult},
    memory::clip,
    redact::redact,
    settings::Effort,
};

const MAX_RESULT: usize = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Idle,
    Starting,
    Running,
    WaitingApproval,
    WaitingInput,
    Completed,
    Failed,
    Stopped,
}

impl Status {
    const ALL: [(Self, &'static str); 8] = [
        (Self::Idle, "idle"),
        (Self::Starting, "starting"),
        (Self::Running, "running"),
        (Self::WaitingApproval, "waiting_approval"),
        (Self::WaitingInput, "waiting_input"),
        (Self::Completed, "completed"),
        (Self::Failed, "failed"),
        (Self::Stopped, "stopped"),
    ];

    pub fn as_str(self) -> &'static str {
        Self::ALL.iter().find(|(status, _)| *status == self).map_or("idle", |(_, text)| text)
    }

    fn parse(text: &str) -> Self {
        Self::ALL.iter().find(|(_, known)| *known == text).map_or(Self::Idle, |(status, _)| *status)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub project_id: String,
    /// Nothing for a task that belongs to no project.
    pub project_name: Option<String>,
    #[serde(skip)]
    pub project_path: PathBuf,
    /// The folder that was made for such a task alone, the way people write it.
    pub own_folder: Option<String>,
    pub account_id: String,
    pub account_name: String,
    /// Whose tool it runs, which is up to the account.
    pub provider: Provider,
    #[serde(skip)]
    pub config_dir: PathBuf,
    pub execution_mode: String,
    /// The agent that brought it in for a part of its task. Both work in the same folder.
    pub lead_id: Option<String>,
    /// What in the task called for it.
    pub purpose: Option<String>,
    pub worktree_path: Option<PathBuf>,
    pub branch: Option<String>,
    /// What it is started with. Without one the account's own default counts.
    pub model: Option<String>,
    /// How hard it thinks. Without one that is up to the account and the model.
    pub effort: Option<Effort>,
    /// What the tool last said it uses.
    pub model_in_use: Option<String>,
    pub effort_in_use: Option<String>,
    pub status: Status,
    pub activity: Option<String>,
    /// What it was last asked for, unless a new conversation has begun since.
    pub task: Option<String>,
    /// When the latest session started.
    pub started_at: Option<String>,
    /// The conversation that can be resumed.
    #[serde(skip)]
    pub conversation: Option<String>,
    /// The model that was chosen when the conversation last ran.
    #[serde(skip)]
    pub conversation_model: Option<String>,
    pub can_resume: bool,
    /// Whether its process is running. Filled in from the runtime.
    pub connected: bool,
    /// It was started before its model or effort was changed. Also filled in from the runtime.
    pub choice_waits: bool,
    /// It lost its connection and is told to go on in a moment. From the runtime too.
    pub retrying: bool,
    /// What it asks in its terminal, which is no permission request. From there as well.
    pub question: Option<String>,
    /// Since when it waits for the person, with a question or a permission request.
    pub waiting_since: Option<String>,
    /// Its own plan, and where it writes. From the runtime as well.
    pub steps: Vec<Step>,
    pub writing: Option<Writing>,
}

const SELECT: &str = "SELECT a.id, a.name, a.project_id, iif(p.for_task, NULL, p.name), p.path, a.account_id, c.name, c.config_dir,
           a.execution_mode, a.worktree_path, a.branch, a.status, a.activity,
           (SELECT title FROM tasks t
            WHERE agent_id = a.id AND NOT EXISTS (
                SELECT 1 FROM agent_sessions WHERE agent_id = a.id AND conversation_id = '' AND started_at > t.created_at)
            ORDER BY created_at DESC, rowid DESC LIMIT 1),
           (SELECT started_at FROM agent_sessions WHERE agent_id = a.id ORDER BY started_at DESC LIMIT 1),
           (SELECT nullif(conversation_id, '') FROM agent_sessions
            WHERE agent_id = a.id AND conversation_id IS NOT NULL ORDER BY started_at DESC LIMIT 1),
           a.model, a.model_in_use, a.effort, a.effort_in_use,
           (SELECT model FROM agent_sessions
            WHERE agent_id = a.id AND conversation_id IS NOT NULL ORDER BY started_at DESC LIMIT 1),
           c.provider, a.lead_id, a.purpose, p.for_task
    FROM agents a JOIN projects p ON p.id = a.project_id JOIN accounts c ON c.id = a.account_id";

/// A path with `~` in place of the home folder.
fn from_home(path: &Path) -> String {
    let inside = env::home_dir().and_then(|home| Some(format!("~/{}", path.strip_prefix(home).ok()?.display())));
    inside.unwrap_or_else(|| path.display().to_string())
}

fn from_row(row: &Row) -> rusqlite::Result<Agent> {
    let path = |index| row.get::<_, String>(index).map(PathBuf::from);
    let conversation: Option<String> = row.get(15)?;
    Ok(Agent {
        id: row.get(0)?,
        name: row.get(1)?,
        project_id: row.get(2)?,
        project_name: row.get(3)?,
        project_path: path(4)?,
        account_id: row.get(5)?,
        account_name: row.get(6)?,
        config_dir: path(7)?,
        execution_mode: row.get(8)?,
        worktree_path: row.get::<_, Option<String>>(9)?.map(PathBuf::from),
        branch: row.get(10)?,
        status: Status::parse(&row.get::<_, String>(11)?),
        activity: row.get(12)?,
        task: row.get(13)?,
        started_at: row.get(14)?,
        can_resume: conversation.is_some(),
        conversation,
        model: row.get(16)?,
        model_in_use: row.get(17)?,
        effort: row.get::<_, Option<String>>(18)?.as_deref().and_then(Effort::parse),
        effort_in_use: row.get(19)?,
        conversation_model: row.get(20)?,
        provider: Provider::parse(&row.get::<_, String>(21)?),
        lead_id: row.get(22)?,
        purpose: row.get(23)?,
        own_folder: if row.get(24)? { Some(from_home(&path(4)?)) } else { None },
        connected: false,
        choice_waits: false,
        retrying: false,
        question: None,
        waiting_since: None,
        steps: Vec::new(),
        writing: None,
    })
}

/// All agents, but for those that a lead brought in for another conversation than its present one.
pub fn list(db: &Database) -> AppResult<Vec<Agent>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(&format!("{SELECT} WHERE a.aside IS NULL ORDER BY a.created_at, a.rowid"))?;
    let agents = statement.query_map([], from_row)?;
    Ok(agents.collect::<Result<_, _>>()?)
}

pub fn get(db: &Database, id: &str) -> AppResult<Agent> {
    let found = db.lock()?.query_row(&format!("{SELECT} WHERE a.id = ?1"), [id], from_row).optional()?;
    found.ok_or_else(|| AppError::Invalid("This agent no longer exists".into()))
}

pub struct NewAgent<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub project_id: &'a str,
    pub account_id: &'a str,
    pub execution_mode: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<Effort>,
    pub worktree: Option<(&'a str, &'a str)>,
    /// Who brought it in, and what for.
    pub lead: Option<(&'a str, &'a str)>,
}

pub fn insert(db: &Database, new: &NewAgent) -> AppResult<()> {
    let (worktree_path, branch) = new.worktree.unzip();
    let (lead_id, purpose) = new.lead.unzip();
    db.lock()?.execute(
        "INSERT INTO agents
             (id, name, project_id, account_id, execution_mode, worktree_path, branch, model, effort,
              lead_id, purpose, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![
            new.id, new.name, new.project_id, new.account_id, new.execution_mode, worktree_path, branch, new.model,
            new.effort.map(Effort::as_str), lead_id, purpose, now()
        ],
    )?;
    Ok(())
}

pub fn rename(db: &Database, id: &str, name: &str) -> AppResult<()> {
    match db.lock()?.execute("UPDATE agents SET name = ?2, updated_at = ?3 WHERE id = ?1", params![id, name, now()])? {
        0 => Err(AppError::Invalid("This agent no longer exists".into())),
        _ => Ok(()),
    }
}

pub fn set_model(db: &Database, id: &str, model: Option<&str>) -> AppResult<()> {
    match db.lock()?.execute("UPDATE agents SET model = ?2, updated_at = ?3 WHERE id = ?1", params![id, model, now()])? {
        0 => Err(AppError::Invalid("This agent no longer exists".into())),
        _ => Ok(()),
    }
}

pub fn set_effort(db: &Database, id: &str, effort: Option<Effort>) -> AppResult<()> {
    let sql = "UPDATE agents SET effort = ?2, updated_at = ?3 WHERE id = ?1";
    match db.lock()?.execute(sql, params![id, effort.map(Effort::as_str), now()])? {
        0 => Err(AppError::Invalid("This agent no longer exists".into())),
        _ => Ok(()),
    }
}

/// Stores the model and the effort that are really used, and returns whether that is news.
pub fn set_in_use(db: &Database, id: &str, model: &str, effort: Option<&str>) -> AppResult<bool> {
    let sql = "UPDATE agents SET model_in_use = ?2, effort_in_use = ?3
               WHERE id = ?1 AND (model_in_use IS NOT ?2 OR effort_in_use IS NOT ?3)";
    Ok(db.lock()?.execute(sql, params![id, model, effort])? > 0)
}

pub fn delete(db: &Database, id: &str) -> AppResult<()> {
    db.lock()?.execute("DELETE FROM agents WHERE id = ?1", [id])?;
    Ok(())
}

/// Stores a status, and the activity too when there is a new one.
pub fn set_status(db: &Database, id: &str, status: Status, activity: Option<&str>) -> AppResult<()> {
    db.lock()?.execute(
        "UPDATE agents SET status = ?2, activity = ifnull(?3, activity), updated_at = ?4 WHERE id = ?1",
        params![id, status.as_str(), activity.map(redact), now()],
    )?;
    Ok(())
}

/// Makes the person's words the agent's task in its present session, unless they already are.
/// Another that was still open is closed as cancelled.
pub fn set_task(db: &Database, agent_id: &str, title: &str) -> AppResult<()> {
    begin_task(db, agent_id, title, false)
}

/// The same for a task that another agent gave it.
pub fn set_part(db: &Database, agent_id: &str, title: &str) -> AppResult<()> {
    begin_task(db, agent_id, title, true)
}

fn begin_task(db: &Database, agent_id: &str, title: &str, by_agent: bool) -> AppResult<()> {
    const SESSION: &str = "SELECT id FROM agent_sessions WHERE agent_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT 1";
    let title = redact(title.trim());
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    let is_open = transaction.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE agent_id = ?1 AND status = 'active' AND title = ?2
                            AND session_id IS ({SESSION}))"
        ),
        params![agent_id, title],
        |row| row.get::<_, bool>(0),
    )?;
    if is_open {
        return Ok(());
    }
    transaction.execute(
        "UPDATE tasks SET status = 'cancelled', updated_at = ?2 WHERE agent_id = ?1 AND status = 'active'",
        params![agent_id, now()],
    )?;
    transaction.execute(
        &format!(
            "INSERT INTO tasks (id, project_id, agent_id, session_id, title, status, by_agent, created_at, updated_at)
             SELECT ?2, project_id, id, ({SESSION}), ?3, 'active', ?5, ?4, ?4 FROM agents WHERE id = ?1"
        ),
        params![agent_id, Uuid::new_v4().to_string(), title, now(), by_agent],
    )?;
    Ok(transaction.commit()?)
}

/// Closes the open task, with what the agent said at the end of it.
pub fn finish_task(db: &Database, agent_id: &str, succeeded: bool, result: &str) -> AppResult<()> {
    let status = if succeeded { "completed" } else { "failed" };
    let result = Some(clip(&redact(result.trim()), MAX_RESULT)).filter(|text| !text.is_empty());
    db.lock()?.execute(
        "UPDATE tasks SET status = ?2, result = ?3, completed_at = iif(?2 = 'completed', ?4, NULL), updated_at = ?4
         WHERE agent_id = ?1 AND status = 'active'",
        params![agent_id, status, result, now()],
    )?;
    Ok(())
}

/// Records a session. Its conversation is not known before the tool names it, and empty if it `is_new`.
pub fn start_session(
    db: &Database,
    id: &str,
    agent: &Agent,
    is_new: bool,
    pid: u32,
    pid_started_at: Option<&str>,
) -> AppResult<()> {
    db.lock()?.execute(
        "INSERT INTO agent_sessions (id, agent_id, account_id, conversation_id, pid, pid_started_at, model, started_at)
         VALUES (?1, ?2, ?3, iif(?4, '', NULL), ?5, ?6, ?7, ?8)",
        params![id, agent.id, agent.account_id, is_new, pid, pid_started_at, agent.model, now()],
    )?;
    Ok(())
}

/// Every report names the conversation. It changes when the person clears it or goes back to another.
/// The tool keeps none that `is_empty`, so there is nothing to go on with before something is said.
pub fn set_conversation(db: &Database, session_id: &str, conversation: &str, is_empty: bool) -> AppResult<()> {
    db.lock()?.execute(
        "UPDATE agent_sessions SET conversation_id = iif(?3, '', ?2) WHERE id = ?1 AND conversation_id IS NOT ?2",
        params![session_id, conversation, is_empty],
    )?;
    Ok(())
}

pub fn end_session(db: &Database, id: &str, reason: &str, exit_code: Option<u32>) -> AppResult<()> {
    db.lock()?.execute(
        "UPDATE agent_sessions SET ended_at = ?2, end_reason = ?3, exit_code = ?4 WHERE id = ?1 AND ended_at IS NULL",
        params![id, now(), reason, exit_code],
    )?;
    Ok(())
}

pub struct OpenSession {
    pub id: String,
    pub agent_id: String,
    pub project_id: String,
    pub pid: Option<u32>,
    pub pid_started_at: Option<String>,
}

/// Sessions that never got an end, because Crewisle itself was cut off.
pub fn open_sessions(db: &Database) -> AppResult<Vec<OpenSession>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(
        "SELECT s.id, s.agent_id, a.project_id, s.pid, s.pid_started_at
         FROM agent_sessions s JOIN agents a ON a.id = s.agent_id WHERE s.ended_at IS NULL",
    )?;
    let sessions = statement.query_map([], |row| {
        Ok(OpenSession {
            id: row.get(0)?,
            agent_id: row.get(1)?,
            project_id: row.get(2)?,
            pid: row.get(3)?,
            pid_started_at: row.get(4)?,
        })
    })?;
    Ok(sessions.collect::<Result<_, _>>()?)
}

/// Puts agents and requests that were live when Crewisle was cut off into a truthful state.
pub fn settle_after_restart(db: &Database) -> AppResult<()> {
    let connection = db.lock()?;
    connection.execute(
        "UPDATE agents SET status = 'stopped', updated_at = ?1
         WHERE status IN ('starting', 'running', 'waiting_approval', 'waiting_input')",
        [now()],
    )?;
    connection.execute("UPDATE approvals SET status = 'expired', decided_at = ?1 WHERE status = 'pending'", [now()])?;
    Ok(())
}

pub fn insert_approval(
    db: &Database,
    id: &str,
    agent_id: &str,
    session_id: &str,
    tool: &str,
    request: &serde_json::Value,
) -> AppResult<()> {
    db.lock()?.execute(
        "INSERT INTO approvals (id, agent_id, session_id, tool_name, request, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, agent_id, session_id, tool, request.to_string(), now()],
    )?;
    Ok(())
}

pub fn settle_approval(db: &Database, id: &str, status: &str, via: Option<&str>) -> AppResult<()> {
    db.lock()?.execute(
        "UPDATE approvals SET status = ?2, decided_via = ?3, decided_at = ?4 WHERE id = ?1 AND status = 'pending'",
        params![id, status, via, now()],
    )?;
    Ok(())
}

/// A request that is over, for the history.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    id: String,
    agent_id: String,
    agent_name: String,
    project_name: Option<String>,
    title: String,
    detail: String,
    /// `approved`, `rejected`, or `expired` when the agent went on or ended before an answer.
    status: String,
    /// `approvals`, which is the app itself, `island` or `terminal`.
    via: Option<String>,
    created_at: String,
    decided_at: String,
}

pub fn decisions(db: &Database, limit: u32, project_id: Option<&str>, agent_id: Option<&str>) -> AppResult<Vec<Decision>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(
        "SELECT r.id, r.agent_id, a.name, iif(p.for_task, NULL, p.name), ifnull(r.request ->> 'title', r.tool_name), ifnull(r.request ->> 'detail', ''),
                r.status, r.decided_via, r.created_at, r.decided_at
         FROM approvals r JOIN agents a ON a.id = r.agent_id JOIN projects p ON p.id = a.project_id
         WHERE r.status != 'pending' AND (?2 IS NULL OR a.project_id = ?2) AND (?3 IS NULL OR a.id = ?3)
         ORDER BY r.created_at DESC, r.rowid DESC LIMIT ?1",
    )?;
    let decisions = statement.query_map(params![limit, project_id, agent_id], |row| {
        Ok(Decision {
            id: row.get(0)?,
            agent_id: row.get(1)?,
            agent_name: row.get(2)?,
            project_name: row.get(3)?,
            title: row.get(4)?,
            detail: row.get(5)?,
            status: row.get(6)?,
            via: row.get(7)?,
            created_at: row.get(8)?,
            decided_at: row.get(9)?,
        })
    })?;
    Ok(decisions.collect::<Result<_, _>>()?)
}
