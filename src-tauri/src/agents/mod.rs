mod attachments;
#[cfg(test)]
mod codex_tests;
mod command;
mod conversation;
#[cfg(test)]
mod live_tests;
mod overview;
mod permissions;
pub mod process_info;
mod progress;
mod repeats;
mod runtime;
mod store;
pub mod team;
mod transcript;

use std::path::PathBuf;

use rusqlite::OptionalExtension;
use serde::Deserialize;
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, State,
};
use uuid::Uuid;

pub use command::own_setting;
pub use runtime::{Approval, Reply, Runtime, Session, Via, Wait};
pub use store::{Agent, Status};

use crate::{
    accounts,
    cli::{Cli, Provider},
    database::{Database, Db},
    error::{AppError, AppResult},
    events::{announce, ACCOUNTS_CHANGED, AGENTS_CHANGED, MEMORY_CHANGED, PROJECTS_CHANGED},
    projects::{own_folder, worktree},
    settings::{self, Effort, ExecutionMode},
    shell::Shells,
    terminal::Size,
    validate, DataDir,
};
use attachments::Attachment;
use command::Task;
use runtime::Start;
use store::{Decision, NewAgent};

const MAX_DECISIONS: u32 = 500;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    name: String,
    /// Without one it gets a folder of its own.
    #[serde(default)]
    project_id: Option<String>,
    account_id: String,
    execution_mode: ExecutionMode,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<Effort>,
}

/// Registers an agent and makes what it works in: its checkout in worktree mode, and without a
/// project a folder. Nothing is started.
fn create(db: &Database, data_dir: &DataDir, draft: &Draft) -> AppResult<Agent> {
    let name = validate::name(&draft.name)?;
    validate::model(draft.model.as_deref())?;
    match &draft.project_id {
        Some(project_id) => {
            validate::effort(assigned(db, project_id, &draft.account_id)?, draft.effort)?;
            create_in(db, data_dir, draft, name, project_id)
        }
        None if draft.execution_mode == ExecutionMode::Worktree => {
            Err(AppError::Invalid("A worktree needs a project".into()))
        }
        None => {
            let sql = "SELECT provider FROM accounts WHERE id = ?1";
            let provider: Option<String> =
                db.lock()?.query_row(sql, [&draft.account_id], |row| row.get(0)).optional()?;
            let provider = provider.ok_or_else(|| AppError::Invalid("This account no longer exists".into()))?;
            validate::effort(Provider::parse(&provider), draft.effort)?;
            let place = own_folder::make(db, &data_dir.tasks(), name)?;
            create_in(db, data_dir, draft, name, &place).inspect_err(|_| drop(own_folder::leave(db, &place)))
        }
    }
}

/// The provider of an account that may be used in a project.
fn assigned(db: &Database, project_id: &str, account_id: &str) -> AppResult<Provider> {
    let sql = "SELECT (SELECT c.provider FROM project_accounts a JOIN accounts c ON c.id = a.account_id
                       WHERE a.project_id = p.id AND a.account_id = ?2)
               FROM projects p WHERE id = ?1";
    let found: Option<Option<String>> =
        db.lock()?.query_row(sql, [project_id, account_id], |row| row.get(0)).optional()?;
    let provider = found.ok_or_else(|| AppError::Invalid("This project no longer exists".into()))?;
    let provider = provider.ok_or_else(|| AppError::Invalid("This account is not assigned to the project".into()))?;
    Ok(Provider::parse(&provider))
}

