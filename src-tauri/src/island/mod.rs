//! The floating panel at the top of the display. The panel itself is Swift, in
//! `macos-overlay/`. This sends it what to show and carries out what is clicked in it.

use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CStr},
    sync::{mpsc, OnceLock},
    thread,
};

use serde::Serialize;
use tauri::{AppHandle, Listener, Manager};

use crate::{
    agents::{self, Agent, Approval, Runtime, Status, Via},
    cli::Provider,
    database::Db,
    error::AppResult,
    events::{announce, ACCOUNTS_CHANGED, AGENTS_CHANGED, AGENT_OPENED, APPROVALS_CHANGED, PROJECTS_CHANGED, SETTINGS_CHANGED},
    hooks::describe::plain,
    settings::{self, Island},
    show_main_window, MAIN_WINDOW,
};

/// A request can carry a whole file, and a question a page. The panel shows a few lines, the app shows the rest.
const DETAIL: usize = 600;

// Defined in macos-overlay/Bridge.swift. Both must be called on the main thread.
extern "C" {
    fn crewisle_island_start(window: *const c_void, act: extern "C" fn(i32, *const c_char));
    fn crewisle_island_update(json: *const u8, length: usize);
}

static APP: OnceLock<AppHandle> = OnceLock::new();

#[derive(Serialize)]
struct Snapshot {
    shows: Island,
    agents: Vec<ShownAgent>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShownAgent {
    id: String,
    name: String,
    provider: Provider,
    project: String,
    account: String,
    task: Option<String>,
    activity: Option<String>,
    status: Status,
    /// The agent that brought it in. The panel shows it as a part of that one.
    lead_id: Option<String>,
    /// What it asks, in one line.
    question: Option<String>,
    /// The same in full, if it can be answered here. Anything else is answered in its terminal, which the
    /// panel leads to.
    ask: Option<Ask>,
    waiting_since: Option<String>,
    requests: Vec<ShownRequest>,
}

#[derive(Serialize)]
struct Ask {
    id: i64,
    text: String,
    options: Vec<String>,
}

#[derive(Serialize)]
struct ShownRequest {
    id: String,
    title: String,
    detail: String,
    reason: Option<String>,
}

/// Puts up the panel and keeps it current. Must be called on the main thread.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let window = app.get_webview_window(MAIN_WINDOW).ok_or(tauri::Error::WindowNotFound)?.ns_window()?;
    if APP.set(app.clone()).is_err() {
        return Ok(());
    }
    // SAFETY: this is the main thread, `window` is the main window, which the panel keeps, and
    // `act` lives as long as the program.
    unsafe { crewisle_island_start(window, act) };

    let (wake, woken) = mpsc::channel();
    for event in [AGENTS_CHANGED, APPROVALS_CHANGED, SETTINGS_CHANGED, PROJECTS_CHANGED, ACCOUNTS_CHANGED] {
        let wake = wake.clone();
        app.listen_any(event, move |_| {
            let _ = wake.send(());
        });
    }
    let _ = wake.send(());
    let app = app.clone();
    thread::spawn(move || {
        let mut shown = String::new();
        while woken.recv().is_ok() {
            // Changes come in bursts, and only the latest state matters.
            while woken.try_recv().is_ok() {}
            match current(&app) {
                Ok(next) if next != shown => {
                    shown.clone_from(&next);
                    // SAFETY: on the main thread, and the panel copies the text before returning.
                    let _ = app.run_on_main_thread(move || unsafe { crewisle_island_update(next.as_ptr(), next.len()) });
                }
                Ok(_) => {}
                Err(error) => eprintln!("The island could not be updated: {error}"),
            }
        }
    });
    Ok(())
}

fn current(app: &AppHandle) -> AppResult<String> {
    let (db, runtime) = (app.state::<Db>(), app.state::<Runtime>());
    let agents = agents::list(&db, &runtime)?;
    let asks = runtime.questions()?.into_iter().map(|(agent_id, asked)| {
        (agent_id, Ask { id: asked.id, text: start_of(&asked.text), options: asked.options })
    });
    let snapshot = snapshot(settings::load(&db)?.island, agents, runtime.approvals(), asks.collect());
    Ok(serde_json::to_string(&snapshot)?)
}

fn snapshot(shows: Island, agents: Vec<Agent>, approvals: Vec<Approval>, mut asks: HashMap<String, Ask>) -> Snapshot {
    let agents: Vec<_> = agents
        .into_iter()
        .filter(|agent| agent.connected)
        .map(|agent| ShownAgent {
            requests: approvals.iter().filter(|approval| approval.agent_id == agent.id).map(shown_request).collect(),
            ask: asks.remove(&agent.id),
            id: agent.id,
            name: agent.name,
            provider: agent.provider,
            project: agent.project_name.unwrap_or_else(|| "No project".into()),
            account: agent.account_name,
            task: agent.task.as_deref().map(plain),
            activity: agent.activity,
            status: agent.status,
            lead_id: agent.lead_id,
            question: agent.question,
            waiting_since: agent.waiting_since,
        })
        .collect();
    Snapshot { shows, agents }
}

