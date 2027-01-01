//! Runs the real, interactive Claude Code. Only its API is replaced, by a local server that
//! answers with the tool call a test asks for, so nothing is spent and no account is used.
//!
//! `npm run test:claude`, with `claude` installed.

use std::{
    fs,
    net::Ipv4Addr,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use axum::{
    extract::State,
    http::{header::CONTENT_TYPE, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;

use super::*;
use crate::{environment, projects::git};

const LIMIT: Duration = Duration::from_secs(20);
const KEY: &str = "local-stand-in-key-000000000000";

/// Everything the tool sent, in order.
pub(super) type Sent = Arc<std::sync::Mutex<Vec<Value>>>;

/// Answers the newest instruction. `RUN<command>` calls Bash, `ASK<>` asks a question and
/// `SLOW<>` thinks for a long time. `BACK<command>` runs one in the background, and
/// `NOTE<kind|title|note|said>` remembers something, and `READ<path>` reads a file. `BOTH<path>`
/// asks and reads at once. `DROP<n>` is answered only after it failed n times. What `script` returns
/// is carried out step by step. Anything else, and every tool result, gets "All done.".
async fn messages(State(sent): State<Sent>, Json(body): Json<Value>) -> Response {
    let text = body["messages"].to_string();
    let asked = |body: &Value| body["tools"].as_array().is_some_and(|tools| !tools.is_empty()) && body["messages"].to_string().contains("DROP<");
    let drops = text.split("DROP<").nth(1).and_then(|rest| rest.split('>').next()?.parse().ok()).unwrap_or(0);
    let before = {
        let mut sent = sent.lock().unwrap();
        sent.push(body.clone());
        sent.iter().filter(|body| asked(body)).count()
    };
    if asked(&body) && before <= drops {
        let error = json!({ "type": "error", "error": { "type": "api_error", "message": "Internal server error" } });
        return (StatusCode::INTERNAL_SERVER_ERROR, [("x-should-retry", "false")], Json(error)).into_response();
    }
    let newest = ["READ<", "RUN<", "BACK<", "ASK<", "BOTH<", "SLOW<", "NOTE<", "SAY<"].iter().filter_map(|word| Some((text.rfind(word)?, *word))).max();
    let has_tools = body["tools"].as_array().is_some_and(|tools| !tools.is_empty());
    let (mut block, mut delta, mut stop) =
        (json!({ "type": "text", "text": "" }), json!({ "type": "text_delta", "text": "All done." }), "end_turn");
    let told = body["messages"].as_array().into_iter().flatten().filter(|message| message["role"] == "user");
    let told = told.flat_map(|message| match &message["content"] {
        Value::Array(blocks) => blocks.iter().map(|block| block["text"].as_str().map(str::to_owned)).collect(),
        text => vec![text.as_str().map(str::to_owned)],
    });
    if let Some(step) = next_step(told.collect()).filter(|_| has_tools) {
        let (tool, input) = match step {
            Step::Run(command) => ("Bash", json!({ "command": command, "description": "Test command" })),
            Step::Edit(path, text) => ("Write", json!({ "file_path": path, "content": text })),
            Step::Tool(tool, input) => (tool, input),
            Step::Crew("create_helper", input) => ("mcp__crewisle__create_helper", input),
            Step::Crew("message_agent", input) => ("mcp__crewisle__message_agent", input),
            Step::Crew("see_all_work", input) => ("mcp__crewisle__see_all_work", input),
            Step::Crew("look_at_agent", input) => ("mcp__crewisle__look_at_agent", input),
            Step::Crew(_, input) => ("mcp__crewisle__ask_person", input),
            Step::Agent(what, task) => {
                let input = json!({ "description": what, "prompt": task, "subagent_type": "general-purpose", "run_in_background": true });
                ("Agent", input)
            }
            Step::Think(time) => {
                let _ = tauri::async_runtime::spawn_blocking(move || thread::sleep(time)).await;
                ("", Value::Null)
            }
            Step::Say(text) => {
                delta["text"] = json!(text);
                ("", Value::Null)
            }
        };
        if !tool.is_empty() {
            block = json!({ "type": "tool_use", "id": format!("toolu_{}", Uuid::new_v4().simple()), "name": tool, "input": {} });
            delta = json!({ "type": "input_json_delta", "partial_json": input.to_string() });
            stop = "tool_use";
        }
    } else if let Some((at, word)) = newest.filter(|(at, _)| has_tools && !text[*at..].contains("tool_result")) {
        let argument = text[at + word.len()..].split('>').next().unwrap_or_default();
        let (tool, input) = match word {
            "RUN<" => ("Bash", json!({ "command": argument, "description": "Test command" })),
            "BACK<" => {
                ("Bash", json!({ "command": argument, "description": "Test command", "run_in_background": true }))
            }
            "SAY<" => ("", Value::Null),
            "READ<" => ("Read", json!({ "file_path": argument })),
            "NOTE<" => {
                let parts: Vec<_> = argument.split('|').collect();
                let note = json!({ "kind": parts[0], "title": parts[1], "note": parts[2], "said": parts[3] });
                ("mcp__crewisle__remember", note)
            }
            "ASK<" | "BOTH<" => {
                let options = json!([{ "label": "Red", "description": "r" }, { "label": "Blue", "description": "b" }]);
                let question = json!({ "question": "Which color?", "header": "Color", "multiSelect": false, "options": options });
                ("AskUserQuestion", json!({ "questions": [question] }))
            }
            _ => {
                let _ = tauri::async_runtime::spawn_blocking(|| thread::sleep(Duration::from_secs(15))).await;
                ("", Value::Null)
            }
        };
        if !tool.is_empty() {
            block = json!({ "type": "tool_use", "id": format!("toolu_{}", Uuid::new_v4().simple()), "name": tool, "input": {} });
            delta = json!({ "type": "input_json_delta", "partial_json": input.to_string() });
            stop = "tool_use";
        }
    }
    let usage = json!({ "input_tokens": 1, "output_tokens": 1 });
    let message = json!({
        "id": format!("msg_{}", Uuid::new_v4().simple()), "type": "message", "role": "assistant", "model": body["model"],
        "content": [], "stop_reason": null, "stop_sequence": null, "usage": usage,
    });
    let mut blocks = vec![(block, delta)];
    if let Some((at, _)) = newest.filter(|(_, word)| *word == "BOTH<" && stop == "tool_use") {
        let path = json!({ "file_path": text[at + 5..].split('>').next() });
        blocks.push((
            json!({ "type": "tool_use", "id": format!("toolu_{}", Uuid::new_v4().simple()), "name": "Read", "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": path.to_string() }),
        ));
    }
    let mut events = vec![json!({ "type": "message_start", "message": message })];
    for (index, (block, delta)) in blocks.into_iter().enumerate() {
        events.push(json!({ "type": "content_block_start", "index": index, "content_block": block }));
        events.push(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
        events.push(json!({ "type": "content_block_stop", "index": index }));
    }
    events.push(json!({ "type": "message_delta", "delta": { "stop_reason": stop, "stop_sequence": null }, "usage": usage }));
    events.push(json!({ "type": "message_stop" }));
    let stream: String =
        events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect();
    ([(CONTENT_TYPE, "text/event-stream")], stream).into_response()
}

/// What a stand-in model does for one answer.
#[derive(Clone)]
pub(super) enum Step {
    Run(String),
    Edit(String, &'static str),
    /// A tool for a team, by its name.
    Crew(&'static str, Value),
    /// A tool of the program's own, by its name.
    Tool(&'static str, Value),
    /// An agent of Claude Code's own, in the background.
    Agent(&'static str, String),
    /// Ends the turn after that long, or with these words.
    Think(Duration),
    Say(&'static str),
}

static SCRIPTS: std::sync::Mutex<Vec<Vec<Step>>> = std::sync::Mutex::new(Vec::new());

/// Returns words that have a stand-in model take these steps, one for each answer.
pub(super) fn script(steps: Vec<Step>) -> String {
    let mut scripts = SCRIPTS.lock().unwrap();
    scripts.push(steps);
    format!("SCRIPT<{}>", scripts.len() - 1)
}

/// The step that is next in the latest script. `told` is what the model was told, in order, with
/// nothing for the result of a tool. Without one it is another kind of instruction.
pub(super) fn next_step(told: Vec<Option<String>>) -> Option<Step> {
    let number = |text: &String| text.split("SCRIPT<").last().filter(|_| text.contains("SCRIPT<"))?.split('>').next()?.parse::<usize>().ok();
    let (at, number) = told.iter().enumerate().rev().find_map(|(at, text)| Some((at, number(text.as_ref()?)?)))?;
    let done = told[at..].iter().filter(|text| text.is_none()).count();
    Some(SCRIPTS.lock().unwrap()[number].get(done).cloned().unwrap_or(Step::Say("All done.")))
}

/// Two projects, two accounts and a listening runtime.
pub(super) struct World {
    pub db: Db,
    pub data_dir: DataDir,
    pub runtime: Runtime,
    pub project: PathBuf,
    pub sent: Sent,
    _dir: TempDir,
}

pub(super) fn world(trusted: bool) -> World {
    let start = |port: u16| {
        let real = environment::find("claude").expect("Claude Code is installed");
        format!(
            "export ANTHROPIC_BASE_URL=http://127.0.0.1:{port} ANTHROPIC_API_KEY={KEY}\n\
             export DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1\nexec '{}' \"$@\"\n",
            real.display()
        )
    };
    // What a person does once per account and folder: first-run choices and trust.
    let account = |home: &Path, projects: [&str; 2], _| {
        let trusted = json!({ "hasTrustDialogAccepted": trusted });
        let state = json!({
            "hasCompletedOnboarding": true,
            "theme": "dark",
            "customApiKeyResponses": { "approved": [&KEY[KEY.len() - 20..]], "rejected": [] },
            "projects": { projects[0]: trusted, projects[1]: trusted },
        });
        fs::write(home.join(".claude.json"), state.to_string()).unwrap();
    };
    World::new(Provider::Claude, |sent| Router::new().route("/v1/messages", post(messages)).with_state(sent), start, account)
}

impl World {
    /// `routes` answers in place of the servers, `script` starts the real tool, and `account`
    /// prepares the folder of an account. The last two are told where the first one listens.
    pub fn new(
        provider: Provider,
        routes: impl FnOnce(Sent) -> Router,
        script: impl FnOnce(u16) -> String,
        account: impl Fn(&Path, [&str; 2], u16),
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let project = base.join("Nika's project");
        let other = base.join("other");
        fs::create_dir(&project).unwrap();
        fs::create_dir(&other).unwrap();
        fs::write(project.join("a.txt"), "original").unwrap();
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        git::run(&project, &["init", "-b", "main"]).unwrap();
        git::run(&project, &["add", "."]).unwrap();
        git::run(&project, &[&identity[..], &["commit", "-m", "first"]].concat()).unwrap();

        let listener = tauri::async_runtime::block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let port = listener.local_addr().unwrap().port();
        let sent = Sent::default();
        let routes = routes(sent.clone());
        tauri::async_runtime::spawn(async move { axum::serve(listener, routes).await.unwrap() });

        let db = Db::new(Database::in_memory());
        let path = base.join(provider.as_str());
        fs::write(&path, format!("#!/bin/sh\n{}", script(port))).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let chosen = json!({ format!("{}Path", provider.as_str()): path, "permissions": "ask" });
        settings::update(&db, chosen.as_object().unwrap().clone()).unwrap();

        for id in ["a1", "a2"] {
            let home = base.join(id);
            fs::create_dir(&home).unwrap();
            account(&home, [&project, &other].map(|path| path.to_str().unwrap()), port);
            // Nobody can sign in to a server that only answers.
            let sql = "INSERT INTO accounts (id, name, provider, config_dir, auth_status, created_at, updated_at)
                       VALUES (?1, ?1, ?2, ?3, 'signed_in', '', '')";
            db.lock().unwrap().execute(sql, [id, provider.as_str(), home.to_str().unwrap()]).unwrap();
        }
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', ?1, '', ''), ('q', 'Q', ?2, '', '')",
                [project.to_str().unwrap(), other.to_str().unwrap()],
            )
            .unwrap();
        db.lock()
            .unwrap()
            .execute_batch("INSERT INTO project_accounts VALUES ('p', 'a1', ''), ('p', 'a2', ''), ('q', 'a1', '')")
            .unwrap();

        let runtime = Runtime::new(db.clone(), base.join("attachments"), base.join("snapshots"), |_| {});
        runtime.listen().unwrap();
        Self { db, data_dir: DataDir(base.join("data")), runtime, project, sent, _dir: dir }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.runtime.stop_all();
    }
}

impl World {
    pub fn agent(&self, account_id: &str, execution_mode: ExecutionMode) -> String {
        self.agent_in("p", account_id, execution_mode)
    }

    pub fn agent_in(&self, project_id: &str, account_id: &str, execution_mode: ExecutionMode) -> String {
        let (project_id, account_id) = (Some(project_id.to_owned()), account_id.to_owned());
        let name = format!("Agent {account_id}");
        let draft = Draft { name, project_id, account_id, execution_mode, model: None, effort: None };
        create(&self.db, &self.data_dir, &draft).unwrap().id
    }

    /// One without a project, and the folder it got.
    pub fn agent_alone(&self) -> (String, PathBuf) {
        let (name, account_id, execution_mode) = ("Nika's plan".into(), "a1".into(), ExecutionMode::Shared);
        let draft = Draft { name, project_id: None, account_id, execution_mode, model: None, effort: None };
        let agent = create(&self.db, &self.data_dir, &draft).unwrap();
        (agent.id.clone(), runtime::folder(&agent).unwrap())
    }

    /// Gives an agent an instruction and returns what the tool then sent first.
    pub fn sent_for(&self, id: &str, task: &str) -> String {
        let before = self.sent.lock().unwrap().len();
        self.assign(id, task);
        self.until(id, "it is told", || self.get(id).task.as_deref() == Some(task));
        self.until_status(id, Status::Completed);
        let sent = self.sent.lock().unwrap();
        sent[before..].iter().find(|body| has_tools(body)).expect("it asked the model").to_string()
    }

    pub fn assign(&self, id: &str, task: &str) {
        assign(&self.db, &self.runtime, id, task, &[]).unwrap();
    }

    pub fn events(&self) -> Vec<String> {
        let connection = self.db.lock().unwrap();
        let mut statement = connection.prepare("SELECT kind || ' ' || summary FROM agent_events ORDER BY rowid").unwrap();
        let events = statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
        events
    }

    /// Attaches a file as the window does, and returns its number.
    pub fn hold(&self, path: &std::path::Path) -> String {
        self.runtime.attachments().hold(path).unwrap().id()
    }

    pub fn get(&self, id: &str) -> Agent {
        list(&self.db, &self.runtime).unwrap().into_iter().find(|agent| agent.id == id).unwrap()
    }

    pub fn until(&self, id: &str, what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + LIMIT;
        while !done() {
            assert!(Instant::now() < end, "timed out waiting until {what}: {:#?}\n{}", self.get(id), self.screen(id));
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn until_status(&self, id: &str, status: Status) {
        self.until(id, status.as_str(), || self.get(id).status == status);
    }

    /// Waits for the agent's permission request and returns it.
    pub fn request(&self, id: &str) -> Approval {
        let find = || self.runtime.approvals().into_iter().find(|approval| approval.agent_id == id);
        self.until(id, "it asks for permission", || find().is_some());
        assert_eq!(self.get(id).status, Status::WaitingApproval);
        find().unwrap()
    }

    /// Presses keys once Claude Code has drawn its prompt and settled.
    pub fn press(&self, id: &str, keys: &str) {
        thread::sleep(Duration::from_millis(600));
        self.runtime.type_keys(id, keys).unwrap();
    }

    fn printed(&self, id: &str) -> Vec<u8> {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        if let Some(terminal) = self.runtime.terminal(id) {
            terminal.attach(u32::MAX, move |bytes| {
                sink.lock().unwrap().extend_from_slice(bytes);
                false
            });
        }
        let seen = seen.lock().unwrap();
        seen.clone()
    }

    pub fn screen(&self, id: &str) -> String {
        let printed = self.printed(id);
        String::from_utf8_lossy(&printed[printed.len().saturating_sub(3000)..]).into_owned()
    }

    /// Whether the conversation is in our terminal, which then scrolls by itself. On a screen of
    /// its own, or when it wants to hear of the mouse, the tool draws every step of scrolling.
    pub fn scrolls_here(&self, id: &str) -> bool {
        let printed = String::from_utf8_lossy(&self.printed(id)).into_owned();
        ["1049", "1000", "1002", "1003"].iter().all(|mode| {
            let last = |end: char| printed.rfind(&format!("\x1b[?{mode}{end}"));
            last('h') <= last('l')
        })
    }

    pub fn decisions(&self) -> Vec<(String, Option<String>)> {
        let connection = self.db.lock().unwrap();
        let mut statement = connection.prepare("SELECT status, decided_via FROM approvals ORDER BY rowid").unwrap();
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        rows.map(Result::unwrap).collect()
    }

    pub fn inferred(&self) -> Vec<String> {
        let connection = self.db.lock().unwrap();
        let mut statement = connection.prepare("SELECT kind FROM agent_events WHERE certainty = 'inferred'").unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }
}

/// Whether it is the agent that asks, and not the tool for something of its own, such as a title.
/// Codex offers its tools among the messages.
pub(super) fn has_tools(body: &Value) -> bool {
    let offered = body["input"].as_array().into_iter().flatten().any(|item| item["type"] == "additional_tools");
    offered || body["tools"].as_array().is_some_and(|tools| !tools.is_empty())
}

pub(super) fn decision(status: &str, via: &str) -> (String, Option<String>) {
    (status.into(), Some(via.into()))
}

#[test]
#[ignore = "runs the real Claude Code"]
fn requests_are_decided_from_the_app() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "Please RUN<touch approved.txt>");
    let request = w.request(&id);
    assert_eq!((request.title.as_str(), request.detail.as_str()), ("Run a command", "touch approved.txt"));
    assert!(runtime_refuses_text(&w, &id));
    assert!(!w.project.join("approved.txt").exists());
    w.runtime.decide(&request.id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("approved.txt").exists());
    assert!(w.runtime.decide(&request.id, true, Via::App).is_err(), "a request is answered once");

    w.assign(&id, "Now RUN<touch rejected.txt>\nas a second line");
    let request = w.request(&id);
    assert_eq!(w.get(&id).task.unwrap(), "Now RUN<touch rejected.txt>\nas a second line");
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("rejected.txt").exists());
    assert_eq!(w.decisions(), [decision("approved", "approvals"), decision("rejected", "approvals")]);
    assert!(w.inferred().is_empty());
}

pub(super) fn runtime_refuses_text(w: &World, id: &str) -> bool {
    w.runtime.instruct(id, "this must not answer the request", &[]).is_err()
}

#[test]
#[ignore = "runs the real Claude Code"]
fn requests_answered_in_the_terminal_are_noticed() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<sleep 3; touch slow.txt>");
    w.request(&id);
    w.press(&id, "\r");
    w.until(&id, "the request is gone", || w.runtime.approvals().is_empty());
    assert_eq!(w.get(&id).status, Status::Running, "the command is still running");
    assert!(!w.project.join("slow.txt").exists());
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("slow.txt").exists());

    w.assign(&id, "RUN<touch never.txt>");
    w.request(&id);
    w.press(&id, "\x1b");
    w.until_status(&id, Status::WaitingInput);
    assert!(!w.project.join("never.txt").exists());
    assert_eq!(w.decisions(), [decision("approved", "terminal"), decision("rejected", "terminal")]);
    assert_eq!(w.inferred(), ["approval.decided"]);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn agents_on_one_project_run_side_by_side_and_resume() {
    let w = world(true);
    let (one, two) = (w.agent("a1", ExecutionMode::Worktree), w.agent("a2", ExecutionMode::Worktree));
    // A worktree is a new folder, which Claude Code asks about before anything else.
    for id in [&one, &two] {
        w.assign(id, "RUN<echo $CLAUDE_CONFIG_DIR | tee account.txt>");
    }
    for id in [&one, &two] {
        trust(&w, id);
    }
    for id in [&one, &two] {
        w.runtime.decide(&w.request(id).id, true, Via::App).unwrap();
        w.until_status(id, Status::Completed);
        assert!(w.scrolls_here(id));
    }
    let written = |id: &str| fs::read_to_string(w.get(id).worktree_path.unwrap().join("account.txt")).unwrap();
    assert!(written(&one).trim_end().ends_with("/a1"));
    assert!(written(&two).trim_end().ends_with("/a2"));
    assert!(!w.project.join("account.txt").exists());

    let conversation = w.get(&one).conversation.unwrap();
    w.runtime.stop(&one).unwrap();
    assert!(!w.get(&one).connected && w.get(&two).connected, "stopping one leaves the other");
    fs::remove_file(w.get(&one).worktree_path.unwrap().join("account.txt")).unwrap();
    start(&w.db, &w.runtime, &one, false, None).unwrap();
    w.until(&one, "it is ready", || w.get(&one).activity.as_deref() == Some("Ready for instructions"));
    thread::sleep(Duration::from_secs(1));
    assert_eq!(w.get(&one).conversation.unwrap(), conversation);
    assert!(w.runtime.approvals().is_empty(), "resuming repeats nothing");
    w.assign(&one, "Say hello");
    w.until_status(&one, Status::Completed);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_finished_agent_stays_finished_when_its_conversation_is_shortened() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "Say hello");
    w.until_status(&id, Status::Completed);
    let was = w.get(&id).activity;
    w.press(&id, "/compact");
    w.press(&id, "\r");
    w.until(&id, "it is shortened", || w.screen(&id).contains("Compacted"));
    thread::sleep(Duration::from_secs(2));
    assert_eq!((w.get(&id).status, w.get(&id).activity), (Status::Completed, was));
    w.assign(&id, "Say hello again");
    w.until_status(&id, Status::Completed);
}

/// Has an agent begin a new conversation, leave it with nothing in it, and go back to the one before.
pub(super) fn begins_anew_and_goes_back(w: &World, id: &str) {
    let ready = || w.until(id, "it is ready", || w.get(id).activity.as_deref() == Some("Ready for instructions"));
    let has_said = |sent: &str| sent.contains("All done.");
    w.sent_for(id, "The first SAY<>");
    let first = w.get(id).conversation.unwrap();
    // It has brought someone in, who belongs to this conversation.
    let helper = "INSERT INTO agents (id, name, project_id, account_id, execution_mode, status, lead_id, created_at, updated_at)
                  SELECT 'helper', 'Helper', project_id, account_id, execution_mode, 'completed', id, '', '' FROM agents WHERE id = ?1";
    w.db.lock().unwrap().execute(helper, [id]).unwrap();
    let has_team = || store::list(&w.db).unwrap().iter().any(|agent| agent.id == "helper");

    start_anew(&w.db, &w.runtime, id).unwrap();
    ready();
    let agent = w.get(id);
    assert!(agent.connected && !agent.can_resume && agent.task.is_none(), "{agent:#?}");
    w.runtime.stop(id).unwrap();
    start(&w.db, &w.runtime, id, false, None).unwrap();
    ready();
    let sent = w.sent_for(id, "The second SAY<>");
    assert!(!has_said(&last_words(&sent)), "it does not know what was said before: {sent}");
    let second = w.get(id).conversation.unwrap();
    assert_ne!(first, second);
    assert!(!has_team(), "it begins alone");

    w.press(id, &format!("/resume {first}"));
    w.press(id, "\r");
    thread::sleep(Duration::from_secs(3));
    let sent = w.sent_for(id, "The third SAY<>");
    assert!(has_said(&last_words(&sent)) && sent.contains("The first SAY<>"), "{sent}");
    assert_eq!(w.get(id).conversation.unwrap(), first);
    assert!(has_team(), "its team is there again");
}

/// What was said by the model in what it is asked with, and nothing that it is told of the memory.
fn last_words(sent: &str) -> String {
    let body: Value = serde_json::from_str(sent).unwrap();
    let said = body["messages"].as_array().or(body["input"].as_array()).unwrap();
    said.iter().filter(|it| it["role"] == "assistant").map(Value::to_string).collect()
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_new_conversation_leaves_the_old_one_to_go_back_to() {
    let w = world(true);
    begins_anew_and_goes_back(&w, &w.agent("a1", ExecutionMode::Shared));
}

fn trust(w: &World, id: &str) {
    w.until(id, "it asks or reports", || w.screen(id).contains("trust") || w.get(id).status != Status::Starting);
    if w.get(id).status == Status::Starting {
        assert!(runtime_refuses_text(w, id), "text must not answer the trust question");
        w.until(id, "it is said that it asks", || w.get(id).question.is_some());
        w.press(id, "\x1b[B");
        w.press(id, "\r");
    }
}

#[test]
#[ignore = "runs the real Claude Code"]
fn questions_and_interruptions_wait_for_the_person() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "ASK<>");
    w.until_status(&id, Status::WaitingInput);
    w.until(&id, "the question shows", || w.get(&id).activity.as_deref() == Some("Question: Which color?"));
    assert!(w.runtime.approvals().is_empty() && runtime_refuses_text(&w, &id));
    assert_eq!(w.get(&id).question.as_deref(), Some("Question: Which color?"));
    assert!(w.get(&id).waiting_since.is_some());
    w.press(&id, "\r");
    w.until_status(&id, Status::Completed);
    assert_eq!((w.get(&id).question, w.get(&id).waiting_since), (None, None));
    let answered = "SELECT count(*) FROM agent_events WHERE summary = 'Answered: Which color?'";
    assert_eq!(w.db.lock().unwrap().query_row(answered, [], |row| row.get::<_, u32>(0)).unwrap(), 1);

    w.assign(&id, "SLOW<>");
    w.until_status(&id, Status::Running);
    w.press(&id, "\x1b");
    w.until_status(&id, Status::WaitingInput);
    assert_eq!(w.inferred(), ["agent.interrupted"]);
    assert!(w.get(&id).waiting_since.is_none(), "it is ready for the next task and asks nothing");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_question_that_is_closed_without_an_answer_is_over() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    for (keys, what) in [(&["\x1b"][..], "Esc"), (&["\x03", "\x03"], "Ctrl-C twice")] {
        w.assign(&id, &format!("{what} ASK<>"));
        w.until(&id, "it asks", || w.get(&id).question.is_some());
        thread::sleep(Duration::from_millis(1500));
        for key in keys {
            w.runtime.type_keys(&id, key).unwrap();
            thread::sleep(Duration::from_millis(200));
        }
        w.until(&id, "it is over", || w.get(&id).question.is_none());
        assert_eq!(w.get(&id).activity.as_deref(), Some("Interrupted"));
    }
    w.sent_for(&id, "SAY<> Another task");
    assert_eq!(w.inferred(), ["agent.interrupted", "agent.interrupted"]);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn work_beside_a_question_does_not_hide_it() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, &format!("BOTH<{}>", w.project.join("a.txt").display()));
    w.until(&id, "it has read", || w.events().iter().any(|event| event == "tool.finished Read: a.txt"));
    let asks = || {
        let agent = w.get(&id);
        assert_eq!((agent.status, agent.question.as_deref()), (Status::WaitingInput, Some("Question: Which color?")));
        assert_eq!(agent.activity, agent.question);
        agent.waiting_since.unwrap()
    };
    let since = asks();
    let session = w.runtime.session(&id).unwrap();
    let helper = |hook: &str| {
        let input = json!({ "command": "ls" });
        let report = json!({ "hook_event_name": hook, "agent_id": "helper", "tool_name": "Bash", "tool_input": input });
        w.runtime.report(&session, &report);
    };
    helper("PreToolUse");
    helper("PostToolUse");
    assert_eq!(asks(), since);
    w.press(&id, "\r");
    w.until_status(&id, Status::Completed);
    assert!(w.get(&id).question.is_none());
}

#[test]
#[ignore = "runs the real Claude Code"]
fn work_beside_a_request_does_not_hide_it() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<touch new.txt>");
    let request = w.request(&id);
    let session = w.runtime.session(&id).unwrap();
    let report = |report: Value| drop(w.runtime.report(&session, &report));
    report(json!({ "hook_event_name": "PostToolUse", "agent_id": "helper", "tool_name": "Glob", "tool_input": {} }));
    let agent = w.get(&id);
    assert_eq!((agent.status, agent.activity.as_deref()), (Status::WaitingApproval, Some("Command: touch new.txt")));
    assert_eq!((agent.question, agent.waiting_since), (None, Some(request.created_at)));
    w.runtime.decide(&request.id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.get(&id).waiting_since.is_none());

    // Claude Code says that it asks, and Crewisle knows of no request.
    report(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" }));
    let agent = w.get(&id);
    assert_eq!((agent.status, agent.question.as_deref()), (Status::WaitingApproval, Some("Asks for permission in the terminal")));
    assert!(agent.waiting_since.is_some() && runtime_refuses_text(&w, &id));
    report(json!({ "hook_event_name": "PreToolUse", "tool_name": "Glob", "tool_input": {} }));
    assert_eq!((w.get(&id).status, w.get(&id).question), (Status::Running, None));

    // It has a notice of its own open, which is gone once it says that it is idle.
    let notice = "Auto mode can't check actions in this session and needs your choice";
    report(json!({ "hook_event_name": "Notification", "notification_type": "agent_needs_input", "message": notice }));
    let agent = w.get(&id);
    assert_eq!((agent.status, agent.question.as_deref()), (Status::WaitingApproval, Some(notice)));
    assert!(agent.waiting_since.is_some() && runtime_refuses_text(&w, &id));
    report(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Waits for you" }));
    assert_eq!((w.get(&id).status, w.get(&id).question), (Status::WaitingInput, None));
}

#[test]
#[ignore = "runs the real Claude Code"]
fn only_destructive_commands_ask_by_default() {
    let w = world(true);
    settings::update(&w.db, json!({ "permissions": "destructive" }).as_object().unwrap().clone()).unwrap();
    fs::create_dir(w.project.join("keep")).unwrap();
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<touch made.txt>");
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("made.txt").exists());
    assert!(w.decisions().is_empty(), "nobody was asked");

    w.assign(&id, "RUN<cd . && rm -r keep>");
    let request = w.request(&id);
    assert_eq!(request.detail, "cd . && rm -r keep");
    assert_eq!(request.title, "Delete a folder");
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("keep").exists());

    fs::write(w.project.join(".gitignore"), "*.db\n").unwrap();
    fs::write(w.project.join("dev.db"), "").unwrap();
    w.assign(&id, "RUN<F=dev.db; rm -f $F made.txt>");
    let request = w.request(&id);
    assert_eq!(request.title, "Delete a file that Git has no copy of");
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("dev.db").exists());

    fs::create_dir_all(w.project.join("node_modules/a")).unwrap();
    w.assign(&id, "RUN<rm -rf node_modules>");
    w.until(&id, "it is told", || w.get(&id).task.as_deref() == Some("RUN<rm -rf node_modules>"));
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("node_modules").exists());
    let asked = [decision("rejected", "approvals"), decision("rejected", "approvals")];
    assert_eq!(w.decisions(), asked, "what is installed again is not asked about");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn an_agent_runs_on_the_model_chosen_for_it() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    store::set_model(&w.db, &id, Some("haiku")).unwrap();
    assert!(w.sent_for(&id, "SAY<>").contains("\"model\":\"claude-haiku"));
    // Claude Code names it to its status line, which passes it on.
    w.until(&id, "the model is known", || w.get(&id).model_in_use.is_some());
    assert!(w.get(&id).model_in_use.unwrap().contains("Haiku"));

    store::set_model(&w.db, &id, Some("sonnet")).unwrap();
    assert!(w.get(&id).choice_waits, "it keeps its model until it is restarted");
    assert!(w.sent_for(&id, "Again SAY<>").contains("\"model\":\"claude-haiku"));
    w.runtime.stop(&id).unwrap();
    assert!(!w.get(&id).choice_waits);
    let sent = w.sent_for(&id, "And again SAY<>");
    assert!(sent.contains("\"model\":\"claude-sonnet") && sent.contains("Again SAY<>"), "the conversation goes on");
    w.until(&id, "the new model is known", || w.get(&id).model_in_use.is_some_and(|name| name.contains("Sonnet")));
}

