//! The agents that are running now. It turns what Claude Code and Codex report, and what the
//! terminal shows, into statuses, activity and permission requests.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use chrono::DateTime;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::oneshot;
use uuid::Uuid;

use super::{
    attachments::{self, Attachments},
    command::{Launch, Task},
    permissions, process_info,
    store::{self, Agent, Status},
    transcript::{self, News, Transcript},
};
use crate::{
    accounts::{self, limits},
    activity::{self, NewEvent},
    changes::Snapshots,
    cli::{self, Cli, Provider},
    database::{now, Db},
    error::{AppError, AppResult},
    events::{ACCOUNTS_CHANGED, ACTIVITY_APPENDED, AGENTS_CHANGED, APPROVALS_CHANGED, MEMORY_CHANGED},
    hooks::{self, describe},
    memory::{self, Layer, Scope},
    projects::worktree,
    redact::redact,
    settings::{self, Effort, Permissions},
    terminal::{Exit, Size, Terminal},
};

/// A tool says nothing until its first questions, such as trusting a folder, are answered.
/// After this long without a report, the terminal is where to look.
const SILENT_START: Duration = Duration::from_secs(4);
/// A rejection in the terminal arrives at once. An approval there is not reported at all.
const ANSWER_SETTLES: Duration = Duration::from_millis(700);
/// While it works, Claude Code redraws its terminal many times a second.
const INTERRUPT_SETTLES: Duration = Duration::from_millis(2500);
const INTERRUPT_QUIET: Duration = Duration::from_millis(1500);
/// Ctrl-C closes a question of Claude Code when it is pressed again within this time.
const CANCEL_AGAIN: Duration = Duration::from_millis(800);
const STOP_LIMIT: Duration = Duration::from_secs(8);
/// Both tools read a pasted text and the Return after it as separate events.
const PASTE_SETTLES: Duration = Duration::from_millis(150);
/// When the connection or the servers fail, which usually passes. The tool has tried a few
/// times by itself before it says so.
const RETRY_AFTER: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
const MAX_RETRIES: u32 = 20;
/// How long a task waits until its folder is remembered as it was. The tools give up on an answer
/// after 4 seconds, and then the agent would miss what else it is told.
const SNAPSHOT_LIMIT: Duration = Duration::from_secs(2);
const PASTE_START: &str = "\x1b[200~";
const GO_ON: &str = "The connection was lost and is back. See what is already done, don't do it again, and go on from there.";

type Notify = Box<dyn Fn(&'static str) + Send + Sync>;

#[derive(Clone)]
pub struct Runtime(Arc<Inner>);

struct Inner {
    db: Db,
    notify: Notify,
    port: OnceLock<u16>,
    /// The latest session of each agent. An ended one stays, so its output can still be read.
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    approvals: Mutex<Vec<Pending>>,
    attachments: Attachments,
    snapshots: Snapshots,
    /// Of the terminal that was looked at last. The next one starts with it, since a tool that
    /// is resized while it draws leaves traces.
    size: Mutex<Size>,
}

pub struct Session {
    id: String,
    agent_id: String,
    project_id: String,
    account_id: String,
    provider: Provider,
    cwd: String,
    started_at: String,
    /// What it was started with.
    model: Option<String>,
    effort: Option<Effort>,
    /// Whether to ask the person before a command that destroys something.
    guarded: bool,
    token: String,
    terminal: Arc<Terminal>,
    stopping: AtomicBool,
    /// It is stopped only to be started again, so what was attached stays.
    pausing: AtomicBool,
    /// Codex's record of the conversation, once it is known where that is.
    transcript: Mutex<Option<Transcript>>,
    live: Mutex<Live>,
}

impl Session {
    fn scope(&self) -> Scope<'_> {
        Scope { project_id: &self.project_id, agent_id: &self.agent_id, session_id: &self.id }
    }
}

struct Live {
    status: Status,
    /// The tool has reported in, so its prompt is open and typed text goes to it.
    ready: bool,
    /// What it waits with, apart from a permission request that is known here.
    question: Option<Question>,
    ended: bool,
    last_report: Instant,
    last_key: Option<Instant>,
    /// Something is typed into the prompt that has not been sent.
    draft: bool,
    /// How often in a row it was told to go on, and what it waits with now.
    retries: u32,
    retry: Option<Retry>,
    /// Whether Codex has a reviewer of its own judge what goes beyond the sandbox.
    reviewed: bool,
    /// What it asked in passing. Its turn goes on and ends without the answer.
    asked: Option<String>,
    /// The command that the person has just allowed, which Codex may ask about once more.
    allowed: Option<String>,
}

struct Retry {
    at: Instant,
    error: String,
}

/// Something that is answered in the agent's terminal.
struct Question {
    text: String,
    asked_at: String,
    /// The agent's until it is answered.
    status: Status,
    /// The tool that asks, if it is one for that.
    tool: Option<String>,
    /// The next instruction is the answer. Anything else has the keyboard for itself.
    in_prompt: bool,
    /// The person has chosen something in it.
    touched: bool,
    /// When Ctrl-C was pressed last.
    cancelled: Option<Instant>,
}

impl Question {
    fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            asked_at: now(),
            status: Status::WaitingInput,
            tool: None,
            in_prompt: false,
            touched: false,
            cancelled: None,
        }
    }

    fn of_tool(tool: &str, text: &str) -> Self {
        Self { tool: Some(tool.into()), ..Self::new(text) }
    }

    /// Whether a report means that it is answered. The agent's helpers, and other steps that it
    /// began at the same time, go on beside an open question.
    fn is_over(&self, hook: &str, tool: &str, of_helper: bool) -> bool {
        match hook {
            // A reminder about it.
            "Notification" => false,
            "SessionStart" | "PreToolUse" | "PermissionRequest" | "PermissionDenied" => {
                !of_helper && (self.tool.is_none() || self.touched)
            }
            "PostToolUse" | "PostToolUseFailure" => {
                !of_helper && (self.touched || self.tool.as_deref().is_none_or(|own| own == tool))
            }
            "UserPromptSubmit" => !of_helper,
            _ => true,
        }
    }

    /// Takes note of a key, and tells whether it closes the question without an answer. Claude
    /// Code does not report that.
    fn press(&mut self, keys: &str, at: Instant) -> bool {
        self.touched |= chooses(keys);
        let is_cancel = keys == "\x03";
        let again = is_cancel && self.cancelled.is_some_and(|before| at.duration_since(before) < CANCEL_AGAIN);
        self.cancelled = is_cancel.then_some(at);
        // Before the prompt is open it ends the tool, and a form of an MCP server ends by itself.
        (self.tool.is_some() || self.status == Status::WaitingApproval) && (keys == "\x1b" || again)
    }
}