fn shown_request(approval: &Approval) -> ShownRequest {
    ShownRequest {
        id: approval.id.clone(),
        title: approval.title.clone(),
        detail: start_of(&approval.detail),
        reason: approval.reason.clone(),
    }
}

fn start_of(text: &str) -> String {
    let mut start: String = text.chars().take(DETAIL).collect();
    if start.len() < text.len() {
        start.push('…');
    }
    start
}

/// Which option of which question was chosen, as `7 0`.
fn choice(id: &str) -> Option<(i64, usize)> {
    let (question, option) = id.split_once(' ')?;
    Some((question.parse().ok()?, option.parse().ok()?))
}

/// Called by the panel, with the numbers of `Action` in macos-overlay/Model.swift.
extern "C" fn act(action: i32, id: *const c_char) {
    let Some(app) = APP.get() else { return };
    // SAFETY: the panel passes a C string that is valid during this call.
    let id = unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned();
    match action {
        0 => show_main_window(app),
        1 => {
            show_main_window(app);
            announce(app, AGENT_OPENED, id);
        }
        2 | 3 => {
            // The main thread only draws. An answer that comes too late changes nothing, and
            // the panel already shows that the request is gone.
            thread::spawn(move || drop(app.state::<Runtime>().decide(&id, action == 2, Via::Island)));
        }
        4 => {
            let Some((question, option)) = choice(&id) else { return };
            thread::spawn(move || drop(app.state::<Runtime>().choose(question, option)));
        }
        unknown => eprintln!("The island asked for an unknown action: {unknown}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, connected: bool) -> Agent {
        Agent {
            id: id.into(),
            name: id.into(),
            project_id: "p".into(),
            project_name: Some("P".into()),
            project_path: "/p".into(),
            own_folder: None,
            account_id: "a".into(),
            account_name: "A".into(),
            provider: Provider::Codex,
            config_dir: "/a".into(),
            execution_mode: "shared".into(),
            lead_id: None,
            purpose: None,
            worktree_path: None,
            branch: None,
            model: None,
            effort: None,
            model_in_use: None,
            effort_in_use: None,
            status: Status::Running,
            activity: None,
            task: None,
            started_at: None,
            conversation: None,
            conversation_model: None,
            can_resume: false,
            connected,
            choice_waits: false,
            retrying: false,
            question: None,
            waiting_since: None,
            steps: Vec::new(),
            writing: None,
        }
    }

    fn approval(id: &str, agent_id: &str, detail: &str) -> Approval {
        Approval {
            id: id.into(),
            agent_id: agent_id.into(),
            tool: "Bash".into(),
            title: "Run a command".into(),
            detail: detail.into(),
            reason: None,
            created_at: String::new(),
        }
    }

    #[test]
    fn each_request_is_shown_with_its_own_agent() {
        let mut agents = vec![agent("one", true), agent("two", true), agent("gone", false)];
        agents[0].question = Some("Which color?".into());
        agents[0].waiting_since = Some("2026-01-01T10:00:00.000Z".into());
        let long = "ა".repeat(5000);
        let shown = snapshot(Island::Minimized, agents, vec![approval("r", "two", &long)], HashMap::new());
        assert_eq!(shown.agents.iter().map(|agent| agent.id.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        let first = &serde_json::to_value(&shown).unwrap()["agents"][0];
        assert_eq!((&first["provider"], &first["question"]), (&"codex".into(), &"Which color?".into()));
        assert_eq!(first["waitingSince"], "2026-01-01T10:00:00.000Z");
        assert!(shown.agents[0].requests.is_empty());
        assert_eq!(shown.agents[1].requests[0].id, "r");
        assert_eq!(shown.agents[1].requests[0].detail.chars().count(), DETAIL + 1);
    }

    #[test]
    fn a_helper_is_shown_with_its_lead_and_what_it_asks() {
        let mut agents = vec![agent("lead", true), agent("helper", true)];
        agents[1].lead_id = Some("lead".into());
        let ask = Ask { id: 7, text: "Which color?".into(), options: vec!["Red".into(), "Blue".into()] };
        let shown = snapshot(Island::Always, agents, Vec::new(), HashMap::from([("helper".into(), ask)]));
        let shown = serde_json::to_value(&shown).unwrap();
        let [lead, helper] = [0, 1].map(|index| &shown["agents"][index]);
        assert!(lead["leadId"].is_null() && lead["ask"].is_null());
        assert_eq!(helper["leadId"], "lead");
        assert_eq!(helper["ask"], serde_json::json!({ "id": 7, "text": "Which color?", "options": ["Red", "Blue"] }));
        assert_eq!((choice("7 1"), choice("7"), choice("x 1")), (Some((7, 1)), None, None));
    }
}
