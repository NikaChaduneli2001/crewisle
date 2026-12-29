pub mod git;
pub mod own_folder;
pub mod worktree;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::{
    activity,
    database::{now, Database, Db},
    error::{AppError, AppResult},
    events::{announce, ACCOUNTS_CHANGED, AGENTS_CHANGED, MEMORY_CHANGED, PROJECTS_CHANGED},
    validate,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    id: String,
    name: String,
    path: PathBuf,
    account_ids: Vec<String>,
    agent_count: u32,
    active_agent_count: u32,
    created_at: String,
}

fn list(db: &Database) -> AppResult<Vec<Project>> {
    let connection = db.lock()?;
    let mut accounts: HashMap<String, Vec<String>> = HashMap::new();
    let mut links = connection.prepare(
        "SELECT project_id, account_id FROM project_accounts JOIN accounts a ON a.id = account_id
         ORDER BY a.created_at, a.id",
    )?;
    for link in links.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
        let (project, account): (String, String) = link?;
        accounts.entry(project).or_default().push(account);
    }

    let mut statement = connection.prepare(
        "SELECT p.id, p.name, p.path, p.created_at, count(a.id),
                count(a.id) FILTER (WHERE a.status IN ('starting', 'running', 'waiting_approval', 'waiting_input'))
         FROM projects p LEFT JOIN agents a ON a.project_id = p.id AND a.aside IS NULL
         WHERE NOT p.for_task
         GROUP BY p.id ORDER BY p.name COLLATE NOCASE, p.id",
    )?;
    let projects = statement.query_map([], |row| {
        let id: String = row.get(0)?;
        Ok(Project {
            account_ids: accounts.remove(&id).unwrap_or_default(),
            id,
            name: row.get(1)?,
            path: PathBuf::from(row.get::<_, String>(2)?),
            created_at: row.get(3)?,
            agent_count: row.get(4)?,
            active_agent_count: row.get(5)?,
        })
    })?;
    Ok(projects.collect::<Result<_, _>>()?)
}

fn get(db: &Database, id: &str) -> AppResult<Project> {
    list(db)?.into_iter().find(|project| project.id == id).ok_or_else(gone)
}

fn gone() -> AppError {
    AppError::Invalid("This project no longer exists".into())
}

/// Registers a folder. Nothing is written to it. The default account, if there is one, is
/// assigned so that the project can be used right away. One that was made for a task becomes a
/// project with that task.
fn add(db: &Database, path: &Path) -> AppResult<Project> {
    let path = fs::canonicalize(path)?;
    if !path.is_dir() {
        return Err(AppError::Invalid(format!("{} is not a folder", path.display())));
    }
    let text = path.to_str().ok_or_else(|| AppError::Invalid("This folder's path is not valid text".into()))?;
    let name = path.file_name().map_or(text.into(), |name| name.to_string_lossy());
    let existing: Option<(String, String)> = db
        .lock()?
        .query_row("SELECT id, name FROM projects WHERE path = ?1", [text], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    if let Some((id, name)) = existing {
        if own_folder::make_project(db, &id)? {
            return get(db, &id);
        }
        return Err(AppError::Invalid(format!("This folder is already the project {name}")));
    }
    let id = Uuid::new_v4().to_string();
    {
        let mut connection = db.lock()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, name, text, now()],
        )?;
        transaction.execute(
            "INSERT INTO project_accounts SELECT ?1, id, ?2 FROM accounts WHERE is_default = 1",
            params![id, now()],
        )?;
        transaction.commit()?;
    }
    get(db, &id)
}

fn rename(db: &Database, id: &str, name: &str) -> AppResult<()> {
    let name = validate::name(name)?;
    match db.lock()?.execute("UPDATE projects SET name = ?2, updated_at = ?3 WHERE id = ?1", params![id, name, now()])? {
        0 => Err(gone()),
        _ => Ok(()),
    }
}

/// Replaces the accounts a project may use: all of them, or none if one is unknown.
fn set_accounts(db: &Database, id: &str, account_ids: &[String]) -> AppResult<()> {
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    transaction.execute("DELETE FROM project_accounts WHERE project_id = ?1", [id])?;
    for account_id in account_ids {
        transaction.execute(
            "INSERT OR IGNORE INTO project_accounts (project_id, account_id, created_at) VALUES (?1, ?2, ?3)",
            params![id, account_id, now()],
        )?;
    }
    Ok(transaction.commit()?)
}

/// Forgets a project and what Crewisle recorded about it. Its folder is left alone.
fn remove(db: &Database, id: &str) -> AppResult<Project> {
    let project = get(db, id)?;
    if project.agent_count > 0 {
        // Removing an agent also takes care of its worktree, so that has to come first.
        return Err(AppError::Invalid(format!("{} still has agents. Remove them first.", project.name)));
    }
    db.lock()?.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    Ok(project)
}