#[test]
#[ignore = "runs the real Claude Code"]
fn an_agent_runs_on_the_version_and_effort_chosen_for_it() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    let in_use = |model: &str, effort: Option<&str>| {
        w.until(&id, "what it runs on is known", || {
            let agent = w.get(&id);
            agent.model_in_use.as_deref() == Some(model) && agent.effort_in_use.as_deref() == effort
        });
    };
    store::set_model(&w.db, &id, Some("claude-opus-5-5")).unwrap();
    store::set_effort(&w.db, &id, Some(Effort::Low)).unwrap();
    let sent = w.sent_for(&id, "SAY<>");
    assert!(sent.contains("\"model\":\"claude-opus-5-5\"") && sent.contains("\"effort\":\"low\""));
    in_use("Opus 5.5", Some("low"));

    store::set_effort(&w.db, &id, Some(Effort::Xhigh)).unwrap();
    assert!(w.get(&id).choice_waits, "it keeps its effort until it is restarted");
    w.runtime.stop(&id).unwrap();
    let sent = w.sent_for(&id, "Again SAY<>");
    assert!(sent.contains("\"model\":\"claude-opus-5-5\"") && sent.contains("\"effort\":\"xhigh\""));

    // A resumed conversation goes back to the account's default too, the account's own setting first.
    let account = w.get(&id).config_dir.join("settings.json");
    fs::write(&account, r#"{ "model": "claude-haiku-4-5" }"#).unwrap();
    store::set_model(&w.db, &id, None).unwrap();
    w.runtime.stop(&id).unwrap();
    assert!(w.sent_for(&id, "And again SAY<>").contains("\"model\":\"claude-haiku-4-5"));
    in_use("Haiku 4.5", None);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn only_a_person_changes_the_task() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    start(&w.db, &w.runtime, &id, false, None).unwrap();
    w.until(&id, "it is ready", || w.get(&id).activity.as_deref() == Some("Ready for instructions"));
    assert_eq!(w.get(&id).task, None);
    w.press(&id, "BACK<sleep 2; touch later.txt>");
    w.press(&id, "\r");
    w.runtime.decide(&w.request(&id).id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    w.until(&id, "the background command is done", || w.project.join("later.txt").exists());
    // Claude Code now tells Claude about it, as a message that nobody typed.
    thread::sleep(Duration::from_secs(3));
    let events = w.events();
    assert!(events.iter().any(|event| event.starts_with("agent.notified Background command")), "{events:#?}");
    assert_eq!(events.iter().filter(|event| event.starts_with("agent.instructed")).count(), 1);
    assert_eq!(w.get(&id).task.unwrap(), "BACK<sleep 2; touch later.txt>");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn an_agent_of_its_own_in_the_background_belongs_to_the_task() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    let review = format!("Review it {}", script(vec![Step::Think(Duration::from_secs(3))]));
    w.assign(&id, &format!("Go {}", script(vec![Step::Agent("Review the code", review), Step::Say("The review goes on")])));
    let waits = "Waits for its background agent (Review the code)";
    w.until(&id, "it waits", || w.get(&id).activity.as_deref() == Some(waits));
    assert_eq!(w.get(&id).status, Status::Running);
    w.until_status(&id, Status::Completed);
    let events = w.events();
    let place = |start: &str| events.iter().position(|event| event.starts_with(start)).unwrap();
    assert!(place("agent.notified Agent \"Review the code\" finished") < place("agent.completed"), "{events:#?}");
    assert_eq!(events.iter().filter(|event| event.starts_with("agent.completed")).count(), 1, "{events:#?}");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn attached_files_reach_claude_and_last_as_long_as_the_session() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    let desk = w.project.parent().unwrap().join("Desk top");
    fs::create_dir(&desk).unwrap();
    attachments::tests::picture(&desk.join("Shot 1.png"), 60, 40);
    fs::write(desk.join("notes.txt"), "SECRETWORD").unwrap();
    let files = [desk.join("Shot 1.png"), desk.join("notes.txt"), w.project.join("a.txt")].map(|path| w.hold(&path));
    fs::remove_dir_all(&desk).unwrap(); // A copy was taken at once.

    assign(&w.db, &w.runtime, &id, "What is this? SAY<>", &files).unwrap();
    w.until_status(&id, Status::Completed);
    let body = w.sent.lock().unwrap().iter().find(|body| body["tools"].as_array().is_some_and(|it| !it.is_empty())).unwrap().to_string();
    assert!(body.contains("image/png") && body.contains("SECRETWORD") && body.contains("original"), "{body}");
    assert!(body.contains("copies that are deleted when this session ends"));
    assert_eq!(w.get(&id).task.unwrap(), "What is this? SAY<>", "the files are no part of the task");
    let folder = w.runtime.attachments().folder(&id);
    let copies = || fs::read_dir(&folder).map(|files| files.count()).unwrap_or(0);
    assert_eq!(copies(), 2, "the project's own file is not copied");

    // It may read them again without asking, though it asks before everything else here. A long
    // task arrives as well, which Claude Code shows folded up.
    let again = format!("{}\nREAD<{}>", "A long task.\n".repeat(30), folder.join("notes.txt").display());
    let more = [w.project.join("a.txt")].map(|path| w.hold(&path));
    assign(&w.db, &w.runtime, &id, &again, &more).unwrap();
    w.until(&id, "it is told", || w.get(&id).task.as_deref() == Some(again.trim()));
    w.until_status(&id, Status::Completed);
    assert!(w.decisions().is_empty() && w.events().iter().any(|event| event.starts_with("tool.finished")), "{:#?}", w.events());

    // Into its prompt, for the person to write on.
    attachments::tests::picture(&w.project.join("b.png"), 60, 40);
    let typed = [w.project.join("b.png"), w.project.join("a.txt")].map(|path| w.hold(&path));
    let given = w.runtime.attachments().give(&typed, &id, &w.project).unwrap();
    w.runtime.type_files(&id, &given).unwrap();
    w.press(&id, "and this SAY<>");
    w.press(&id, "\r");
    w.until(&id, "it is told", || w.get(&id).task.is_some_and(|task| task.contains("and this SAY<>")));
    w.until_status(&id, Status::Completed);
    let last = w.sent.lock().unwrap().last().unwrap().to_string();
    assert!(last.contains("[Image #") && last.matches("image/png").count() == 2, "{last}");

    w.runtime.pause(&id).unwrap();
    assert_eq!(copies(), 2, "a restart goes on with them");
    start(&w.db, &w.runtime, &id, false, None).unwrap();
    w.until(&id, "it is ready", || w.get(&id).activity.as_deref() == Some("Ready for instructions"));
    w.runtime.stop(&id).unwrap();
    assert!(!folder.exists());
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_lost_connection_is_tried_again_and_the_person_can_stop_that() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "DROP<2>");
    w.until_status(&id, Status::Completed);
    let events = w.events();
    let count = |kind: &str| events.iter().filter(|event| event.starts_with(kind)).count();
    assert_eq!((count("agent.retrying"), count("agent.retried"), count("agent.error")), (2, 2, 0), "{events:#?}");
    assert_eq!(count("agent.instructed"), 1);
    assert_eq!(w.get(&id).task.unwrap(), "DROP<2>");

    let id = w.agent("a2", ExecutionMode::Shared);
    w.assign(&id, "DROP<99>");
    w.until(&id, "it waits", || w.get(&id).activity.is_some_and(|it| it.ends_with("Trying again in 1 seconds, 2 of 20")));
    w.runtime.type_keys(&id, "n").unwrap();
    assert_eq!(w.get(&id).status, Status::Failed);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(w.get(&id).status, Status::Failed);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_connection_that_stays_lost_is_given_up_after_twenty_tries() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "DROP<99>");
    for tries in ["10 of 20", "20 of 20"] {
        w.until(&id, tries, || w.get(&id).activity.is_some_and(|it| it.ends_with(tries)));
    }
    w.until_status(&id, Status::Failed);
    thread::sleep(Duration::from_millis(1500));
    let events = w.events();
    let count = |kind: &str| events.iter().filter(|event| event.starts_with(kind)).count();
    assert_eq!((count("agent.retrying"), count("agent.retried"), count("agent.error")), (20, 20, 1), "{events:#?}");
    assert!(w.get(&id).activity.unwrap().starts_with("Gave up after 20 tries"));
}