/// What keeps an agent waiting for the person.
#[derive(Debug, Clone, PartialEq)]
pub struct Wait {
    /// When it is no permission request.
    pub question: Option<String>,
    pub since: String,
}

struct Pending {
    approval: Approval,
    session_id: String,
    input: Value,
    /// Codex itself has not asked. It may still do so, about the same command.
    is_early: bool,
    decide: oneshot::Sender<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    pub agent_id: String,
    pub tool: String,
    pub title: String,
    pub detail: String,
    /// The agent's own words about why, when the tool carries any.
    pub reason: Option<String>,
    pub created_at: String,
}

pub struct Start<'a> {
    /// Begins a new conversation instead of resuming the last one.
    pub fresh: bool,
    pub permissions: Permissions,
    pub task: Option<Task<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Via {
    App,
    Island,
    Terminal,
}

impl Via {
    fn as_str(self) -> &'static str {
        match self {
            Self::App => "approvals",
            Self::Island => "island",
            Self::Terminal => "terminal",
        }
    }
}

pub enum Reply {
    Received,
    /// Adds text to the conversation, for the agent to read.
    Context(String),
    /// Has Claude Code ask the person before it goes on, and says why.
    Ask(&'static str),
    Waiting { decision: oneshot::Receiver<bool>, open: OpenRequest },
    /// The person has said yes to this already.
    Allowed,
}

/// Lives as long as the tool keeps its permission request open.
pub struct OpenRequest {
    runtime: Runtime,
    approval_id: String,
}

impl Drop for OpenRequest {
    fn drop(&mut self) {
        self.runtime.hung_up(&self.approval_id);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For work that nobody waits for: the state on screen is right, only the record is not.
fn keep<T>(result: AppResult<T>) {
    if let Err(error) = result {
        eprintln!("Could not record an agent's state: {error}");
    }
}

impl Runtime {
    pub fn new(
        db: Db,
        attachments: PathBuf,
        snapshots: PathBuf,
        notify: impl Fn(&'static str) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Inner {
            db,
            notify: Box::new(notify),
            port: OnceLock::new(),
            sessions: Mutex::default(),
            approvals: Mutex::default(),
            attachments: Attachments::new(attachments),
            snapshots: Snapshots::new(snapshots),
            size: Mutex::default(),
        }))
    }

    /// Opens the hook server that agents report to.
    pub fn listen(&self) -> AppResult<()> {
        let port = hooks::serve(self.clone())?;
        let _ = self.0.port.set(port);
        Ok(())
    }

    /// Cleans up after a run that was cut off: no agent of it can be reached any more.
    pub fn recover(&self) -> AppResult<()> {
        let db = &self.0.db;
        for session in store::open_sessions(db)? {
            let leftover = match (session.pid, &session.pid_started_at) {
                (Some(pid), Some(start)) => process_info::end_leftover(pid, start),
                _ => false,
            };
            store::end_session(db, &session.id, "orphaned", None)?;
            let summary = if leftover {
                "Crewisle closed unexpectedly. The agent was still running without a terminal and was ended."
            } else {
                "The session was cut off when Crewisle closed unexpectedly"
            };
            activity::record(
                db,
                &NewEvent {
                    kind: "agent.disconnected",
                    summary,
                    project_id: Some(&session.project_id),
                    agent_id: Some(&session.agent_id),
                    session_id: Some(&session.id),
                    ..Default::default()
                },
            )?;
        }
        self.0.attachments.clear()?;
        store::settle_after_restart(db)
    }

    pub fn attachments(&self) -> &Attachments {
        &self.0.attachments
    }

    pub fn snapshots(&self) -> &Snapshots {
        &self.0.snapshots
    }

    /// Remembers how the agent's folder is before it begins a task, to tell later what it
    /// changed. In a huge folder this goes on while the agent is already reading.
    fn begin_changes(&self, session: &Arc<Session>) {
        let (done, wait) = mpsc::channel::<()>();
        let (runtime, session) = (self.clone(), session.clone());
        thread::spawn(move || {
            // A folder without Git has nothing to compare with, which is no failure.
            match runtime.0.snapshots.begin(&session.agent_id, Path::new(&session.cwd)) {
                Err(problem) if !problem.contains("not a git repository") => {
                    eprintln!("The start of a task could not be remembered: {problem}");
                }
                _ => {}
            }
            drop(done);
            runtime.changed(ACTIVITY_APPENDED);
        });
        let _ = wait.recv_timeout(SNAPSHOT_LIMIT);
    }

    pub(super) fn session(&self, agent_id: &str) -> Option<Arc<Session>> {
        lock(&self.0.sessions).get(agent_id).cloned()
    }

    fn running(&self, agent_id: &str) -> Option<Arc<Session>> {
        self.session(agent_id).filter(|session| !lock(&session.live).ended)
    }

    /// The model and effort chosen for a running agent when it was started.
    pub fn started_with(&self, agent_id: &str) -> Option<(Option<String>, Option<Effort>)> {
        self.running(agent_id).map(|session| (session.model.clone(), session.effort))
    }

    pub fn is_connected(&self, agent_id: &str) -> bool {
        self.running(agent_id).is_some()
    }