fn create_in(db: &Database, data_dir: &DataDir, draft: &Draft, name: &str, project_id: &str) -> AppResult<Agent> {
    let path: String =
        db.lock()?.query_row("SELECT path FROM projects WHERE id = ?1", [project_id], |row| row.get(0))?;
    let id = Uuid::new_v4().to_string();
    let project_path = PathBuf::from(path);
    let root = data_dir.worktrees().join(&id);
    let root_text = root.to_string_lossy();
    let branch = worktree::branch_name(name, &id);
    let isolated = draft.execution_mode == ExecutionMode::Worktree;
    if isolated {
        worktree::create(&project_path, &root, &branch)?;
    }
    let inserted = store::insert(
        db,
        &NewAgent {
            id: &id,
            name,
            project_id,
            account_id: &draft.account_id,
            execution_mode: draft.execution_mode.as_str(),
            model: draft.model.as_deref(),
            effort: draft.effort,
            worktree: isolated.then_some((&*root_text, &*branch)),
            lead: None,
        },
    );
    if inserted.is_err() && isolated {
        let _ = worktree::remove(&project_path, &root);
    }
    inserted?;
    store::get(db, &id)
}

/// Starts an agent. One whose account is signed out would only fail in its terminal.
fn start(db: &Database, runtime: &Runtime, id: &str, fresh: bool, task: Option<Task>) -> AppResult<()> {
    let agent = store::get(db, id)?;
    let cli = Cli::locate(db, agent.provider)?;
    accounts::require_sign_in(db, &cli, &agent.account_id)?;
    let permissions = settings::load(db)?.permissions;
    runtime.start(&cli, &agent, Start { fresh, permissions, task })
}

/// Starts an agent with a conversation that has nothing in it yet. What goes on in the present one
/// ends first, also for those that it brought in, and they stay with it. The tool still has that
/// one, for `/resume`.
fn start_anew(db: &Database, runtime: &Runtime, id: &str) -> AppResult<()> {
    let left = store::get(db, id)?.conversation;
    runtime.stop(id)?;
    runtime.stop_helpers(id)?;
    start(db, runtime, id, true, None)?;
    runtime.leave_team(id, left.as_deref())
}

/// Gives an agent a new task, along with `files` that were attached, starting it if it is not
/// running. If that fails the files wait on, to be sent again.
fn assign(db: &Database, runtime: &Runtime, id: &str, task: &str, files: &[String]) -> AppResult<()> {
    let task = task.trim();
    if task.is_empty() {
        return Err(AppError::Invalid("A task can't be empty".into()));
    }
    let given = runtime.attachments().give(files, id, &runtime::folder(&store::get(db, id)?)?)?;
    if runtime.is_connected(id) {
        // It becomes the agent's task once the tool reports that it arrived.
        runtime.instruct(id, task, &given)?;
    } else {
        start(db, runtime, id, false, Some(Task { instruction: task, files: &given }))?;
        store::set_task(db, id, task)?;
    }
    runtime.attachments().release(files);
    Ok(())
}

/// Stops an agent and forgets it, along with those it brought in. Its worktree goes only if
/// everything in it is committed; `keep_files` leaves the worktree where it is instead. One that
/// was brought in works in the worktree of its lead, so that stays. So does a folder of its own with
/// what is in it.
fn remove(db: &Database, runtime: &Runtime, id: &str, keep_files: bool) -> AppResult<()> {
    let agent = store::get(db, id)?;
    runtime.stop(id)?;
    let mut leaving: Vec<_> = team::members(db, id)?.into_iter().map(|agent| agent.id).collect();
    for helper in &leaving[1..] {
        runtime.stop(helper)?;
    }
    leaving.extend(team::aside(db, id)?);
    if let (Some(root), None, false) = (&agent.worktree_path, &agent.lead_id, keep_files) {
        worktree::remove(&agent.project_path, root)?;
    }
    // The lead last, since the others go by it.
    leaving.reverse();
    for id in leaving {
        store::delete(db, &id)?;
        runtime.forget(&id);
    }
    own_folder::leave(db, &agent.project_id)
}

pub fn list(db: &Database, runtime: &Runtime) -> AppResult<Vec<Agent>> {
    let mut agents = store::list(db)?;
    let mut waiting = runtime.waiting();
    for agent in &mut agents {
        let started_with = runtime.started_with(&agent.id);
        agent.connected = started_with.is_some();
        agent.choice_waits = started_with.is_some_and(|(model, effort)| model != agent.model || effort != agent.effort);
        agent.retrying = runtime.is_retrying(&agent.id);
        (agent.steps, agent.writing) = runtime.progress(&agent.id);
        if let Some(wait) = waiting.remove(&agent.id) {
            (agent.question, agent.waiting_since) = (wait.question, Some(wait.since));
        }
    }
    Ok(agents)
}