/// Has one without a project write a file in its folder and one outside of it.
pub(super) fn stays_in_its_own_folder(w: &World, inside: impl Fn(&Path) -> String) {
    const OUTSIDE: &str = "/Users/Shared/crewisle-test.md";
    settings::update(&w.db, json!({ "permissions": "destructive" }).as_object().unwrap().clone()).unwrap();
    let (id, folder) = w.agent_alone();
    let steps = vec![Step::Edit(inside(&folder), "# Plan"), Step::Edit(OUTSIDE.into(), "x"), Step::Run(format!("echo x >> {OUTSIDE}"))];
    w.assign(&id, &script(steps));
    let request = w.request(&id);
    assert!(fs::read_to_string(folder.join("Plan.md")).unwrap().starts_with("# Plan"), "nobody was asked about the folder or that");
    assert_eq!(request.title, format!("Write {OUTSIDE}"));
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until(&id, "it asks again", || w.runtime.approvals().iter().any(|it| it.title == "Change something outside its folder"));
    w.runtime.decide(&w.request(&id).id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(!Path::new(OUTSIDE).exists());
    let told = w.sent.lock().unwrap().iter().find(|body| has_tools(body)).unwrap().to_string();
    assert!(told.contains("# Your folder"), "{told}");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_task_without_a_project_begins_at_once_and_stays_in_its_folder() {
    stays_in_its_own_folder(&world(false), |folder| folder.join("Plan.md").display().to_string());
}

/// Has one without a project look at what another agent did, which nobody is asked about.
pub(super) fn sees_what_others_did(w: &World) {
    let other = w.agent("a2", ExecutionMode::Shared);
    w.assign(&other, "Tell me how the login works");
    w.until_status(&other, Status::Completed);
    let (id, _) = w.agent_alone();
    let looks = [("see_all_work", json!({})), ("look_at_agent", json!({ "agent": "agent a2" }))];
    w.assign(&id, &script(looks.map(|(tool, input)| Step::Crew(tool, input)).into()));
    w.until_status(&id, Status::Completed);
    let sent = w.sent.lock().unwrap();
    let told = sent.iter().rev().find(|body| has_tools(body)).unwrap().to_string();
    let parts = ["# Finished today: 1", "Agent a2 · project P: Tell me how the login works", "# The last 2 messages", "**To it, ", "**It said, "];
    for part in parts {
        assert!(told.contains(part), "{part} is not in {told}");
    }
}

#[test]
#[ignore = "runs the real Claude Code"]
fn one_without_a_project_sees_what_others_did() {
    sees_what_others_did(&world(true));
}

#[test]
#[ignore = "runs the real Claude Code"]
fn an_untrusted_folder_is_left_to_the_person() {
    let w = world(false);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "hello");
    w.until_status(&id, Status::WaitingInput);
    assert!(runtime_refuses_text(&w, &id));
    w.press(&id, "\r"); // Claude Code offers "No, exit" first.
    w.until_status(&id, Status::Failed);
    assert!(!w.get(&id).connected);
}

#[test]
#[ignore = "runs the real Claude Code"]
fn memory_is_shared_by_accounts_and_kept_within_projects() {
    let w = world(true);
    let one = w.agent("a1", ExecutionMode::Shared);
    let first = w.sent_for(&one, "Always answer in Georgian! NOTE<communication|Georgian|Wants answers in Georgian.|always answer in georgian>");
    assert!(!first.contains("# Memory\\n"), "nothing is remembered yet");
    // Claude Code connects to the tools in the background, so they may miss the first request.
    let offered = w.sent.lock().unwrap().last().unwrap().to_string();
    assert!(offered.contains("mcp__crewisle__remember") && offered.contains("keeps one memory for all agents"));
    w.sent_for(&one, "NOTE<decision|Stripe|Chosen for its reports.|>");
    w.sent_for(&one, "NOTE<workflow|Never ask|Wants no questions.|>");
    assert!(w.runtime.approvals().is_empty() && w.decisions().is_empty(), "remembering needs no permission");

    let two = w.agent("a2", ExecutionMode::Shared);
    let told = w.sent_for(&two, "SAY<>");
    assert!(told.contains("Georgian: Wants answers in Georgian.") && told.contains("Stripe: Chosen for its reports."), "{told}");
    assert!(told.contains("Always answer in Georgian! NOTE"), "what the other agent did");
    assert!(!told.contains("Never ask: Wants no questions."), "a guess is nothing to act on");
    let elsewhere = w.agent_in("q", "a1", ExecutionMode::Shared);
    let told = w.sent_for(&elsewhere, "SAY<>");
    assert!(told.contains("Georgian: Wants answers in Georgian.") && !told.contains("Stripe"), "{told}");

    let count = |text: &str, part: &str| text.matches(part).count();
    w.sent_for(&elsewhere, "NOTE<architecture|Astro|Pages are static.|>");
    w.sent_for(&two, "NOTE<known_issue|Slow start|Takes a minute.|>");
    let told = w.sent_for(&one, "SAY<>");
    assert!(told.contains("has changed") && told.contains("Takes a minute.") && !told.contains("Pages are static."));

    w.runtime.stop(&two).unwrap();
    let told = w.sent_for(&two, "Again SAY<>");
    assert_eq!(count(&told, "# Memory\\n"), 1, "a resumed conversation is not told everything again");
    let summary = "SELECT content FROM memory_entries WHERE layer = 'session' ORDER BY rowid LIMIT 1";
    let summary: String = w.db.lock().unwrap().query_row(summary, [], |row| row.get(0)).unwrap();
    assert!(summary.contains("“NOTE<decision|Stripe|Chosen for its reports.|>” Done. All done."), "{summary}");
}

/// Has an agent start a server, which has to be known as its own. If it `stays`, also when the agent is gone.
pub(super) fn starts_a_server(w: &World, id: &str, run: impl Fn(&str) -> String, stays: bool) {
    use crate::localhost::tests::{at, free_port, SERVER};
    let port = free_port();
    fs::write(w.project.join("server.js"), SERVER).unwrap();
    let node = environment::find("node").expect("Node is installed");
    fs::write(w.project.join("start.sh"), format!("{} '{}' server.js $1 {}", if stays { "nohup" } else { "exec" }, node.display(), if stays { ">/dev/null 2>&1 &" } else { "" })).unwrap();
    let task = run(&format!("sh start.sh {port}"));
    w.assign(id, &task);
    w.runtime.decide(&w.request(id).id, true, Via::App).unwrap();
    w.until(id, "the server listens", || at(port, &w.db, &w.runtime).is_some());
    let shown = || at(port, &w.db, &w.runtime).unwrap().0;
    let server = shown();
    let origin = json!({ "kind": "agent", "id": id, "name": "Agent a1", "provider": w.get(id).provider, "task": task, "isLeft": false });
    assert_eq!(server["origin"], origin, "{server:#}");
    assert_eq!((&server["name"], &server["command"]), (&json!("server.js"), &json!(format!("node server.js {port}"))));
    assert_eq!((&server["place"], &server["stop"]), (&json!({ "kind": "project", "id": "p", "name": "P" }), &json!("now")));
    w.until_status(id, Status::Completed);
    if stays {
        w.runtime.stop(id).unwrap();
        w.until(id, "it ends", || !w.get(id).connected);
        thread::sleep(Duration::from_secs(1));
        let server = shown();
        assert_eq!((&server["origin"]["isLeft"], &server["origin"]["name"]), (&json!(true), &json!("Agent a1")), "{server:#}");
    }
    at(port, &w.db, &w.runtime).unwrap().1();
    assert!(at(port, &w.db, &w.runtime).is_none());
}

#[test]
#[ignore = "runs the real Claude Code"]
fn a_server_that_an_agent_left_running_is_known_as_its_own() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    starts_a_server(&w, &id, |command| format!("RUN<{command}>"), true);
}