#[tauri::command(async)]
pub fn list_projects(db: State<'_, Db>) -> AppResult<Vec<Project>> {
    list(&db)
}

#[tauri::command(async)]
pub fn get_project_git(db: State<'_, Db>, id: String) -> AppResult<git::GitStatus> {
    Ok(git::status(&get(&db, &id)?.path))
}

#[tauri::command(async)]
pub fn add_project(app: AppHandle, db: State<'_, Db>, path: PathBuf) -> AppResult<Project> {
    let project = add(&db, &path)?;
    announce_added(&app, &project)?;
    Ok(project)
}

fn announce_added(app: &AppHandle, project: &Project) -> AppResult<()> {
    // Agents may have worked there already.
    for event in [PROJECTS_CHANGED, ACCOUNTS_CHANGED, AGENTS_CHANGED, MEMORY_CHANGED] {
        announce(app, event, ());
    }
    activity::publish(app, "project.added", &format!("Added project {}", project.name), Some(&project.id))
}

/// Makes a project of the folder that a task without one works in.
#[tauri::command(async)]
pub fn make_project(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    own_folder::make_project(&db, &id)?;
    announce_added(&app, &get(&db, &id)?)
}

#[tauri::command(async)]
pub fn rename_project(app: AppHandle, db: State<'_, Db>, id: String, name: String) -> AppResult<()> {
    rename(&db, &id, &name)?;
    announce(&app, MEMORY_CHANGED, ());
    announce(&app, PROJECTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn set_project_accounts(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    account_ids: Vec<String>,
) -> AppResult<()> {
    set_accounts(&db, &id, &account_ids)?;
    announce(&app, PROJECTS_CHANGED, ());
    announce(&app, ACCOUNTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn remove_project(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    let project = remove(&db, &id)?;
    announce(&app, MEMORY_CHANGED, ());
    announce(&app, PROJECTS_CHANGED, ());
    announce(&app, ACCOUNTS_CHANGED, ());
    activity::publish(&app, "project.removed", &format!("Removed project {}", project.name), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_accounts() -> Database {
        let db = Database::in_memory();
        db.lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO accounts (id, name, config_dir, is_default, created_at, updated_at) VALUES
                     ('a1', 'Work', '/a1', 1, '1', ''), ('a2', 'Personal', '/a2', 0, '2', '');",
            )
            .unwrap();
        db
    }

    #[test]
    fn adds_a_folder_once_under_its_own_name() {
        let db = with_accounts();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Nika's პროექტი");
        fs::create_dir(&folder).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();

        let project = add(&db, &folder).unwrap();
        assert_eq!(project.name, "Nika's პროექტი");
        assert_eq!(project.account_ids, ["a1"]);
        assert!(add(&db, &link).unwrap_err().to_string().contains("already the project"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "adding must not write to the folder");
    }

    #[test]
    fn refuses_what_is_not_a_folder() {
        let db = with_accounts();
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("file"), "").unwrap();
        assert!(add(&db, &dir.path().join("file")).is_err());
        assert!(add(&db, &dir.path().join("missing")).is_err());
        assert!(list(&db).unwrap().is_empty());
    }

    #[test]
    fn accounts_are_replaced_together_or_not_at_all() {
        let db = with_accounts();
        let dir = tempfile::tempdir().unwrap();
        let id = add(&db, dir.path()).unwrap().id;
        set_accounts(&db, &id, &["a2".into(), "a1".into()]).unwrap();
        assert_eq!(get(&db, &id).unwrap().account_ids, ["a1", "a2"]);
        assert!(set_accounts(&db, &id, &["a1".into(), "unknown".into()]).is_err());
        assert_eq!(get(&db, &id).unwrap().account_ids, ["a1", "a2"]);
        set_accounts(&db, &id, &[]).unwrap();
        assert!(get(&db, &id).unwrap().account_ids.is_empty());
    }

    #[test]
    fn removing_a_project_leaves_its_files() {
        let db = with_accounts();
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("code.rs"), "fn main() {}").unwrap();
        let id = add(&db, dir.path()).unwrap().id;
        remove(&db, &id).unwrap();
        assert!(list(&db).unwrap().is_empty());
        assert_eq!(fs::read_to_string(dir.path().join("code.rs")).unwrap(), "fn main() {}");
        assert!(remove(&db, &id).is_err());
    }

    #[test]
    fn a_project_with_agents_stays() {
        let db = with_accounts();
        let dir = tempfile::tempdir().unwrap();
        let id = add(&db, dir.path()).unwrap().id;
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO agents (id, name, project_id, account_id, execution_mode, status, created_at, updated_at)
                 VALUES ('g', 'G', ?1, 'a1', 'shared', 'waiting_input', '', '')",
                [&id],
            )
            .unwrap();
        assert!(remove(&db, &id).unwrap_err().to_string().contains("agents"));
        assert_eq!(get(&db, &id).unwrap().active_agent_count, 1);
    }
}
