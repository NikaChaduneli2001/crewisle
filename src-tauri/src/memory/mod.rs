//! What Crewisle remembers for all agents. It belongs to the app and never to an account:
//! no part of it knows which account an agent uses.

pub mod context;
mod files;
pub mod sessions;
mod store;
pub mod tools;

use std::{fs, path::PathBuf, process::Command, sync::mpsc, thread};

use tauri::{AppHandle, Listener, Manager, State};

pub use store::{clip, Layer, Scope};

use crate::{
    database::Db,
    error::AppResult,
    events::{announce, MEMORY_CHANGED, PROJECTS_CHANGED},
    DataDir,
};
use store::{Draft, Entry, Verdict};

/// Keeps the Markdown files up to date, on a thread of their own.
pub fn start(app: &AppHandle) {
    let (wake, woken) = mpsc::channel();
    // Projects and agents give the files their names.
    for event in [MEMORY_CHANGED, PROJECTS_CHANGED] {
        let wake = wake.clone();
        app.listen_any(event, move |_| {
            let _ = wake.send(());
        });
    }
    let _ = wake.send(());
    let app = app.clone();
    thread::spawn(move || {
        while woken.recv().is_ok() {
            while woken.try_recv().is_ok() {}
            if let Err(error) = files::sync(&app.state::<Db>(), &app.state::<DataDir>().memory()) {
                eprintln!("The memory files could not be written: {error}");
            }
        }
    });
}

#[tauri::command(async)]
pub fn list_memory(db: State<'_, Db>) -> AppResult<Vec<Entry>> {
    store::notes(&db)
}

#[tauri::command(async)]
pub fn list_memory_sessions(db: State<'_, Db>, agent_id: String) -> AppResult<Vec<Entry>> {
    store::sessions(&db, Some(&agent_id))
}

#[tauri::command(async)]
pub fn search_memory(db: State<'_, Db>, text: String) -> AppResult<Vec<Entry>> {
    store::search(&db, None, &text, 100)
}

#[tauri::command(async)]
pub fn add_memory(app: AppHandle, db: State<'_, Db>, draft: Draft) -> AppResult<()> {
    store::add(&db, &draft)?;
    announce(&app, MEMORY_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn edit_memory(app: AppHandle, db: State<'_, Db>, id: String, title: String, content: String) -> AppResult<()> {
    store::edit(&db, &id, &title, &content)?;
    announce(&app, MEMORY_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn judge_memory(app: AppHandle, db: State<'_, Db>, id: String, verdict: Verdict) -> AppResult<()> {
    let result = store::judge(&db, &id, verdict);
    announce(&app, MEMORY_CHANGED, ());
    result
}

#[tauri::command(async)]
pub fn delete_memory(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    store::delete(&db, &id)?;
    announce(&app, MEMORY_CHANGED, ());
    Ok(())
}

/// Forgets one agent's memory, a whole project's, or without either what is known about the
/// person.
#[tauri::command(async)]
pub fn forget_memory(app: AppHandle, db: State<'_, Db>, project_id: Option<String>, agent_id: Option<String>) -> AppResult<()> {
    store::forget(&db, project_id.as_deref(), agent_id.as_deref())?;
    announce(&app, MEMORY_CHANGED, ());
    Ok(())
}

/// What an agent would be told if it began a new conversation now.
#[tauri::command(async)]
pub fn preview_memory(db: State<'_, Db>, project_id: String, agent_id: String) -> AppResult<Option<String>> {
    context::full(&db, &Scope { project_id: &project_id, agent_id: &agent_id, session_id: "", sees_all: false })
}

#[tauri::command(async)]
pub fn export_memory(db: State<'_, Db>, path: PathBuf) -> AppResult<()> {
    Ok(fs::write(path, files::export(&db)?)?)
}

#[tauri::command(async)]
pub fn show_memory_files(db: State<'_, Db>, data_dir: State<'_, DataDir>) -> AppResult<()> {
    files::sync(&db, &data_dir.memory())?;
    Command::new("/usr/bin/open").arg(data_dir.memory()).status()?;
    Ok(())
}

#[cfg(test)]
mod tests;