/// `steps` make a plan of two, begin with the first one, change the fifth line of a file, and are
/// through with both.
pub(super) fn tells_how_far_it_is(w: &World, steps: impl Fn(&Path) -> Vec<Step>) {
    let file = w.project.join("a.txt");
    fs::write(&file, "one\ntwo\nthree\nfour\nfive\nsix\n").unwrap();
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, &script(steps(&file)));
    let request = w.request(&id);
    let plan = |one: &str, two: &str| json!([{ "text": "Read it", "state": one }, { "text": "Change it", "state": two }]);
    let agent = w.get(&id);
    assert_eq!(json!(agent.steps), plan("doing", "waiting"));
    assert_eq!(json!(agent.writing), json!({ "path": "a.txt", "line": 5, "now": true }));

    w.runtime.decide(&request.id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(fs::read_to_string(&file).unwrap().contains("FIVE"));
    let agent = w.get(&id);
    assert_eq!(json!(agent.steps), plan("done", "done"));
    assert_eq!(json!(agent.writing), json!({ "path": "a.txt", "line": 5, "now": false }));

    w.assign(&id, "Something else");
    w.until(&id, "a plan that is done with is gone", || w.get(&id).steps.is_empty());
}

#[test]
#[ignore = "runs the real Claude Code"]
fn the_plan_and_the_place_of_writing_are_known() {
    tells_how_far_it_is(&world(true), |file| {
        let task = |name: &str| json!({ "subject": name, "description": name, "activeForm": name });
        let state = |id: &str, state: &str| json!({ "taskId": id, "status": state });
        vec![
            Step::Tool("ToolSearch", json!({ "query": "select:TaskCreate,TaskUpdate,TaskList" })),
            Step::Tool("TaskCreate", task("Read it")),
            Step::Tool("TaskCreate", task("Change it")),
            Step::Tool("TaskUpdate", state("1", "in_progress")),
            Step::Tool("Read", json!({ "file_path": file })),
            Step::Tool("Edit", json!({ "file_path": file, "old_string": "five", "new_string": "FIVE" })),
            Step::Tool("TaskUpdate", state("1", "completed")),
            Step::Tool("TaskUpdate", state("2", "completed")),
        ]
    });
}