/// An agent, and the folder it works in.
pub fn place(db: &Database, id: &str) -> AppResult<(Agent, PathBuf)> {
    let agent = store::get(db, id)?;
    let folder = runtime::folder(&agent)?;
    if !folder.is_dir() {
        return Err(AppError::Invalid(format!("{} was not found", folder.display())));
    }
    Ok((agent, folder))
}

fn announce_all(app: &AppHandle) {
    for event in [AGENTS_CHANGED, PROJECTS_CHANGED, ACCOUNTS_CHANGED] {
        announce(app, event, ());
    }
}

#[tauri::command(async)]
pub fn list_agents(db: State<'_, Db>, runtime: State<'_, Runtime>) -> AppResult<Vec<Agent>> {
    list(&db, &runtime)
}

#[tauri::command(async)]
pub fn create_agent(app: AppHandle, db: State<'_, Db>, data_dir: State<'_, DataDir>, draft: Draft) -> AppResult<Agent> {
    let agent = create(&db, &data_dir, &draft)?;
    announce_all(&app);
    Ok(agent)
}

#[tauri::command(async)]
pub fn start_agent(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, fresh: bool) -> AppResult<()> {
    if fresh {
        start_anew(&db, &runtime, &id)
    } else {
        start(&db, &runtime, &id, false, None)
    }
}

#[tauri::command(async)]
pub fn stop_agent(runtime: State<'_, Runtime>, id: String) -> AppResult<()> {
    runtime.stop(&id)
}

#[tauri::command(async)]
pub fn restart_agent(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String) -> AppResult<()> {
    runtime.pause(&id)?;
    start(&db, &runtime, &id, false, None)
}

#[tauri::command(async)]
pub fn assign_task(
    app: AppHandle,
    db: State<'_, Db>,
    runtime: State<'_, Runtime>,
    id: String,
    task: String,
    files: Vec<String>,
) -> AppResult<()> {
    assign(&db, &runtime, &id, &task, &files)?;
    announce(&app, AGENTS_CHANGED, ());
    Ok(())
}

/// Takes files to go with the next task. Nothing is taken if one of them can't be.
#[tauri::command(async)]
pub fn attach_files(runtime: State<'_, Runtime>, paths: Vec<PathBuf>) -> AppResult<Vec<Attachment>> {
    let mut taken = Vec::new();
    for path in paths {
        match runtime.attachments().hold(&path) {
            Ok(file) => taken.push(file),
            Err(error) => {
                runtime.attachments().release(&taken.iter().map(Attachment::id).collect::<Vec<_>>());
                return Err(error);
            }
        }
    }
    Ok(taken)
}

/// The same for something pasted, whose content comes in Base64.
#[tauri::command(async)]
pub fn attach_pasted(runtime: State<'_, Runtime>, name: String, data: String) -> AppResult<Attachment> {
    runtime.attachments().hold_pasted(&name, &data)
}

#[tauri::command(async)]
pub fn release_files(runtime: State<'_, Runtime>, ids: Vec<String>) {
    runtime.attachments().release(&ids);
}

/// Puts attached files into the prompt of a running agent, for the person to write on.
#[tauri::command(async)]
pub fn type_files(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, files: Vec<String>) -> AppResult<()> {
    let given = runtime.attachments().give(&files, &id, &runtime::folder(&store::get(&db, &id)?)?);
    runtime.attachments().release(&files);
    runtime.type_files(&id, &given?)
}

#[tauri::command(async)]
pub fn rename_agent(app: AppHandle, db: State<'_, Db>, id: String, name: String) -> AppResult<()> {
    store::rename(&db, &id, validate::name(&name)?)?;
    announce(&app, AGENTS_CHANGED, ());
    announce(&app, MEMORY_CHANGED, ());
    Ok(())
}

