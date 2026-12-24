//! Tells the person through macOS when an agent needs them, is done or has failed. The
//! notifications are Swift, in `macos-overlay/Notices.swift`, which leaves out what is on the
//! screen already.

use std::{
    collections::HashSet,
    ffi::{c_char, CStr, CString},
    process::Command,
    sync::{mpsc, Mutex, OnceLock, PoisonError},
    thread,
};

use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Listener, Manager};

use crate::{
    database::{Database, Db},
    error::AppResult,
    events::{announce, ACTIVITY_APPENDED, AGENTS_CHANGED, AGENT_OPENED, SETTINGS_CHANGED},
    settings::{self, Settings},
    show_main_window,
};

// Defined in macos-overlay/Notices.swift. All must be called on the main thread.
extern "C" {
    fn crewisle_notices_start(open: extern "C" fn(*const c_char), access: extern "C" fn(*const c_char));
    fn crewisle_notices_ask();
    fn crewisle_notices_post(json: *const u8, length: usize);
    fn crewisle_notices_withdraw(agent: *const c_char);
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static ACCESS: Mutex<String> = Mutex::new(String::new());

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Notice {
    agent: String,
    title: String,
    project: String,
    text: String,
    is_request: bool,
}

/// Must be called on the main thread.
pub fn start(app: &AppHandle) -> AppResult<()> {
    if APP.set(app.clone()).is_err() {
        return Ok(());
    }
    // SAFETY: this is the main thread, and both functions live as long as the program.
    unsafe { crewisle_notices_start(open, set_access) };

    let mut seen = newest(&app.state::<Db>())?;
    let (wake, woken) = mpsc::channel();
    for event in [ACTIVITY_APPENDED, AGENTS_CHANGED] {
        let wake = wake.clone();
        app.listen_any(event, move |_| {
            let _ = wake.send(());
        });
    }
    let app = app.clone();
    thread::spawn(move || {
        let mut posted = HashSet::new();
        while woken.recv().is_ok() {
            while woken.try_recv().is_ok() {}
            if let Err(error) = update(&app, &mut seen, &mut posted) {
                eprintln!("The notifications could not be updated: {error}");
            }
        }
    });
    Ok(())
}

fn update(app: &AppHandle, seen: &mut i64, posted: &mut HashSet<String>) -> AppResult<()> {
    let db = app.state::<Db>();
    // Work that goes on makes what was said about it before pointless.
    for agent in at_work(&db)?.into_iter().filter(|agent| posted.remove(agent)) {
        let agent = CString::new(agent).unwrap_or_default();
        // SAFETY: on the main thread, and the text is copied before this returns.
        let _ = app.run_on_main_thread(move || unsafe { crewisle_notices_withdraw(agent.as_ptr()) });
    }
    let settings = settings::load(&db)?;
    let (started, notices) = since(&db, seen, &settings)?;
    if started && (settings.notify_needs_you || settings.notify_done || settings.notify_failed) {
        // SAFETY: on the main thread.
        let _ = app.run_on_main_thread(|| unsafe { crewisle_notices_ask() });
    }
    for notice in notices {
        let json = serde_json::to_string(&notice)?;
        posted.insert(notice.agent);
        // SAFETY: on the main thread, and the text is copied before this returns.
        let _ = app.run_on_main_thread(move || unsafe { crewisle_notices_post(json.as_ptr(), json.len()) });
    }
    Ok(())
}

fn newest(db: &Database) -> AppResult<i64> {
    Ok(db.lock()?.query_row("SELECT ifnull(max(id), 0) FROM agent_events", [], |row| row.get(0))?)
}

fn at_work(db: &Database) -> AppResult<Vec<String>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT id FROM agents WHERE status IN ('starting', 'running')")?;
    let agents = statement.query_map([], |row| row.get(0))?;
    Ok(agents.collect::<Result<_, _>>()?)
}

