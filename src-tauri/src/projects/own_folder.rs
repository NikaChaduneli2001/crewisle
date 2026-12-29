//! A folder of its own for a task that belongs to no project. It is kept as a project that is not
//! listed, so that everything that goes by the project of an agent works there too.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::{
    database::{now, Database},
    error::{AppError, AppResult},
    validate,
};

/// Makes a new folder in `root`, called what the agent is called, and returns the id it goes by. If
/// there is one with that name already, it gets a number.
pub fn make(db: &Database, root: &Path, name: &str) -> AppResult<String> {
    fs::create_dir_all(root)?;
    let root = fs::canonicalize(root)?;
    let wanted = validate::file_name(name);
    let mut count = 1;
    loop {
        let name = if count == 1 { wanted.clone() } else { format!("{wanted} {count}") };
        count += 1;
        let path = root.join(&name);
        match fs::create_dir(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            result => result?,
        }
        match insert(db, &name, &path) {
            Ok(Some(id)) => return Ok(id),
            // Another agent has it, though someone deleted it meanwhile.
            Ok(None) => drop(fs::remove_dir(&path)),
            Err(error) => {
                let _ = fs::remove_dir(&path);
                return Err(error);
            }
        }
    }
}

fn insert(db: &Database, name: &str, path: &Path) -> AppResult<Option<String>> {
    let text = path.to_str().ok_or_else(|| AppError::Invalid("This folder's path is not valid text".into()))?;
    let id = Uuid::new_v4().to_string();
    let added = db.lock()?.execute(
        "INSERT INTO projects (id, name, path, for_task, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?4)
         ON CONFLICT (path) DO NOTHING",
        params![id, name, text, now()],
    )?;
    Ok((added > 0).then_some(id))
}

/// Makes a project of it, for the accounts that work there already and the default one. Returns
/// whether it was none before.
pub fn make_project(db: &Database, id: &str) -> AppResult<bool> {
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    let sql = "UPDATE projects SET for_task = 0, updated_at = ?2 WHERE id = ?1 AND for_task = 1";
    let is_new = transaction.execute(sql, params![id, now()])? > 0;
    if is_new {
        transaction.execute(
            "INSERT OR IGNORE INTO project_accounts (project_id, account_id, created_at)
             SELECT ?1, id, ?2 FROM accounts
             WHERE is_default = 1 OR id IN (SELECT account_id FROM agents WHERE project_id = ?1)",
            params![id, now()],
        )?;
    }
    transaction.commit()?;
    Ok(is_new)
}

/// Forgets it once no agent works there any more. The folder stays with all that is in it, and only
/// goes if that is nothing. A project is left as it is.
pub fn leave(db: &Database, id: &str) -> AppResult<()> {
    let path: Option<String> = db
        .lock()?
        .query_row(
            "DELETE FROM projects WHERE id = ?1 AND for_task = 1 AND NOT EXISTS (SELECT 1 FROM agents WHERE project_id = ?1)
             RETURNING path",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(path) = path.map(PathBuf::from) {
        let _ = fs::remove_dir(path); // It refuses a folder that has something in it.
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path_of(db: &Database, id: &str) -> PathBuf {
        let path: String =
            db.lock().unwrap().query_row("SELECT path FROM projects WHERE id = ?1", [id], |row| row.get(0)).unwrap();
        path.into()
    }

    #[test]
    fn each_task_gets_a_folder_that_no_other_has() {
        let (db, dir) = (Database::in_memory(), tempfile::tempdir().unwrap());
        let root = dir.path().join("Crewisle");
        let made = |name: &str| path_of(&db, &make(&db, &root, name).unwrap());
        let first = made("Espresso machines");
        assert_eq!(first, fs::canonicalize(&root).unwrap().join("Espresso machines"));
        assert!(first.is_dir());
        assert!(made("Espresso machines").ends_with("Espresso machines 2"));
        fs::write(root.join("Taken"), "a file").unwrap();
        assert!(made("Taken").ends_with("Taken 2"));
        assert!(made("../a/b: ქართული").ends_with("-a-b- ქართული"), "it can't lead anywhere else");
        assert!(made("ა".repeat(80).as_str()).is_dir(), "file systems allow fewer letters than a name can have");

        fs::remove_dir(&first).unwrap();
        assert!(made("Espresso machines").ends_with("Espresso machines 3"), "its task still goes by that path");
        assert!(!first.exists());
    }

    #[test]
    fn what_was_made_there_is_never_deleted() {
        let (db, dir) = (Database::in_memory(), tempfile::tempdir().unwrap());
        let (empty, full) = (make(&db, dir.path(), "Empty").unwrap(), make(&db, dir.path(), "Full").unwrap());
        let (empty_path, full_path) = (path_of(&db, &empty), path_of(&db, &full));
        fs::write(full_path.join("plan.md"), "# Plan").unwrap();
        leave(&db, &empty).unwrap();
        leave(&db, &full).unwrap();
        assert!(!empty_path.exists());
        assert_eq!(fs::read_to_string(full_path.join("plan.md")).unwrap(), "# Plan");
        let left: u32 = db.lock().unwrap().query_row("SELECT count(*) FROM projects", [], |row| row.get(0)).unwrap();
        assert_eq!(left, 0);
    }
}