/// Chooses the model an agent is started with from now on. A running one keeps its own until
/// it is restarted, because doing that unasked could cut off its work.
#[tauri::command(async)]
pub fn set_agent_model(app: AppHandle, db: State<'_, Db>, id: String, model: Option<String>) -> AppResult<()> {
    validate::model(model.as_deref())?;
    store::set_model(&db, &id, model.as_deref())?;
    announce(&app, AGENTS_CHANGED, ());
    Ok(())
}

/// The same for how hard it thinks.
#[tauri::command(async)]
pub fn set_agent_effort(app: AppHandle, db: State<'_, Db>, id: String, effort: Option<Effort>) -> AppResult<()> {
    validate::effort(store::get(&db, &id)?.provider, effort)?;
    store::set_effort(&db, &id, effort)?;
    announce(&app, AGENTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn remove_agent(
    app: AppHandle,
    db: State<'_, Db>,
    runtime: State<'_, Runtime>,
    shells: State<'_, Shells>,
    id: String,
    keep_files: bool,
) -> AppResult<()> {
    let result = remove(&db, &runtime, &id, keep_files);
    if result.is_ok() {
        shells.close(&id);
    }
    announce_all(&app);
    announce(&app, MEMORY_CHANGED, ());
    result
}

#[tauri::command(async)]
pub fn list_approvals(runtime: State<'_, Runtime>) -> Vec<Approval> {
    runtime.approvals()
}

/// The requests that are over, newest first.
#[tauri::command(async)]
pub fn list_decisions(
    db: State<'_, Db>,
    limit: u32,
    project_id: Option<String>,
    agent_id: Option<String>,
) -> AppResult<Vec<Decision>> {
    store::decisions(&db, limit.min(MAX_DECISIONS), project_id.as_deref(), agent_id.as_deref())
}

#[tauri::command(async)]
pub fn decide_approval(runtime: State<'_, Runtime>, id: String, approve: bool) -> AppResult<()> {
    runtime.decide(&id, approve, Via::App)
}

/// Shows an agent's terminal in a view. The view ends by detaching, which never affects the
/// process. Returns whether there is a terminal to show.
#[tauri::command(async)]
pub fn attach_terminal(runtime: State<'_, Runtime>, id: String, output: Channel<InvokeResponseBody>) -> bool {
    let Some(terminal) = runtime.terminal(&id) else { return false };
    terminal.attach(output.id(), move |bytes| output.send(InvokeResponseBody::Raw(bytes.to_vec())).is_ok());
    true
}

#[tauri::command(async)]
pub fn detach_terminal(runtime: State<'_, Runtime>, id: String, view: u32) {
    if let Some(terminal) = runtime.terminal(&id) {
        terminal.detach(view);
    }
}

#[tauri::command(async)]
pub fn write_terminal(runtime: State<'_, Runtime>, id: String, keys: String) -> AppResult<()> {
    runtime.type_keys(&id, &keys)
}

#[tauri::command(async)]
pub fn resize_terminal(runtime: State<'_, Runtime>, id: String, cols: u16, rows: u16) -> AppResult<()> {
    runtime.resize_terminal(&id, Size { cols, rows })
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, thread, time::Duration};

    use serde_json::json;

    use super::*;
    use crate::{projects::git, settings::Permissions};

    struct World {
        db: Db,
        data_dir: DataDir,
        runtime: Runtime,
        project: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a.txt"), "original").unwrap();
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        git::run(&project, &["init", "-b", "main"]).unwrap();
        git::run(&project, &["add", "."]).unwrap();
        git::run(&project, &[&identity[..], &["commit", "-m", "first"]].concat()).unwrap();

        let db = Db::new(Database::in_memory());
        db.lock()
            .unwrap()
            .execute_batch(&format!(
                "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES
                     ('a1', 'Work', '/a1', '', ''), ('a2', 'Other', '/a2', '', '');
                 INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p1', 'P', '{}', '', '');
                 INSERT INTO project_accounts VALUES ('p1', 'a1', '');",
                project.display()
            ))
            .unwrap();
        let runtime = Runtime::new(db.clone(), dir.path().join("attachments"), dir.path().join("snapshots"), |_| {});
        World { db, data_dir: DataDir(dir.path().join("data")), runtime, project, _dir: dir }
    }

    fn draft(account_id: &str, execution_mode: ExecutionMode) -> Draft {
        let (name, project_id, account_id) = ("Fix login".into(), Some("p1".into()), account_id.into());
        Draft { name, project_id, account_id, execution_mode, model: None, effort: None }
    }

    #[test]
    fn a_worktree_with_unsaved_work_survives_removal() {
        let w = world();
        let agent = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Worktree)).unwrap();
        let root = agent.worktree_path.unwrap();
        assert!(agent.branch.unwrap().starts_with("crewisle/fix-login-"));
        fs::write(root.join("a.txt"), "changed").unwrap();
        assert_eq!(fs::read_to_string(w.project.join("a.txt")).unwrap(), "original");

        assert!(remove(&w.db, &w.runtime, &agent.id, false).is_err());
        assert_eq!(store::list(&w.db).unwrap().len(), 1, "a refused removal keeps the agent");
        remove(&w.db, &w.runtime, &agent.id, true).unwrap();
        assert!(store::list(&w.db).unwrap().is_empty());
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "changed");
    }

    #[test]
    fn a_shared_agent_makes_nothing() {
        let w = world();
        let agent = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Shared)).unwrap();
        assert_eq!((agent.worktree_path, agent.branch, agent.status), (None, None, store::Status::Idle));
        remove(&w.db, &w.runtime, &agent.id, false).unwrap();
        assert!(w.project.join("a.txt").exists());
        assert!(!w.data_dir.worktrees().exists());
    }

    #[test]
    fn only_assigned_accounts_can_be_used() {
        let w = world();
        assert!(create(&w.db, &w.data_dir, &draft("a2", ExecutionMode::Worktree)).is_err());
        assert!(!w.data_dir.worktrees().exists());
    }

    #[test]
    fn a_task_without_a_project_has_a_folder_of_its_own() {
        let w = world();
        let without = |mode| Draft { project_id: None, ..draft("a2", mode) };
        assert!(create(&w.db, &w.data_dir, &without(ExecutionMode::Worktree)).is_err());
        assert!(create(&w.db, &w.data_dir, &Draft { project_id: None, ..draft("gone", ExecutionMode::Shared) }).is_err());
        assert!(!w.data_dir.tasks().exists(), "a refused one leaves nothing");

        let agent = create(&w.db, &w.data_dir, &without(ExecutionMode::Shared)).unwrap();
        let folder = runtime::folder(&agent).unwrap();
        assert_eq!(folder, fs::canonicalize(w.data_dir.tasks()).unwrap().join("Fix login"));
        assert_eq!((agent.project_name, agent.own_folder), (None, Some(folder.display().to_string())));
        let listed = || -> Vec<String> {
            let connection = w.db.lock().unwrap();
            let mut statement = connection.prepare("SELECT name FROM projects WHERE NOT for_task ORDER BY name").unwrap();
            let names = statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
            names
        };
        assert_eq!(listed(), ["P"]);

        // It becomes a project where it is, for those who work there.
        assert!(own_folder::make_project(&w.db, &agent.project_id).unwrap());
        assert!(!own_folder::make_project(&w.db, &agent.project_id).unwrap());
        assert_eq!(listed(), ["Fix login", "P"]);
        let kept = store::get(&w.db, &agent.id).unwrap();
        assert_eq!((kept.project_name.as_deref(), &kept.own_folder), (Some("Fix login"), &None));
        create(&w.db, &w.data_dir, &Draft { project_id: Some(agent.project_id), ..draft("a2", ExecutionMode::Shared) }).unwrap();
        remove(&w.db, &w.runtime, &agent.id, false).unwrap();
        assert_eq!(listed(), ["Fix login", "P"], "a project stays without its agents");

        let other = create(&w.db, &w.data_dir, &without(ExecutionMode::Shared)).unwrap();
        let folder = runtime::folder(&other).unwrap();
        fs::write(folder.join("Plan.md"), "# Plan").unwrap();
        remove(&w.db, &w.runtime, &other.id, false).unwrap();
        assert!(folder.join("Plan.md").exists());
        assert_eq!(listed().len(), 2);
    }

    #[test]
    fn an_agent_with_its_own_folder_is_told_so_and_asks_before_it_leaves_it() {
        let w = world();
        has_tool(&w);
        settings::update(&w.db, json!({ "permissions": "destructive" }).as_object().unwrap().clone()).unwrap();
        let id = create(&w.db, &w.data_dir, &Draft { project_id: None, ..draft("a1", ExecutionMode::Shared) }).unwrap().id;
        start(&w.db, &w.runtime, &id, true, None).unwrap();
        let session = w.runtime.session(&id).unwrap();
        let begins = |source: &str| {
            match w.runtime.report(&session, &json!({ "hook_event_name": "SessionStart", "session_id": "c", "source": source })) {
                Reply::Context(text) => text,
                _ => String::new(),
            }
        };
        assert!(begins("startup").starts_with("# Your folder"));
        assert_eq!(begins("resume"), "");
        let asks = |tool: &str, input: serde_json::Value| {
            let call = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input, "cwd": session.cwd });
            matches!(w.runtime.report(&session, &call), Reply::Ask(_))
        };
        let write = |path: &str| asks("Write", json!({ "file_path": path, "content": "x" }));
        assert!(!write("Plan.md") && !write(&format!("{}/a/Plan.md", session.cwd)) && !write("/a1/plans/x.md"));
        assert!(write("/Users/Shared/Plan.md") && write("/a1/settings.json"));
        assert!(asks("Bash", json!({ "command": "echo a >> /etc/hosts" })));
        assert!(!asks("Bash", json!({ "command": "echo a >> notes.md && cat /etc/hosts" })));
        assert!(!asks("Read", json!({ "file_path": "/etc/hosts" })));

        let elsewhere = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Shared)).unwrap().id;
        start(&w.db, &w.runtime, &elsewhere, true, None).unwrap();
        let session = w.runtime.session(&elsewhere).unwrap();
        let call = json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": "/Users/Shared/a" } });
        assert!(matches!(w.runtime.report(&session, &call), Reply::Received), "in a project it stays as it was");
        w.runtime.stop_all();
    }

    /// Puts something in the place of Claude Code that does nothing by itself.
    fn has_tool(w: &World) {
        let tool = w.project.with_file_name("claude");
        fs::write(&tool, "#!/bin/sh\nexec sleep 30\n").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        settings::update(&w.db, json!({ "claudePath": tool }).as_object().unwrap().clone()).unwrap();
        w.db.lock().unwrap().execute("UPDATE accounts SET auth_status = 'signed_in'", []).unwrap();
        w.runtime.listen().unwrap();
    }

    #[test]
    fn a_new_conversation_is_gone_on_with_only_once_something_is_in_it() {
        let w = world();
        let id = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Shared)).unwrap().id;
        has_tool(&w);
        let report = |event: &str, conversation: &str, source: &str| {
            let payload = json!({ "hook_event_name": event, "prompt": "Fix it", "session_id": conversation, "source": source });
            w.runtime.report(&w.runtime.session(&id).unwrap(), &payload);
        };
        let now = || {
            let agent = store::get(&w.db, &id).unwrap();
            assert_eq!(agent.can_resume, agent.conversation.is_some());
            (agent.conversation, agent.task)
        };
        let said = |conversation: &str| (Some(conversation.to_owned()), Some("Fix it".to_owned()));
        let resume = || {
            w.runtime.stop(&id).unwrap();
            start(&w.db, &w.runtime, &id, false, None).unwrap();
        };
        // What came later is told by the millisecond, and nothing here takes as long as that.
        let anew = || {
            thread::sleep(Duration::from_millis(3));
            start_anew(&w.db, &w.runtime, &id).unwrap();
        };

        start_anew(&w.db, &w.runtime, &id).unwrap();
        report("SessionStart", "one", "startup");
        assert_eq!(now(), (None, None), "the tool keeps no empty one");
        report("UserPromptSubmit", "one", "");
        assert_eq!(now(), said("one"));
        resume();
        assert_eq!(now(), said("one"), "nothing has to be reported for that");
        report("SessionStart", "one", "resume");
        assert_eq!(now(), said("one"));

        anew();
        assert!(w.runtime.is_connected(&id), "it runs already, which is no reason not to");
        assert_eq!(now(), (None, None), "the last task was another conversation's");
        report("SessionStart", "two", "startup");
        resume();
        assert_eq!(now(), (None, None), "it is still a new one that was wanted");
        report("SessionStart", "one", "resume");
        assert_eq!(now().0.as_deref(), Some("one"), "the person went back to it in the terminal");

        anew();
        report("UserPromptSubmit", "three", "");
        report("SessionStart", "three", "startup");
        assert_eq!(now(), said("three"), "that it began can be told late");
        report("SessionStart", "four", "clear");
        assert_eq!(now().0, None);
    }

    #[test]
    fn a_task_is_compared_with_how_its_folder_was() {
        let w = world();
        let agent = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Shared)).unwrap();
        has_tool(&w);
        let cli = Cli::locate(&w.db, Provider::Claude).unwrap();
        w.runtime.start(&cli, &agent, Start { fresh: true, permissions: Permissions::Ask, task: None }).unwrap();

        let session = w.runtime.session(&agent.id).unwrap();
        let report = |event: &str, prompt: &str| {
            w.runtime.report(&session, &json!({ "hook_event_name": event, "prompt": prompt, "session_id": "c" }));
        };
        let base = || w.runtime.snapshots().base(&agent.id);
        assert_eq!(base(), None);
        report("UserPromptSubmit", "Fix it");
        let first = base().expect("the start of a task is remembered before the agent goes on");
        fs::write(w.project.join("a.txt"), "changed").unwrap();
        report("UserPromptSubmit", "And that too");
        assert_eq!(base().as_ref(), Some(&first), "it is still at the same task");
        report("PostToolUse", "");
        report("Stop", "");
        report("UserPromptSubmit", "Something else");
        assert!(base().is_some_and(|second| second != first));

        remove(&w.db, &w.runtime, &agent.id, false).unwrap();
        assert_eq!(base(), None);
    }

    #[test]
    fn a_run_that_was_cut_off_is_settled_and_not_restarted() {
        let w = world();
        let agent = create(&w.db, &w.data_dir, &draft("a1", ExecutionMode::Shared)).unwrap();
        let mut leftover = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let start = process_info::started_at(leftover.id());
        store::start_session(&w.db, "s1", &agent, true, leftover.id(), start.as_deref()).unwrap();
        store::set_status(&w.db, &agent.id, store::Status::WaitingApproval, None).unwrap();
        store::insert_approval(&w.db, "r1", &agent.id, "s1", "Bash", &serde_json::json!({})).unwrap();

        w.runtime.recover().unwrap();
        assert!(!leftover.wait().unwrap().success(), "a process nobody can reach is ended");
        let agent = &list(&w.db, &w.runtime).unwrap()[0];
        assert_eq!((agent.status, agent.connected), (store::Status::Stopped, false));
        assert!(store::open_sessions(&w.db).unwrap().is_empty());
        let settled: String =
            w.db.lock().unwrap().query_row("SELECT status FROM approvals", [], |row| row.get(0)).unwrap();
        assert_eq!(settled, "expired");
    }
}