    /// The agents that wait for the person, by their ids. One that is only ready for its next
    /// task does not.
    pub fn waiting(&self) -> HashMap<String, Wait> {
        let mut waiting = HashMap::new();
        for approval in self.approvals() {
            waiting.entry(approval.agent_id).or_insert(Wait { question: None, since: approval.created_at });
        }
        for (agent_id, session) in lock(&self.0.sessions).iter() {
            let live = lock(&session.live);
            let Some(question) = live.question.as_ref().filter(|_| !live.ended) else { continue };
            let since = question.asked_at.clone();
            let wait = waiting.entry(agent_id.clone()).or_insert(Wait { question: None, since: since.clone() });
            wait.question = Some(question.text.clone());
            wait.since = since.min(std::mem::take(&mut wait.since));
        }
        waiting
    }

    pub fn is_retrying(&self, agent_id: &str) -> bool {
        self.running(agent_id).is_some_and(|session| lock(&session.live).retry.is_some())
    }

    pub fn connected_count(&self) -> usize {
        lock(&self.0.sessions).values().filter(|session| !lock(&session.live).ended).count()
    }

    /// The agent's terminal, which can still be read after its process has ended.
    pub fn terminal(&self, agent_id: &str) -> Option<Arc<Terminal>> {
        self.session(agent_id).map(|session| session.terminal.clone())
    }

    pub fn resize_terminal(&self, agent_id: &str, size: Size) -> AppResult<()> {
        if size.cols > 0 && size.rows > 0 {
            *lock(&self.0.size) = size;
        }
        self.terminal(agent_id).map_or(Ok(()), |terminal| terminal.resize(size))
    }

    /// Starts the tool for an agent. A resumed agent waits: nothing it did before is
    /// repeated unless the instruction asks for it.
    pub fn start(&self, cli: &Cli, agent: &Agent, start: Start) -> AppResult<()> {
        let port = *self.0.port.get().ok_or_else(|| AppError::Internal("The hook server is not running".into()))?;
        let folder = folder(agent)?;
        if !folder.is_dir() {
            return Err(AppError::Invalid(format!("{} was not found", folder.display())));
        }

        let session_id = Uuid::new_v4().to_string();
        let token = Uuid::new_v4().to_string();
        let url = format!("http://127.0.0.1:{port}");
        let conversation = agent.conversation.as_deref().filter(|_| !start.fresh);
        let command = Launch {
            cli,
            agent,
            folder: &folder,
            attachments: &self.0.attachments.folder(&agent.id),
            conversation,
            permissions: start.permissions,
            task: start.task,
            server: &url,
            session_id: &session_id,
            token: &token,
        }
        .command();

        // Held until the session is known, so that its first report finds it.
        let mut sessions = lock(&self.0.sessions);
        if sessions.get(&agent.id).is_some_and(|session| !lock(&session.live).ended) {
            return Err(AppError::Invalid(format!("{} is already running", agent.name)));
        }
        let (runtime, ended_id) = (self.clone(), agent.id.clone());
        let terminal = Terminal::spawn(command, *lock(&self.0.size), move |exit| runtime.ended(&ended_id, exit))?;
        let pid = terminal.pid();
        let session = Arc::new(Session {
            id: session_id,
            agent_id: agent.id.clone(),
            project_id: agent.project_id.clone(),
            account_id: agent.account_id.clone(),
            provider: agent.provider,
            started_at: now(),
            cwd: folder.to_string_lossy().into_owned(),
            model: agent.model.clone(),
            effort: agent.effort,
            guarded: start.permissions == Permissions::Destructive,
            token,
            terminal,
            stopping: AtomicBool::new(false),
            pausing: AtomicBool::new(false),
            transcript: Mutex::default(),
            live: Mutex::new(Live {
                status: Status::Starting,
                ready: false,
                question: None,
                ended: false,
                last_report: Instant::now(),
                last_key: None,
                draft: false,
                retries: 0,
                retry: None,
                reviewed: false,
                asked: None,
                allowed: None,
            }),
        });
        let pid_start = process_info::started_at(pid);
        let recorded = store::start_session(&self.0.db, &session.id, agent, pid, pid_start.as_deref());
        sessions.insert(agent.id.clone(), session.clone());
        drop(sessions);
        if let Err(error) = recorded {
            session.terminal.terminate(); // An agent that cannot be recorded must not run unseen.
            return Err(error);
        }

        let (kind, verb) = if conversation.is_some() { ("agent.resumed", "Resumed") } else { ("agent.started", "Started") };
        self.update(&session, Status::Starting, Some(&format!("Starting {}", agent.provider.tool())));
        self.event(&session, kind, &format!("{verb} with {}", agent.account_name), false);

        let runtime = self.clone();
        thread::spawn(move || {
            thread::sleep(SILENT_START);
            let question = format!("{} has a question in the terminal", session.provider.tool());
            let silent = {
                let mut live = lock(&session.live);
                let silent = !live.ready && !live.ended;
                if silent {
                    live.question = Some(Question::new(&question));
                }
                silent
            };
            if silent {
                runtime.update(&session, Status::WaitingInput, Some(&question));
                runtime.event(&session, "agent.question", &question, false);
            }
        });
        Ok(())
    }