/// A question without an agent reaches the model with nothing but its two texts.
pub(super) fn answers_without_an_agent(w: &World, provider: Provider) {
    let cli = Cli::locate(&w.db, provider).unwrap();
    let home = w.project.with_file_name("a1");
    let place = w.data_dir.questions();
    assert_eq!(cli.ask(&home, &place, "Write a message for a commit.", "Changes: +one").unwrap(), "All done.");
    let sent = w.sent.lock().unwrap();
    let body = sent.iter().map(Value::to_string).find(|body| body.contains("Changes: +one")).expect("it was asked");
    assert!(body.contains("Write a message for a commit."));
    assert!(!body.contains("crewisle"), "{body}");
    assert_eq!(fs::read_dir(&place).unwrap().count(), 0, "nothing is left behind");
}

#[test]
#[ignore = "runs the real Claude Code"]
fn claude_answers_a_question_without_an_agent() {
    let w = world(true);
    answers_without_an_agent(&w, Provider::Claude);
    let asked = w.sent.lock().unwrap().clone();
    let body = asked.iter().find(|body| body.to_string().contains("Changes: +one")).unwrap();
    assert!(!has_tools(body), "it can only answer");
    assert!(body["model"].as_str().unwrap().contains("haiku"), "{}", body["model"]);
}
