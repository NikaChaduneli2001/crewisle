//! Tells the person through macOS when an agent needs them, is done or has failed, and once more
//! when it has waited for them for a while. The notifications are Swift, in
//! `macos-overlay/Notices.swift`, which leaves out what is on the screen already.

use std::{
    collections::{HashMap, HashSet},
    ffi::{c_char, CStr, CString},
    process::Command,
    sync::{
        mpsc::{self, RecvTimeoutError},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Listener, Manager};

use crate::{
    agents::{self, Agent, Runtime, Wait},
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

const REMIND_AFTER: TimeDelta = TimeDelta::minutes(5);
/// How often to look while an agent waits. A Mac that sleeps does not count one long wait.
const LOOK_AGAIN: Duration = Duration::from_secs(15);

static APP: OnceLock<AppHandle> = OnceLock::new();
static ACCESS: Mutex<String> = Mutex::new(String::new());

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Notice {
    agent: String,
    title: String,
    project: String,
    text: String,
    /// The agent waits for an answer.
    is_request: bool,
    /// And has done so for a while.
    is_reminder: bool,
}

/// What was told already.
struct Told {
    /// The latest event.
    seen: i64,
    /// Agents with a notification that can still be on the screen, and whether it asks something.
    posted: HashMap<String, bool>,
    /// The agents that the person was reminded of, and since when each has waited.
    reminded: HashSet<(String, String)>,
}

/// Must be called on the main thread.
pub fn start(app: &AppHandle) -> AppResult<()> {
    if APP.set(app.clone()).is_err() {
        return Ok(());
    }
    // SAFETY: this is the main thread, and both functions live as long as the program.
    unsafe { crewisle_notices_start(open, set_access) };

    let mut told = Told { seen: newest(&app.state::<Db>())?, posted: HashMap::new(), reminded: HashSet::new() };
    let (wake, woken) = mpsc::channel();
    for event in [ACTIVITY_APPENDED, AGENTS_CHANGED] {
        let wake = wake.clone();
        app.listen_any(event, move |_| {
            let _ = wake.send(());
        });
    }
    let app = app.clone();
    thread::spawn(move || {
        let mut is_waiting = false;
        loop {
            let limit = if is_waiting { LOOK_AGAIN } else { Duration::MAX };
            if woken.recv_timeout(limit) == Err(RecvTimeoutError::Disconnected) {
                break;
            }
            while woken.try_recv().is_ok() {}
            let waiting = app.state::<Runtime>().waiting();
            is_waiting = !waiting.is_empty();
            if let Err(error) = update(&app, &mut told, &waiting) {
                eprintln!("The notifications could not be updated: {error}");
            }
        }
    });
    Ok(())
}

fn update(app: &AppHandle, told: &mut Told, waiting: &HashMap<String, Wait>) -> AppResult<()> {
    let db = app.state::<Db>();
    // Work that goes on makes what was said about it before pointless, and so does an answer.
    let working = at_work(&db)?;
    let is_over = |agent: &str, is_request: bool| working.contains(agent) || (is_request && !waiting.contains_key(agent));
    for (agent, _) in told.posted.extract_if(|agent, is_request| is_over(agent, *is_request)) {
        let agent = CString::new(agent).unwrap_or_default();
        // SAFETY: on the main thread, and the text is copied before this returns.
        let _ = app.run_on_main_thread(move || unsafe { crewisle_notices_withdraw(agent.as_ptr()) });
    }
    let settings = settings::load(&db)?;
    let (started, mut notices) = since(&db, &mut told.seen, &settings, waiting)?;
    if started && (settings.notify_needs_you || settings.notify_done || settings.notify_failed) {
        // SAFETY: on the main thread.
        let _ = app.run_on_main_thread(|| unsafe { crewisle_notices_ask() });
    }
    let late = if settings.notify_needs_you { overdue(waiting, &mut told.reminded, Utc::now()) } else { Vec::new() };
    if !late.is_empty() {
        let agents = agents::list(&db, &app.state::<Runtime>())?;
        notices.extend(agents.into_iter().filter(|agent| late.contains(&agent.id)).map(reminder));
    }
    for notice in notices {
        let json = serde_json::to_string(&notice)?;
        told.posted.insert(notice.agent, notice.is_request);
        // SAFETY: on the main thread, and the text is copied before this returns.
        let _ = app.run_on_main_thread(move || unsafe { crewisle_notices_post(json.as_ptr(), json.len()) });
    }
    Ok(())
}

/// The agents that have waited for long now. Each wait is worth one reminder.
fn overdue(waiting: &HashMap<String, Wait>, reminded: &mut HashSet<(String, String)>, now: DateTime<Utc>) -> Vec<String> {
    reminded.retain(|(agent, since)| waiting.get(agent).is_some_and(|wait| wait.since == *since));
    let is_long = |since: &str| DateTime::parse_from_rfc3339(since).is_ok_and(|since| now - since.to_utc() >= REMIND_AFTER);
    let late = waiting.iter().filter(|(_, wait)| is_long(&wait.since));
    late.filter(|(agent, wait)| reminded.insert(((*agent).clone(), wait.since.clone()))).map(|(agent, _)| agent.clone()).collect()
}

fn reminder(agent: Agent) -> Notice {
    let what = if agent.question.is_some() { "answer" } else { "approval" };
    Notice {
        title: format!("{} still waits for your {what}", agent.name),
        text: agent.question.or(agent.activity).unwrap_or_default(),
        agent: agent.id,
        project: agent.project_name.unwrap_or_default(),
        is_request: true,
        is_reminder: true,
    }
}

fn newest(db: &Database) -> AppResult<i64> {
    Ok(db.lock()?.query_row("SELECT ifnull(max(id), 0) FROM agent_events", [], |row| row.get(0))?)
}

fn at_work(db: &Database) -> AppResult<HashSet<String>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT id FROM agents WHERE status IN ('starting', 'running')")?;
    let agents = statement.query_map([], |row| row.get(0))?;
    Ok(agents.collect::<Result<_, _>>()?)
}

/// Whether an agent was started after event `seen`, and what to tell since then. Of several
/// things about one agent only the last is worth telling, and what it asked only while it waits.
fn since(
    db: &Database,
    seen: &mut i64,
    settings: &Settings,
    waiting: &HashMap<String, Wait>,
) -> AppResult<(bool, Vec<Notice>)> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(
        "SELECT e.id, e.kind, e.summary, a.id, a.name, iif(p.for_task, '', p.name)
         FROM agent_events e JOIN agents a ON a.id = e.agent_id JOIN projects p ON p.id = a.project_id
         WHERE e.id > ?1 ORDER BY e.id",
    )?;
    let mut rows = statement.query(params![*seen])?;
    let mut started = false;
    let mut notices: Vec<Notice> = Vec::new();
    while let Some(row) = rows.next()? {
        *seen = row.get(0)?;
        let (kind, agent, name): (String, String, String) = (row.get(1)?, row.get(3)?, row.get(4)?);
        let wait = waiting.get(&agent);
        let question = wait.and_then(|wait| wait.question.as_deref());
        let mut text: String = row.get(2)?;
        let needs_you = settings.notify_needs_you && wait.is_some();
        let (wanted, title, is_request) = match (kind.as_str(), question) {
            ("agent.started" | "agent.resumed", _) => {
                started = true;
                continue;
            }
            ("approval.requested", _) => (needs_you, format!("{name} asks for your approval"), true),
            // Codex can end its turn with a question that it asked on the way.
            ("agent.question", _) => (needs_you, format!("{name} has a question"), true),
            ("agent.completed", Some(question)) => {
                text = question.into();
                (needs_you, format!("{name} has a question"), true)
            }
            ("agent.completed", None) => (settings.notify_done, format!("{name} is done"), false),
            ("agent.failed" | "agent.error", _) => {
                (settings.notify_failed, format!("{name} has stopped with an error"), false)
            }
            _ => continue,
        };
        notices.retain(|notice| notice.agent != agent);
        if wanted {
            let text = text.trim_start_matches("Asked for permission. ").to_owned();
            notices.push(Notice { agent, title, project: row.get(5)?, text, is_request, is_reminder: false });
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

    fn waits(agent: &str, question: Option<&str>, since: &str) -> (String, Wait) {
        (agent.into(), Wait { question: question.map(str::to_owned), since: since.into() })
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
        let waiting = HashMap::from([waits("two", None, "")]);
        let (started, notices) = since(&db, &mut seen, &settings, &waiting).unwrap();
        assert!(started);
        let told: Vec<_> = notices.iter().map(|it| (it.title.as_str(), it.text.as_str(), it.is_request)).collect();
        assert_eq!(
            told,
            [("Tests asks for your approval", "Command: rm -rf src", true), ("Backend is done", "All tests pass", false)]
        );
        assert_eq!(since(&db, &mut seen, &settings, &waiting).unwrap(), (false, Vec::new()));
    }

    #[test]
    fn what_is_turned_off_is_not_told() {
        let db = world();
        let mut seen = 0;
        add(&db, "one", "agent.question", "Question: Which color?");
        add(&db, "one", "agent.completed", "Done");
        add(&db, "two", "agent.error", "Overloaded");
        let settings = Settings { notify_done: false, ..Settings::default() };
        let (_, notices) = since(&db, &mut seen, &settings, &HashMap::new()).unwrap();
        assert_eq!(notices.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), ["Tests has stopped with an error"]);
    }

    #[test]
    fn a_question_is_told_while_it_is_open_also_when_the_turn_ended_with_it() {
        let db = world();
        let mut seen = 0;
        add(&db, "one", "agent.question", "Question: Which color?");
        add(&db, "one", "agent.completed", "I need to know the color");
        add(&db, "two", "agent.question", "Question: Answered at once?");
        let waiting = HashMap::from([waits("one", Some("Question: Which color?"), "")]);
        let (_, notices) = since(&db, &mut seen, &Settings::default(), &waiting).unwrap();
        let told: Vec<_> = notices.iter().map(|it| (it.title.as_str(), it.text.as_str(), it.is_request)).collect();
        assert_eq!(told, [("Backend has a question", "Question: Which color?", true)]);
    }

    #[test]
    fn each_long_wait_is_worth_one_reminder() {
        let at = |time: &str| DateTime::parse_from_rfc3339(&format!("2026-01-01T{time}Z")).unwrap().to_utc();
        let mut waiting = HashMap::from([
            waits("one", Some("Which color?"), "2026-01-01T10:00:00.000Z"),
            waits("two", None, "2026-01-01T10:04:00.000Z"),
        ]);
        let mut reminded = HashSet::new();
        assert!(overdue(&waiting, &mut reminded, at("10:04:59")).is_empty());
        assert_eq!(overdue(&waiting, &mut reminded, at("10:05:00")), ["one"]);
        assert!(overdue(&waiting, &mut reminded, at("10:08:00")).is_empty(), "once is enough");
        assert_eq!(overdue(&waiting, &mut reminded, at("11:00:00")), ["two"], "the Mac slept");
        waiting.extend([waits("one", Some("Which size?"), "2026-01-01T11:00:00.000Z")]);
        assert!(overdue(&waiting, &mut reminded, at("11:01:00")).is_empty());
        assert_eq!(overdue(&waiting, &mut reminded, at("11:05:00")), ["one"], "the next question counts anew");
    }
}