/// Whether an agent was started after event `seen`, and what to tell since then. Of several
/// things about one agent only the last is worth telling.
fn since(db: &Database, seen: &mut i64, settings: &Settings) -> AppResult<(bool, Vec<Notice>)> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(
        "SELECT e.id, e.kind, e.summary, a.id, a.name, p.name
         FROM agent_events e JOIN agents a ON a.id = e.agent_id JOIN projects p ON p.id = a.project_id
         WHERE e.id > ?1 ORDER BY e.id",
    )?;
    let mut rows = statement.query(params![*seen])?;
    let mut started = false;
    let mut notices: Vec<Notice> = Vec::new();
    while let Some(row) = rows.next()? {
        *seen = row.get(0)?;
        let (kind, name): (String, String) = (row.get(1)?, row.get(4)?);
        let (wanted, title, is_request) = match kind.as_str() {
            "agent.started" | "agent.resumed" => {
                started = true;
                continue;
            }
            "approval.requested" => (settings.notify_needs_you, format!("{name} asks for your approval"), true),
            "agent.question" => (settings.notify_needs_you, format!("{name} has a question"), true),
            "agent.completed" => (settings.notify_done, format!("{name} is done"), false),
            "agent.failed" | "agent.error" => (settings.notify_failed, format!("{name} has stopped with an error"), false),
            _ => continue,
        };
        let agent: String = row.get(3)?;
        notices.retain(|notice| notice.agent != agent);
        if wanted {
            let text: String = row.get(2)?;
            let text = text.trim_start_matches("Asked for permission. ").to_owned();
            notices.push(Notice { agent, title, project: row.get(5)?, text, is_request });
        }
    }
    Ok((started, notices))
}

extern "C" fn open(agent: *const c_char) {
    let Some(app) = APP.get() else { return };
    // SAFETY: Swift passes a C string that is valid during this call.
    let agent = unsafe { CStr::from_ptr(agent) }.to_string_lossy().into_owned();
    show_main_window(app);
    announce(app, AGENT_OPENED, agent);
}

extern "C" fn set_access(access: *const c_char) {
    // SAFETY: Swift passes a C string that is valid during this call.
    let access = unsafe { CStr::from_ptr(access) }.to_string_lossy().into_owned();
    let before = std::mem::replace(&mut *ACCESS.lock().unwrap_or_else(PoisonError::into_inner), access.clone());
    if let Some(app) = APP.get().filter(|_| before != access) {
        announce(app, SETTINGS_CHANGED, ());
    }
}

/// `granted`, `denied`, `not_asked`, or `unavailable` outside of an app bundle.
#[tauri::command]
pub fn get_notice_access() -> String {
    ACCESS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[tauri::command(async)]
pub fn open_notice_settings(app: AppHandle) -> AppResult<()> {
    let page = format!("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={}", app.config().identifier);
    Command::new("/usr/bin/open").arg(page).status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{record, NewEvent};

    fn world() -> Database {
        let db = Database::in_memory();
        db.lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('c', 'Work', '/c', '', '');
                 INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'Shop', '/p', '', '');
                 INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at) VALUES
                     ('one', 'Backend', 'p', 'c', 'shared', '', ''), ('two', 'Tests', 'p', 'c', 'shared', '', '');",
            )
            .unwrap();
        db
    }

    fn add(db: &Database, agent: &str, kind: &str, summary: &str) {
        record(db, &NewEvent { kind, summary, agent_id: Some(agent), ..Default::default() }).unwrap();
    }

    #[test]
    fn only_the_last_thing_about_an_agent_is_told_and_only_once() {
        let db = world();
        add(&db, "one", "agent.completed", "Before the app was open");
        let mut seen = newest(&db).unwrap();
        add(&db, "one", "agent.started", "Started");
        add(&db, "one", "tool.finished", "Command: ls");
        add(&db, "one", "agent.question", "Question: Which color?");
        add(&db, "two", "approval.requested", "Asked for permission. Command: rm -rf src");
        add(&db, "one", "agent.completed", "All tests pass");

        let settings = Settings::default();
        let (started, notices) = since(&db, &mut seen, &settings).unwrap();
        assert!(started);
        let told: Vec<_> = notices.iter().map(|it| (it.title.as_str(), it.text.as_str(), it.is_request)).collect();
        assert_eq!(
            told,
            [("Tests asks for your approval", "Command: rm -rf src", true), ("Backend is done", "All tests pass", false)]
        );
        assert_eq!(since(&db, &mut seen, &settings).unwrap(), (false, Vec::new()));
    }

    #[test]
    fn what_is_turned_off_is_not_told() {
        let db = world();
        let mut seen = 0;
        add(&db, "one", "agent.question", "Question: Which color?");
        add(&db, "one", "agent.completed", "Done");
        add(&db, "two", "agent.error", "Overloaded");
        let settings = Settings { notify_done: false, ..Settings::default() };
        let (_, notices) = since(&db, &mut seen, &settings).unwrap();
        assert_eq!(notices.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), ["Tests has stopped with an error"]);
    }
}