    /// Ends an agent's process and waits until it is gone.
    pub fn stop(&self, agent_id: &str) -> AppResult<()> {
        let Some(session) = self.running(agent_id) else { return Ok(()) };
        session.stopping.store(true, Ordering::Relaxed);
        session.terminal.terminate();
        let deadline = Instant::now() + STOP_LIMIT;
        while !lock(&session.live).ended {
            if Instant::now() > deadline {
                return Err(AppError::Tool("The agent did not stop in time".into()));
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    /// Stops an agent that is started again at once.
    pub fn pause(&self, agent_id: &str) -> AppResult<()> {
        if let Some(session) = self.running(agent_id) {
            session.pausing.store(true, Ordering::Relaxed);
        }
        self.stop(agent_id)
    }

    /// Ends every agent, all at once. Used when the app quits.
    pub fn stop_all(&self) {
        let ids: Vec<_> = lock(&self.0.sessions).keys().cloned().collect();
        thread::scope(|scope| {
            for id in &ids {
                scope.spawn(move || keep(self.stop(id)));
            }
        });
    }

    /// Forgets an ended session's output, how its folder was, and what was attached if that is
    /// still there.
    pub fn forget(&self, agent_id: &str) {
        lock(&self.0.sessions).remove(agent_id);
        keep(self.0.snapshots.forget(agent_id).map_err(AppError::Internal));
        keep(self.0.attachments.clear_for(agent_id));
    }

    fn ended(&self, agent_id: &str, exit: Exit) {
        let Some(session) = self.session(agent_id) else { return };
        self.expire_requests(&session);
        if !session.pausing.load(Ordering::Relaxed) {
            keep(self.0.attachments.clear_for(agent_id));
        }
        let stopped = session.stopping.load(Ordering::Relaxed);
        let (reason, code) = match exit {
            _ if stopped => ("stopped", None),
            Exit::Code(0) => ("exited", Some(0)),
            Exit::Code(code) => ("crashed", Some(code)),
            Exit::Signal => ("crashed", None),
        };
        keep(store::end_session(&self.0.db, &session.id, reason, code));
        self.sum_up(&session);
        let before = lock(&session.live).status;
        let tool = session.provider.tool();
        let (status, kind, summary) = match (reason, code) {
            ("crashed", Some(code)) => (Status::Failed, "agent.failed", format!("{tool} ended with code {code}")),
            ("crashed", None) => (Status::Failed, "agent.failed", format!("{tool} was killed")),
            // Finished work stays finished when its session is closed.
            _ if before == Status::Completed => (before, "agent.stopped", "Session closed".into()),
            _ => (Status::Stopped, "agent.stopped", "Stopped".into()),
        };
        let shown = (status != Status::Completed).then_some(summary.as_str());
        self.update(&session, status, shown);
        self.event(&session, kind, &summary, false);
        lock(&session.live).ended = true;
        self.changed(AGENTS_CHANGED);
    }

    fn changed(&self, event: &'static str) {
        (self.0.notify)(event);
    }

    /// While an agent waits for the person, what goes on beside that does not hide it.
    fn update(&self, session: &Session, status: Status, activity: Option<&str>) {
        let waits = {
            let mut live = lock(&session.live);
            if live.ended {
                return;
            }
            let asks = || live.question.as_ref().map(|question| (question.status, question.text.clone()));
            let waits = if status == Status::Running { self.requested(session).or_else(asks) } else { None };
            live.status = waits.as_ref().map_or(status, |(status, _)| *status);
            waits
        };
        let (status, activity) = match &waits {
            Some((status, activity)) => (*status, Some(activity.as_str())),
            None => (status, activity),
        };
        keep(store::set_status(&self.0.db, &session.agent_id, status, activity));
        self.changed(AGENTS_CHANGED);
    }

    fn event(&self, session: &Session, kind: &str, summary: &str, inferred: bool) {
        keep(activity::record(
            &self.0.db,
            &NewEvent {
                kind,
                summary,
                inferred,
                project_id: Some(&session.project_id),
                agent_id: Some(&session.agent_id),
                session_id: Some(&session.id),
            },
        ));
        self.changed(ACTIVITY_APPENDED);
    }

    /// Refreshes what is remembered of the session.
    fn sum_up(&self, session: &Session) {
        let db = &self.0.db;
        if settings::load(db).is_ok_and(|settings| settings.learns(Layer::Session)) {
            keep(memory::sessions::record(db, &session.id));
            self.changed(MEMORY_CHANGED);
        }
    }

    /// Answers one message to the memory tools. Codex sends the first one as its prompt opens,
    /// which it tells no hook until something is written there.
    pub fn use_memory(&self, session: &Session, message: &Value) -> Option<Value> {
        if session.provider == Provider::Codex && message["method"] == "tools/list" {
            let first = {
                let mut live = lock(&session.live);
                let first = !std::mem::replace(&mut live.ready, true);
                if first {
                    live.question = None;
                }
                first
            };
            if first {
                self.update(session, Status::WaitingInput, Some("Ready for instructions"));
            }
        }
        let handled = memory::tools::handle(&self.0.db, &session.scope(), message);
        if let Some(change) = handled.change {
            self.event(session, "memory.changed", &change, false);
            self.changed(MEMORY_CHANGED);
        }
        handled.reply
    }

    /// The memory comes with the conversation. An agent works without it if it can't be read.
    fn tell(&self, text: AppResult<Option<String>>) -> Reply {
        match text {
            Ok(text) => text.map_or(Reply::Received, Reply::Context),
            Err(error) => {
                eprintln!("An agent could not be given its memory: {error}");
                Reply::Received
            }
        }
    }

    pub fn authenticate(&self, session_id: &str, token: &str) -> Option<Arc<Session>> {
        let sessions = lock(&self.0.sessions);
        sessions.values().find(|session| session.id == session_id && session.token == token).cloned()
    }

    /// Takes in what Claude Code tells its status line: the model and effort it uses, and how
    /// much of the account's limits is used.
    pub fn status(&self, session: &Session, payload: &Value) {
        let db = &self.0.db;
        let model = &payload["model"];
        if let Some(name) = model["display_name"].as_str().or(model["id"].as_str()).filter(|name| !name.is_empty()) {
            match store::set_in_use(db, &session.agent_id, name, payload["effort"]["level"].as_str()) {
                Ok(true) => self.changed(AGENTS_CHANGED),
                result => keep(result),
            }
        }
        let working = lock(&session.live).status == Status::Running;
        match limits::record(db, &session.account_id, &limits::of_claude(&payload["rate_limits"]), working) {
            Ok(true) => self.changed(ACCOUNTS_CHANGED),
            result => keep(result),
        }
    }

    /// Follows Codex's record of the conversation, which another can take the place of.
    fn follow(&self, session: &Arc<Session>, path: &Path) {
        {
            let mut transcript = lock(&session.transcript);
            if path.is_absolute() && transcript.as_ref().is_none_or(|it| it.path != path) {
                *transcript = Some(Transcript::new(path.into(), session.started_at.clone()));
                let (runtime, session, path) = (self.clone(), session.clone(), path.to_owned());
                thread::spawn(move || {
                    transcript::watch(&path, session.terminal.pid(), || runtime.catch_up(&session));
                });
            }
        }
        self.catch_up(session);
    }

    /// Takes in what was added to that record.
    fn catch_up(&self, session: &Arc<Session>) {
        // Held to the end, so that what is read first also counts first.
        let mut transcript = lock(&session.transcript);
        for news in transcript.as_mut().map(Transcript::news).unwrap_or_default() {
            let db = &self.0.db;
            match news {
                News::Turn { model, effort, reviewed } => {
                    lock(&session.live).reviewed = reviewed;
                    match store::set_in_use(db, &session.agent_id, &cli::model_name(&model), effort.as_deref()) {
                        Ok(true) => self.changed(AGENTS_CHANGED),
                        result => keep(result),
                    }
                }
                News::Limits(reported) => {
                    let limits = limits::record(db, &session.account_id, &limits::of_codex(&reported), true);
                    let plan = reported["plan_type"].as_str().map(|plan| accounts::set_plan(db, &session.account_id, plan));
                    let is_news = [Some(limits), plan].into_iter().flatten().map(|it| it.unwrap_or_else(|error| {
                        eprintln!("Could not record an account's limits: {error}");
                        false
                    }));
                    if is_news.fold(false, |any, one| any | one) {
                        self.changed(ACCOUNTS_CHANGED);
                    }
                }
                News::Failed { message, passes: true } => self.retry_later(session, &message),
                News::Failed { message, .. } => self.failed(session, &message),
            }
        }
    }

    /// Takes in one report from the tool.
    pub fn report(&self, session: &Arc<Session>, payload: &Value) -> Reply {
        let text = |key: &str| payload[key].as_str().unwrap_or_default();
        // Codex lets an agent have helpers, and each has a record of its own.
        let of_helper = payload["agent_id"].is_string();
        if session.provider == Provider::Codex && !of_helper {
            self.follow(session, Path::new(text("transcript_path")));
        }
        let (hook, tool, input) = (text("hook_event_name"), text("tool_name"), &payload["tool_input"]);
        let first = {
            let mut live = lock(&session.live);
            live.last_report = Instant::now();
            live.question.take_if(|question| question.is_over(hook, tool, of_helper));
            !std::mem::replace(&mut live.ready, true)
        };
        // Looking something up or noting it is no step of the work.
        if hook != "PermissionRequest" && memory::tools::is_own(tool) {
            return Reply::Received;
        }
        // Before the conversation is recorded, which would make it look like one to go on with.
        let told = (hook == "SessionStart")
            .then(|| memory::context::at_start(&self.0.db, &session.scope(), text("session_id"), text("source")));
        if first || matches!(hook, "SessionStart" | "UserPromptSubmit") {
            keep(store::set_conversation(&self.0.db, &session.id, text("session_id")));
        }

        match hook {
            "SessionStart" => {
                // With an instruction the prompt follows at once. Without one, this is it. It
                // takes a detour through a command, so work may already have been reported.
                let is_open = {
                    let live = lock(&session.live);
                    live.question.is_none() && !matches!(live.status, Status::Running | Status::WaitingApproval)
                };
                if is_open {
                    self.update(session, Status::WaitingInput, Some("Ready for instructions"));
                }
                return told.map_or(Reply::Received, |told| self.tell(told));
            }
            "UserPromptSubmit" if of_helper => {}
            "UserPromptSubmit" => {
                // A word to an agent in the middle of its work belongs to the same task.
                let is_new = !matches!(lock(&session.live).status, Status::Running | Status::WaitingApproval);
                self.expire_requests(session);
                let prompt = text("prompt");
                let retries = {
                    let mut live = lock(&session.live);
                    (live.draft, live.retry, live.asked, live.allowed) = (false, None, None, None);
                    if prompt != GO_ON {
                        live.retries = 0;
                    }
                    live.retries
                };
                if prompt == GO_ON {
                    self.update(session, Status::Running, Some("Working"));
                    self.event(session, "agent.retried", &format!("Told to go on, {retries} of {MAX_RETRIES}"), false);
                } else if let Some(notice) = describe::notice(prompt).map(describe::short) {
                    self.update(session, Status::Running, Some(&notice));
                    self.event(session, "agent.notified", &notice, false);
                } else {
                    if is_new {
                        self.begin_changes(session);
                    }
                    let words = attachments::words(prompt);
                    keep(store::set_task(&self.0.db, &session.agent_id, &words));
                    self.update(session, Status::Running, Some("Working"));
                    self.event(session, "agent.instructed", &describe::short(&words), false);
                    let note = self.0.attachments.note(&session.agent_id, prompt);
                    let changes = memory::context::at_prompt(&self.0.db, &session.scope());
                    return self.tell(changes.map(|changes| match (note, changes) {
                        (Some(note), Some(changes)) => Some(format!("{note}\n\n{changes}")),
                        (note, changes) => note.or(changes),
                    }));
                }
            }
            "PreToolUse" if describe::is_question(tool) => {
                let question = describe::activity(tool, input, &session.cwd);
                self.ask(session, Question::of_tool(tool, &question));
                self.event(session, "agent.question", &question, false);
            }
            "PreToolUse" if describe::is_question_aside(tool) => {
                let question = describe::activity(tool, input, &session.cwd);
                self.update(session, Status::Running, Some(&question));
                self.event(session, "agent.question", &question, false);
                lock(&session.live).asked = Some(question);
            }
            "PostToolUse" if describe::is_question_aside(tool) => {}
            "PreToolUse" => {
                self.update(session, Status::Running, Some(&describe::activity(tool, input, &session.cwd)));
                match (destroys(session, tool, payload), session.provider) {
                    (Some(what), Provider::Claude) => return Reply::Ask(what),
                    // Codex can't be told to ask, but it waits for the answer to this.
                    (Some(_), Provider::Codex) => return self.request(session, tool, payload),
                    (None, _) => {}
                }
            }
            "PermissionRequest" if session.provider == Provider::Codex => {
                let command = input["command"].as_str().unwrap_or_default();
                let (reviewed, allowed) = {
                    let mut live = lock(&session.live);
                    (live.reviewed, live.allowed.take_if(|allowed| allowed == command).is_some())
                };
                if allowed {
                    return Reply::Allowed;
                }
                if !reviewed {
                    return self.request(session, tool, payload);
                }
            }
            "PermissionRequest" => return self.request(session, tool, payload),
            "PostToolUse" | "PostToolUseFailure" => {
                self.answered_in_terminal(session, |pending| pending.approval.tool == tool && pending.input == *input);
                let activity = describe::activity(tool, input, &session.cwd);
                let (kind, summary) = match describe::answer(tool, input) {
                    _ if hook == "PostToolUseFailure" => ("tool.failed", activity),
                    Some(answer) => ("agent.answered", answer),
                    None if describe::edits_files(tool) => ("file.edited", activity),
                    None => ("tool.finished", activity),
                };
                self.update(session, Status::Running, Some(&summary));
                self.event(session, kind, &summary, false);
            }
            // Auto mode's safety check refused. The agent is told why and goes on without it.
            "PermissionDenied" => {
                let summary = format!("Blocked as unsafe. {}", describe::activity(tool, input, &session.cwd));
                self.update(session, Status::Running, Some(&summary));
                self.event(session, "tool.blocked", &summary, false);
            }
            "Notification" => match text("notification_type") {
                // Sent when a prompt has been open for a while. Without a request here, the
                // terminal has one that Crewisle took for answered.
                "permission_prompt" if !self.has_request(session) && lock(&session.live).question.is_none() => {
                    let question = "Asks for permission in the terminal";
                    self.ask(session, Question { status: Status::WaitingApproval, ..Question::new(question) });
                    self.event(session, "agent.question", question, false);
                }
                "idle_prompt" if lock(&session.live).status == Status::Running => {
                    self.update(session, Status::WaitingInput, Some(text("message")));
                }
                "elicitation_dialog" => {
                    self.ask(session, Question::new(text("message")));
                    self.event(session, "agent.question", text("message"), false);
                }
                _ => {}
            },
            "Stop" => {
                self.expire_requests(session);
                lock(&session.live).retries = 0;
                keep(store::finish_task(&self.0.db, &session.agent_id, true, text("last_assistant_message")));
                let message = describe::short(text("last_assistant_message"));
                let summary = if message.is_empty() { "Finished" } else { &message };
                let asked = lock(&session.live).asked.take();
                match &asked {
                    Some(question) => self.ask(session, Question { in_prompt: true, ..Question::new(question) }),
                    None => self.update(session, Status::Completed, Some(summary)),
                }
                self.event(session, "agent.completed", summary, false);
                self.sum_up(session);
            }
            "StopFailure" => {
                self.expire_requests(session);
                let error = [text("error"), text("last_assistant_message"), "Claude Code reported an error"];
                let (kind, message) = (error[0], error.into_iter().skip(1).find(|it| !it.is_empty()).unwrap_or_default());
                // The other kinds, such as a used up limit or a sign-in that has ended, stay.
                if kind == "server_error" {
                    self.retry_later(session, message);
                } else {
                    self.failed(session, message);
                }
            }
            // Only Codex says so. Whoever does that to a request does not want it.
            "Interrupt" => {
                while let Some(pending) = self.take_request(|pending| pending.session_id == session.id) {
                    self.settle(&pending.approval, "rejected", Some(Via::Terminal), false);
                }
                self.update(session, Status::WaitingInput, Some("Interrupted"));
                self.event(session, "agent.interrupted", "Interrupted in the terminal", false);
            }
            _ => {}
        }
        Reply::Received
    }

    fn failed(&self, session: &Session, error: &str) {
        let summary = describe::short(error);
        self.update(session, Status::Failed, Some(&summary));
        keep(store::finish_task(&self.0.db, &session.agent_id, false, &summary));
        self.event(session, "agent.error", &summary, false);
        self.sum_up(session);
    }

    /// Has the agent go on in a moment, in the same conversation. It is told to look at what is
    /// done first, because the lost answer may have been acted on.
    fn retry_later(&self, session: &Arc<Session>, error: &str) {
        let at = Instant::now();
        let retries = {
            let mut live = lock(&session.live);
            if live.retries < MAX_RETRIES {
                live.retries += 1;
                live.retry = Some(Retry { at, error: error.into() });
                Some(live.retries)
            } else {
                None
            }
        };
        let Some(retries) = retries else {
            return self.failed(session, &format!("Gave up after {MAX_RETRIES} tries. {error}"));
        };
        let plan = format!("Trying again in {} seconds, {retries} of {MAX_RETRIES}", RETRY_AFTER.as_secs());
        self.update(session, Status::Running, Some(&format!("No answer from {}. {plan}", session.provider.name())));
        self.event(session, "agent.retrying", &describe::short(&format!("{plan}. {error}")), false);

        let (runtime, session) = (self.clone(), session.clone());
        thread::spawn(move || {
            thread::sleep(RETRY_AFTER);
            let (retry, draft) = {
                let mut live = lock(&session.live);
                (live.retry.take_if(|retry| retry.at == at), live.draft)
            };
            // Meanwhile it can have ended, or got other words.
            let Some(retry) = retry.filter(|_| runtime.is_connected(&session.agent_id)) else { return };
            // What the person has begun to type would be sent along.
            if draft || runtime.instruct(&session.agent_id, GO_ON, &[]).is_err() {
                runtime.failed(&session, &retry.error);
            }
        });
    }

    fn ask(&self, session: &Session, mut question: Question) {
        let (status, text) = (question.status, question.text.clone());
        {
            let mut live = lock(&session.live);
            // A tool that asks is reported twice, and it waits since the first time.
            if let Some(open) = live.question.take().filter(|open| open.text == text) {
                question.asked_at = open.asked_at;
            }
            live.question = Some(question);
        }
        self.update(session, status, Some(&text));
    }

    /// Takes away the question that was asked then, if it is still open.
    fn close_question(&self, session: &Session, asked_at: &str) -> bool {
        lock(&session.live).question.take_if(|question| question.asked_at == asked_at).is_some()
    }

    fn request(&self, session: &Arc<Session>, tool: &str, payload: &Value) -> Reply {
        let input = &payload["tool_input"];
        if describe::is_question(tool) {
            // Allowing it from here would skip the question, so it stays in the terminal.
            self.ask(session, Question::of_tool(tool, &describe::activity(tool, input, &session.cwd)));
            return Reply::Received;
        }
        let described = describe::request(tool, input, &session.cwd);
        let approval = Approval {
            id: Uuid::new_v4().to_string(),
            agent_id: session.agent_id.clone(),
            tool: tool.into(),
            title: destroys(session, tool, payload).map_or(described.title, str::to_owned),
            detail: described.detail,
            reason: input["description"].as_str().map(str::to_owned),
            created_at: now(),
        };
        let stored = json!({ "title": approval.title, "detail": redact(&describe::short(&approval.detail)) });
        keep(store::insert_approval(&self.0.db, &approval.id, &session.agent_id, &session.id, tool, &stored));
        let summary = describe::activity(tool, input, &session.cwd);

        let (decide, decision) = oneshot::channel();
        let open = OpenRequest { runtime: self.clone(), approval_id: approval.id.clone() };
        let is_early = payload["hook_event_name"] == "PreToolUse";
        let pending = Pending { approval, session_id: session.id.clone(), input: input.clone(), is_early, decide };
        lock(&self.0.approvals).push(pending);
        self.update(session, Status::WaitingApproval, Some(&summary));
        self.event(session, "approval.requested", &format!("Asked for permission. {summary}"), false);
        self.changed(APPROVALS_CHANGED);
        Reply::Waiting { decision, open }
    }

    pub fn approvals(&self) -> Vec<Approval> {
        lock(&self.0.approvals).iter().map(|pending| pending.approval.clone()).collect()
    }

    /// Gives the person's answer to the tool. A prompt of its own then closes.
    pub fn decide(&self, approval_id: &str, approve: bool, via: Via) -> AppResult<()> {
        let too_late = || AppError::Invalid("This request was already answered".into());
        let pending = self.take_request(|pending| pending.approval.id == approval_id).ok_or_else(too_late)?;
        if let Some(session) = self.session(&pending.approval.agent_id).filter(|_| approve && pending.is_early) {
            lock(&session.live).allowed = pending.input["command"].as_str().map(str::to_owned);
        }
        if pending.decide.send(approve).is_err() {
            self.settle(&pending.approval, "expired", None, false);
            return Err(too_late());
        }
        self.settle(&pending.approval, if approve { "approved" } else { "rejected" }, Some(via), false);
        Ok(())
    }

    fn take_request(&self, wanted: impl Fn(&Pending) -> bool) -> Option<Pending> {
        let mut approvals = lock(&self.0.approvals);
        let index = approvals.iter().position(wanted)?;
        Some(approvals.remove(index))
    }

    fn has_request(&self, session: &Session) -> bool {
        lock(&self.0.approvals).iter().any(|pending| pending.session_id == session.id)
    }

    /// What the first open request is for.
    fn requested(&self, session: &Session) -> Option<(Status, String)> {
        let approvals = lock(&self.0.approvals);
        let pending = approvals.iter().find(|pending| pending.session_id == session.id)?;
        Some((Status::WaitingApproval, describe::activity(&pending.approval.tool, &pending.input, &session.cwd)))
    }

    fn settle(&self, approval: &Approval, status: &str, via: Option<Via>, inferred: bool) {
        keep(store::settle_approval(&self.0.db, &approval.id, status, via.map(Via::as_str)));
        if let Some(session) = self.session(&approval.agent_id) {
            if let Some(via) = via {
                let verb = if status == "approved" { "Approved" } else { "Rejected" };
                let place = if via == Via::Terminal { " in the terminal" } else { "" };
                let what = describe::short(&format!("{verb}{place}. {} {}", approval.title, approval.detail));
                self.event(&session, "approval.decided", &what, inferred);
            }
            if !self.has_request(&session) {
                // Rejecting in the terminal also ends the turn. Rejecting from here does not.
                let stopped = status == "rejected" && via == Some(Via::Terminal);
                if stopped {
                    lock(&session.live).question = None;
                }
                let status = if stopped { Status::WaitingInput } else { Status::Running };
                self.update(&session, status, None);
            }
        }
        self.changed(APPROVALS_CHANGED);
    }

    /// Requests that can no longer be answered, because the agent went on or ended.
    fn expire_requests(&self, session: &Session) {
        while let Some(pending) = self.take_request(|pending| pending.session_id == session.id) {
            self.settle(&pending.approval, "expired", None, false);
        }
    }

    fn answered_in_terminal(&self, session: &Session, wanted: impl Fn(&Pending) -> bool) {
        if let Some(pending) = self.take_request(|it| it.session_id == session.id && wanted(it)) {
            self.settle(&pending.approval, "approved", Some(Via::Terminal), false);
        }
    }

    /// The tool closed a request that was still open here.
    fn hung_up(&self, approval_id: &str) {
        let Some(pending) = self.take_request(|pending| pending.approval.id == approval_id) else { return };
        let typed = self.session(&pending.approval.agent_id).and_then(|session| lock(&session.live).last_key);
        if typed.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) {
            self.settle(&pending.approval, "rejected", Some(Via::Terminal), false);
        } else {
            self.settle(&pending.approval, "expired", None, false);
        }
    }

    /// Passes keys on to the agent, and watches for the two answers Claude Code does not
    /// report: an approval given in the terminal, and an interruption. Codex reports both.
    pub fn type_keys(&self, agent_id: &str, keys: &str) -> AppResult<()> {
        let session = self.running(agent_id).ok_or_else(not_running)?;
        let pressed = Instant::now();
        // A terminal also reports things by itself, such as that it has the focus.
        let is_text = keys.starts_with(PASTE_START) || keys.starts_with(|c: char| !c.is_control());
        let (status, question, given_up) = {
            let mut live = lock(&session.live);
            live.last_key = Some(pressed);
            let question = live.question.as_mut().map(|question| (question.press(keys, pressed), question.asked_at.clone()));
            let in_prompt = live.question.as_ref().is_none_or(|question| question.in_prompt);
            if matches!(keys, "\r" | "\x03" | "\x15") {
                live.draft = false;
            } else if is_text && in_prompt && live.status != Status::WaitingApproval {
                live.draft = true;
            }
            // The person takes over.
            let given_up = if is_text || matches!(keys, "\x1b" | "\x03") { live.retry.take() } else { None };
            (live.status, question, given_up)
        };
        session.terminal.write(keys.as_bytes())?;
        if let Some(retry) = given_up {
            self.failed(&session, &retry.error);
            return Ok(());
        }
        if session.provider == Provider::Codex {
            return Ok(());
        }

        let interrupts = matches!(keys, "\x1b" | "\x03");
        let runtime = self.clone();
        if status == Status::WaitingApproval && chooses(keys) {
            let open = lock(&self.0.approvals).iter().find(|it| it.session_id == session.id).map(|it| it.approval.id.clone());
            thread::spawn(move || {
                thread::sleep(ANSWER_SETTLES);
                if let Some(approval_id) = open {
                    if let Some(pending) = runtime.take_request(|pending| pending.approval.id == approval_id) {
                        runtime.settle(&pending.approval, "approved", Some(Via::Terminal), true);
                    }
                } else if question.is_some_and(|(_, asked_at)| runtime.close_question(&session, &asked_at)) {
                    runtime.update(&session, Status::Running, Some("Working"));
                }
            });
        } else if let Some((true, asked_at)) = question {
            thread::spawn(move || {
                thread::sleep(ANSWER_SETTLES);
                if runtime.close_question(&session, &asked_at) {
                    runtime.update(&session, Status::WaitingInput, Some("Interrupted"));
                    runtime.event(&session, "agent.interrupted", "Interrupted in the terminal", true);
                }
            });
        } else if status == Status::Running && interrupts {
            thread::spawn(move || {
                thread::sleep(INTERRUPT_SETTLES);
                let idle = {
                    let live = lock(&session.live);
                    live.status == Status::Running && live.last_report < pressed
                };
                if idle && session.terminal.quiet_for() > INTERRUPT_QUIET {
                    runtime.update(&session, Status::WaitingInput, Some("Interrupted"));
                    runtime.event(&session, "agent.interrupted", "Interrupted in the terminal", true);
                }
            });
        }
        Ok(())
    }

    /// Types an instruction into a running agent's prompt. It is refused while anything else
    /// has the keyboard, since the text would answer that instead.
    pub fn instruct(&self, agent_id: &str, instruction: &str, files: &[PathBuf]) -> AppResult<()> {
        let session = self.with_open_prompt(agent_id)?;
        if session.provider == Provider::Codex {
            for picture in files.iter().filter(|file| attachments::is_picture(file)) {
                paste(&session, &quoted(picture))?;
            }
            paste(&session, &attachments::instruction(instruction, &attachments::without_pictures(files)))?;
        } else {
            paste(&session, &attachments::instruction(instruction, files))?;
        }
        session.terminal.write(b"\r")
    }

    /// Puts files into a running agent's prompt and sends nothing. The tool takes in a picture
    /// whose path is pasted by itself.
    pub fn type_files(&self, agent_id: &str, files: &[PathBuf]) -> AppResult<()> {
        let session = self.with_open_prompt(agent_id)?;
        for file in files {
            if attachments::is_picture(file) {
                let is_codex = session.provider == Provider::Codex;
                paste(&session, &if is_codex { quoted(file) } else { file.to_string_lossy().into_owned() })?;
            } else {
                paste(&session, &format!("{} ", attachments::mention(file)))?;
            }
        }
        lock(&session.live).draft = true;
        Ok(())
    }

    fn with_open_prompt(&self, agent_id: &str) -> AppResult<Arc<Session>> {
        let session = self.running(agent_id).ok_or_else(not_running)?;
        let busy = {
            let live = lock(&session.live);
            let asks = live.question.as_ref().is_some_and(|question| !question.in_prompt);
            !live.ready || asks || live.status == Status::WaitingApproval
        };
        if busy {
            let name = session.provider.name();
            return Err(AppError::Invalid(format!("Answer {name}'s question in the terminal first")));
        }
        Ok(session)
    }
}

/// Whether a key picks an answer in Claude Code's own prompts.
fn chooses(keys: &str) -> bool {
    keys == "\r" || (keys.len() == 1 && keys.as_bytes()[0].is_ascii_digit())
}

fn paste(session: &Session, text: &str) -> AppResult<()> {
    session.terminal.write(format!("{PASTE_START}{}\x1b[201~", typeable(text)).as_bytes())?;
    thread::sleep(PASTE_SETTLES);
    Ok(())
}

/// A path the way Codex takes one that is pasted: as a shell does.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// Where an agent works.
pub fn folder(agent: &Agent) -> AppResult<PathBuf> {
    match &agent.worktree_path {
        Some(root) => worktree::folder(&agent.project_path, root),
        None => Ok(agent.project_path.clone()),
    }
}

/// What a tool call would destroy, for an agent that has to ask before that.
fn destroys(session: &Session, tool: &str, payload: &Value) -> Option<&'static str> {
    let command = payload["tool_input"]["command"].as_str().filter(|_| session.guarded && matches!(tool, "Bash" | "Monitor"))?;
    // Where the agent's shell is now, which it can change.
    let folder = Path::new(payload["cwd"].as_str().unwrap_or(&session.cwd));
    let since = DateTime::parse_from_rfc3339(&session.started_at).map_or_else(|_| SystemTime::now(), SystemTime::from);
    permissions::destroys(command, folder, since)
}

fn not_running() -> AppError {
    AppError::Invalid("This agent is not running".into())
}

/// Leaves out control characters, which could end the paste early and act as keys.
fn typeable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

#[cfg(test)]
mod tests {
    use super::typeable;

    #[test]
    fn instructions_cannot_press_keys() {
        assert_eq!(typeable("fix\nthe \x1b[201~\rbug\x03 ახლა"), "fix\nthe [201~bug ახლა");
    }
}
