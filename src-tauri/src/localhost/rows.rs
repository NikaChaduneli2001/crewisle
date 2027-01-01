//! Makes one entry of each program that listens, with what belongs to it and where it comes from.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use chrono::{SecondsFormat, TimeDelta, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::{
    docker::{self, Container},
    names,
    ports::{self, Listeners, Port},
    processes::{self, Processes, Start},
    Point,
};
use crate::{
    agents::process_info,
    cli::Provider,
    database::Database,
    error::AppResult,
    hooks,
};

/// Run a command for someone else and end with it, besides shells and runners such as Node.
const WRAPPERS: [&str; 34] = [
    "npm", "npx", "pnpm", "pnpx", "yarn", "bunx", "turbo", "nx", "lerna", "tsx", "ts-node", "nodemon", "concurrently",
    "make", "gmake", "just", "task", "go", "cargo", "uv", "poetry", "pipenv", "bundle", "foreman", "overmind", "hivemind",
    "air", "watchexec", "entr", "dotenv", "doppler", "direnv", "env", "caffeinate",
];
/// Run what was typed in them, and much else besides.
const HOSTS: [&str; 8] = ["tmux", "screen", "zellij", "login", "sshd", "sshd-session", "mosh-server", "launchd"];
/// The port on which a debugger reaches Node. It comes along with the one that matters.
const DEBUG_PORTS: std::ops::RangeInclusive<u16> = 9229..=9239;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    /// The first one is what it is known by.
    pub ports: Vec<u16>,
    /// It can be reached from other devices too.
    pub is_open: bool,
    pub connections: usize,
    pub name: String,
    /// What was written to start it.
    pub command: String,
    /// What listens, if that is not the command itself.
    pub program: Option<String>,
    pub pid: Option<u32>,
    pub processes: usize,
    pub place: Place,
    pub folder: Option<String>,
    /// The folder within that of its place.
    pub inner: Option<String>,
    pub origin: Origin,
    pub started_at: Option<String>,
    /// Of one core, in percent. Nothing until it was looked at twice.
    pub cpu: Option<f64>,
    pub memory: u64,
    pub curve: Vec<Point>,
    /// Whether a browser may have something to show for it.
    pub opens: bool,
    pub stop: Stop,
}

/// What it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Place {
    Project { id: String, name: String },
    /// One that Crewisle knows nothing of.
    Folder { name: String },
    /// Apps and services, which work in no folder of the person.
    Programs,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Origin {
    Agent {
        /// Nothing if it is no longer there to be opened.
        id: Option<String>,
        name: String,
        provider: Option<Provider>,
        /// What it worked on then.
        task: Option<String>,
        /// It is not running any more, but this still is.
        is_left: bool,
    },
    /// A terminal of the person's own in Crewisle, in the folder of an agent.
    Terminal { agent_id: Option<String> },
    /// Claude Code or Codex, but not as an agent of Crewisle.
    Tool { provider: Provider, app: Option<String> },
    App {
        name: String,
        /// It no longer belongs to it.
        is_over: bool,
    },
    /// An app that was opened as such.
    Itself,
    Docker { image: String },
    Service { name: String },
    Crewisle,
    System,
    Unknown,
}

/// What ending it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stop {
    /// It was started in Crewisle, so nobody is surprised.
    Now,
    Ask,
    /// It holds data.
    Data,
    /// It is an app, which is quit.
    Quit,
    Service,
    Container,
    /// The agent itself, Crewisle or a part of macOS.
    Never,
}

/// How it is ended.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// Each process with when it started, the one that started the others first.
    Processes(Vec<(u32, String)>),
    App(u32),
    Service(String),
    Container(String),
    Never,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub server: Server,
    /// The processes that it consists of.
    pub members: Vec<u32>,
    pub end: End,
}

/// What can be seen of a process from close by.
#[derive(Debug, Default)]
pub struct Detail {
    pub program: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub start: Start,
}

/// What macOS says at one moment.
pub struct Mac {
    pub listeners: Listeners,
    pub processes: Processes,
    /// Of those that listen and of those that they come from.
    pub details: HashMap<u32, Detail>,
}

impl Mac {
    pub fn now() -> AppResult<Self> {
        // At the same time, as each takes a moment.
        let listeners = std::thread::spawn(ports::listeners);
        let processes = Processes::now()?;
        let listeners = listeners.join().unwrap_or_else(|_| Ok(Listeners::new()))?;
        let mut details = HashMap::new();
        for pid in listeners.keys().flat_map(|pid| [vec![*pid], processes.ancestors(*pid)].concat()) {
            details.entry(pid).or_insert_with(|| Detail {
                program: processes::program(pid),
                folder: processes::folder(pid),
                // Of those of others only the line is known.
                start: Start::of(pid).or_else(|| Some(Start::listed(&processes.get(pid)?.line))).unwrap_or_default(),
            });
        }
        Ok(Self { listeners, processes, details })
    }

    pub fn has_docker(&self) -> bool {
        self.listeners.keys().any(|pid| self.is_docker(*pid))
    }

    fn is_docker(&self, pid: u32) -> bool {
        self.processes.get(pid).is_some_and(|process| docker::is_it(&process.line))
    }

    fn arguments(&self, pid: u32) -> &[String] {
        self.details.get(&pid).map_or(&[], |detail| &detail.start.arguments)
    }

    fn program(&self, pid: u32) -> Option<&Path> {
        self.details.get(&pid)?.program.as_deref()
    }

    fn app(&self, pid: u32) -> Option<PathBuf> {
        names::app(self.program(pid)?)
    }

    fn is_system(&self, pid: u32) -> bool {
        let within = |folder: &str| self.program(pid).is_some_and(|path| path.starts_with(folder));
        ["/System", "/usr/libexec", "/usr/sbin", "/sbin"].into_iter().any(within)
    }

    /// Whether it is Claude Code or Codex.
    fn tool(&self, pid: u32) -> Option<Provider> {
        let arguments = self.arguments(pid);
        let named = |name: &str| names::program(arguments) == name || names::plain(arguments, None) == name;
        let within = |part: &str| {
            let first = arguments.iter().take(2).any(|word| word.contains(part));
            first || self.program(pid).is_some_and(|path| path.to_string_lossy().contains(part))
        };
        if named("claude") || within("/claude/versions/") || within("/claude-code/") {
            Some(Provider::Claude)
        } else {
            (named("codex") || within("/@openai/codex")).then_some(Provider::Codex)
        }
    }
}

pub struct Context<'a> {
    pub db: &'a Database,
    /// The ids of agents by the processes that they run in.
    pub agents: HashMap<u32, String>,
    /// The same for the person's own terminals in their folders.
    pub shells: HashMap<u32, String>,
    pub is_connected: &'a dyn Fn(&str) -> bool,
    pub containers: Vec<Container>,
    pub home: Option<PathBuf>,
    /// Our own process.
    pub me: u32,
}

/// Everything that listens, sorted by what it belongs to and then by its port.
pub fn all(mac: &Mac, context: &Context) -> AppResult<Vec<Row>> {
    let places = Places::new(context)?;
    let maker = Maker { mac, context, places };
    let mut rows = maker.containers();
    let mut apps: BTreeMap<PathBuf, Vec<u32>> = BTreeMap::new();
    let mut jobs: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let taken: Vec<u16> = context.containers.iter().flat_map(|container| container.ports.clone()).collect();
    for (pid, ports) in &mac.listeners {
        // The containers are shown by themselves, and not as ports of Docker.
        if mac.is_docker(*pid) && ports.keys().all(|port| taken.contains(port)) {
            continue;
        }
        match mac.app(*pid).filter(|_| *pid != context.me) {
            Some(app) => apps.entry(app).or_default().push(*pid),
            None => jobs.entry(maker.owner(*pid)).or_default().push(*pid),
        }
    }
    rows.extend(apps.iter().map(|(app, pids)| maker.app(app, pids, &taken)));
    for (pid, pids) in &jobs {
        rows.push(maker.job(*pid, pids, jobs.keys())?);
    }
    rows.sort_by_cached_key(|row| {
        let (rank, name) = match &row.server.place {
            Place::Project { name, .. } => (0, name.to_lowercase()),
            Place::Folder { name } => (1, name.to_lowercase()),
            Place::Programs => (2, String::new()),
            Place::System => (3, String::new()),
        };
        (rank, name, row.server.ports.first().copied(), row.server.id.clone())
    });
    Ok(rows)
}

struct Maker<'a> {
    mac: &'a Mac,
    context: &'a Context<'a>,
    places: Places,
}

impl Maker<'_> {
    /// Whether others are started from it, but don't belong to it.
    fn is_host(&self, pid: u32) -> bool {
        let (mac, context) = (self.mac, self.context);
        let arguments = mac.arguments(pid);
        pid == context.me
            || !mac.processes.get(pid).is_some_and(|process| process.is_mine)
            || context.agents.contains_key(&pid)
            || context.shells.contains_key(&pid)
            || mac.app(pid).is_some()
            || mac.tool(pid).is_some()
            || names::is_prompt(arguments)
            || HOSTS.contains(&names::program(arguments).trim_end_matches(':'))
    }

    /// Whether it only runs a command for someone. Only what is known to do that is ended along
    /// with a server.
    fn is_wrapper(&self, pid: u32) -> bool {
        let arguments = self.mac.arguments(pid);
        !self.is_host(pid)
            && (names::is_shell(arguments) || names::is_runner(arguments) || WRAPPERS.contains(&names::program(arguments)))
    }

    /// The process that it was started from, if that listens as well, and otherwise itself.
    fn owner(&self, pid: u32) -> u32 {
        if self.is_host(pid) {
            return pid;
        }
        let above = self.mac.processes.ancestors(pid).into_iter().take_while(|above| !self.is_host(*above));
        above.filter(|above| self.mac.listeners.contains_key(above)).last().unwrap_or(pid)
    }

    /// The command that it came with, from the process that listens up to the first one of it. What
    /// another server comes from as well is not a part of it.
    fn command(&self, pid: u32, others: &[u32]) -> Vec<u32> {
        let processes = &self.mac.processes;
        let mut chain = vec![pid];
        if !self.is_host(pid) {
            let only_ours = |above: &u32| !processes.branch(*above, |_| false).iter().any(|it| others.contains(it));
            chain.extend(processes.ancestors(pid).into_iter().take_while(|it| self.is_wrapper(*it) && only_ours(it)));
        }
        chain
    }

    fn job<'k>(&self, pid: u32, listening: &[u32], jobs: impl Iterator<Item = &'k u32>) -> AppResult<Row> {
        let (mac, context) = (self.mac, self.context);
        let others: Vec<u32> = jobs.copied().filter(|other| *other != pid).collect();
        let chain = self.command(pid, &others);
        let root = chain.last().copied().unwrap_or(pid);
        let is_system = mac.is_system(pid);
        let tool = mac.tool(pid);
        let members =
            if self.is_host(pid) { vec![pid] } else { mac.processes.branch(root, |it| others.contains(&it) || self.is_host_of(it)) };

        let arguments = mac.arguments(pid);
        let known = names::known(chain.iter().map(|it| mac.arguments(*it)));
        let name = match tool {
            _ if pid == context.me => "Crewisle".into(),
            Some(Provider::Claude) => "Claude Code".into(),
            Some(Provider::Codex) => "Codex".into(),
            None => known.map_or_else(|| names::plain(arguments, mac.program(pid)), str::to_owned),
        };
        let folder = mac.details.get(&pid).and_then(|detail| detail.folder.clone());
        let home = context.home.as_deref();
        let written = |it: u32| names::command(mac.arguments(it), folder.as_deref(), home);
        // A shell is only how the command was run.
        let outer = chain.iter().rev().find(|it| !names::is_shell(mac.arguments(**it))).copied().unwrap_or(pid);
        // What it was told besides is long, and of use to nobody but the tool.
        let (command, program) = match tool {
            Some(_) => (names::program(arguments).to_owned(), names::program(arguments).to_owned()),
            None => (written(outer), written(pid)),
        };

        let started = mac.processes.get(pid).map(|process| Utc::now() - TimeDelta::seconds(process.age as i64));
        let started = started.map(|at| at.to_rfc3339_opts(SecondsFormat::Millis, true));
        let (origin, label) = if pid == context.me {
            (Origin::Crewisle, None)
        } else if is_system {
            (Origin::System, None)
        } else {
            self.origin(pid, &chain, started.as_deref())?
        };
        let place = if is_system {
            Place::System
        } else {
            folder.as_deref().filter(|_| pid != context.me).map_or(Place::Programs, |folder| self.places.of(folder))
        };

        let is_agent = tool.is_some() && matches!(origin, Origin::Agent { .. });
        let is_database = names::is_database(&name);
        let (stop, end) = if pid == context.me || is_system || is_agent {
            (Stop::Never, End::Never)
        } else if let Some(label) = label {
            (Stop::Service, End::Service(label))
        } else {
            let stop = match origin {
                _ if is_database => Stop::Data,
                Origin::Agent { .. } | Origin::Terminal { .. } => Stop::Now,
                _ => Stop::Ask,
            };
            // A database ends those that it has started by itself.
            let ended = if is_database { vec![pid] } else { members.clone() };
            (stop, End::Processes(ended.into_iter().filter_map(|it| Some((it, process_info::started_at(it)?))).collect()))
        };
        let ports = self.ports(listening, &[]);
        Ok(Row {
            server: Server {
                id: format!("{pid}:{}", process_info::started_at(pid).unwrap_or_default()),
                is_open: ports.values().any(|port| port.is_open),
                connections: ports.values().map(|port| port.connections).sum(),
                ports: sorted(ports.keys()),
                opens: tool.is_none() && !is_system && !is_database && pid != context.me,
                program: (program != command).then_some(program),
                inner: folder.as_deref().and_then(|folder| self.places.inner(folder)),
                folder: folder.as_deref().filter(|folder| *folder != Path::new("/")).map(|folder| from_home(folder, home)),
                pid: Some(pid),
                processes: members.len(),
                started_at: started,
                cpu: None,
                memory: self.memory(&members),
                curve: Vec::new(),
                name,
                command,
                place,
                origin,
                stop,
            },
            members,
            end,
        })
    }

    /// An agent or an app that a server has started goes on without it.
    fn is_host_of(&self, pid: u32) -> bool {
        self.context.agents.contains_key(&pid) || self.context.shells.contains_key(&pid) || pid == self.context.me
    }

    fn app(&self, app: &Path, listening: &[u32], taken: &[u16]) -> Row {
        let mac = self.mac;
        let inside = format!("{}/", app.display());
        let mut members: Vec<u32> = mac
            .processes
            .iter()
            .filter(|(pid, process)| listening.contains(pid) || (process.is_mine && process.line.starts_with(&inside)))
            .map(|(pid, _)| pid)
            .collect();
        members.sort_unstable();
        let is_main = |pid: &&u32| !mac.processes.ancestors(**pid).iter().any(|above| members.contains(above));
        let main = members.iter().find(is_main).copied().unwrap_or(listening[0]);
        let ports = self.ports(listening, taken);
        let age = mac.processes.get(main).map_or(0, |process| process.age);
        let started = Utc::now() - TimeDelta::seconds(age as i64);
        Row {
            server: Server {
                id: format!("app:{}", app.display()),
                is_open: ports.values().any(|port| port.is_open),
                connections: ports.values().map(|port| port.connections).sum(),
                ports: sorted(ports.keys()),
                name: names::app_name(app),
                command: String::new(),
                program: None,
                pid: Some(main),
                processes: members.len(),
                place: if mac.is_system(main) { Place::System } else { Place::Programs },
                folder: None,
                inner: None,
                origin: if mac.is_system(main) { Origin::System } else { Origin::Itself },
                started_at: Some(started.to_rfc3339_opts(SecondsFormat::Millis, true)),
                cpu: None,
                memory: self.memory(&members),
                curve: Vec::new(),
                opens: false,
                stop: if mac.is_system(main) { Stop::Never } else { Stop::Quit },
            },
            end: if mac.is_system(main) { End::Never } else { End::App(main) },
            members,
        }
    }

    fn containers(&self) -> Vec<Row> {
        let home = self.context.home.as_deref();
        let made = self.context.containers.iter().map(|container| {
            let known = container.known();
            Row {
                server: Server {
                    id: format!("docker:{}", container.id),
                    ports: container.ports.clone(),
                    is_open: false,
                    connections: 0,
                    name: known.map_or_else(|| container.name.clone(), str::to_owned),
                    command: container.name.clone(),
                    program: None,
                    pid: None,
                    processes: 0,
                    place: container.folder.as_deref().map_or(Place::Programs, |folder| self.places.of(folder)),
                    folder: container.folder.as_deref().map(|folder| from_home(folder, home)),
                    inner: container.folder.as_deref().and_then(|folder| self.places.inner(folder)),
                    origin: Origin::Docker { image: container.image.clone() },
                    started_at: container.started.map(|at| at.to_rfc3339_opts(SecondsFormat::Millis, true)),
                    cpu: container.cpu,
                    memory: container.memory,
                    curve: Vec::new(),
                    opens: !known.is_some_and(names::is_database),
                    stop: Stop::Container,
                },
                members: Vec::new(),
                end: End::Container(container.id.clone()),
            }
        });
        made.collect()
    }

    fn ports(&self, listening: &[u32], taken: &[u16]) -> BTreeMap<u16, Port> {
        let mut all: BTreeMap<u16, Port> = BTreeMap::new();
        for (number, port) in listening.iter().filter_map(|pid| self.mac.listeners.get(pid)).flatten() {
            if !taken.contains(number) {
                let known = all.entry(*number).or_default();
                known.is_open |= port.is_open;
                known.connections += port.connections;
            }
        }
        all
    }

    fn memory(&self, members: &[u32]) -> u64 {
        let listed = |pid| self.mac.processes.get(pid).map_or(0, |process| process.memory);
        members.iter().map(|pid| processes::footprint(*pid).unwrap_or_else(|| listed(*pid))).sum()
    }

    /// Who started it, and the name of the service if macOS keeps it running as one.
    fn origin(&self, pid: u32, chain: &[u32], started: Option<&str>) -> AppResult<(Origin, Option<String>)> {
        let (mac, context) = (self.mac, self.context);
        let variable = |name: &str| chain.iter().find_map(|it| mac.details.get(it)?.start.variable(name));
        // It is handed down to everything that an agent starts, also to what outlives it.
        if let Some(session) = variable(hooks::URL).and_then(|url| url.rsplit('/').next()) {
            return Ok((self.agent("s.id", session, started)?, None));
        }
        let above = [vec![pid], mac.processes.ancestors(pid)].concat();
        let mut tool = variable("CLAUDECODE").map(|_| Provider::Claude);
        for it in above {
            if let Some(agent_id) = context.agents.get(&it) {
                return Ok((self.agent("a.id", agent_id, started)?, None));
            }
            if let Some(agent_id) = context.shells.get(&it) {
                return Ok((Origin::Terminal { agent_id: Some(agent_id.clone()) }, None));
            }
            tool = tool.or_else(|| mac.tool(it).filter(|_| it != pid));
            let host = HOSTS[..3].iter().find(|host| names::program(mac.arguments(it)).starts_with(**host));
            let app = mac.app(it).map(|app| names::app_name(&app)).or_else(|| host.map(|host| (*host).to_owned()));
            if let Some(name) = app.filter(|_| it != context.me) {
                return Ok((tool.map_or(Origin::App { name: name.clone(), is_over: false }, |provider| Origin::Tool { provider, app: Some(name) }), None));
            }
        }
        let named = variable("TERM_PROGRAM").filter(|name| !name.is_empty());
        if let Some(provider) = tool {
            return Ok((Origin::Tool { provider, app: named.map(names::terminal) }, None));
        }
        if named == Some("Crewisle") {
            return Ok((Origin::Terminal { agent_id: None }, None));
        }
        let is_first = mac.processes.get(pid).is_some_and(|process| process.parent == 1);
        let label = variable("XPC_SERVICE_NAME").filter(|label| is_first && label.contains('.') && !label.starts_with("application."));
        if let Some(label) = label {
            let name = label.strip_prefix("homebrew.mxcl.").map_or_else(|| label.to_owned(), |name| format!("Homebrew ({name})"));
            return Ok((Origin::Service { name }, Some(label.to_owned())));
        }
        Ok((named.map_or(Origin::Unknown, |name| Origin::App { name: names::terminal(name), is_over: true }), None))
    }

    /// The agent of a session, or the one of that id, and what it worked on at that time.
    fn agent(&self, by: &str, id: &str, started: Option<&str>) -> AppResult<Origin> {
        let sql = format!(
            "SELECT a.id, a.name, c.provider, a.aside IS NULL,
                    (SELECT title FROM tasks WHERE agent_id = a.id AND (?2 IS NULL OR created_at <= ?2)
                     ORDER BY created_at DESC, rowid DESC LIMIT 1)
             FROM agents a JOIN accounts c ON c.id = a.account_id LEFT JOIN agent_sessions s ON s.agent_id = a.id
             WHERE {by} = ?1 LIMIT 1"
        );
        let found = self.context.db.lock()?.query_row(&sql, params![id, started], |row| {
            let (id, provider): (String, String) = (row.get(0)?, row.get(2)?);
            let is_listed: bool = row.get(3)?;
            Ok(Origin::Agent {
                is_left: !(self.context.is_connected)(&id),
                id: is_listed.then_some(id),
                name: row.get(1)?,
                provider: Some(Provider::parse(&provider)),
                task: row.get(4)?,
            })
        });
        let gone = || Origin::Agent { id: None, name: "An agent that was removed".into(), provider: None, task: None, is_left: true };
        Ok(found.optional()?.unwrap_or_else(gone))
    }
}

/// The one that matters comes first.
fn sorted<'a>(ports: impl Iterator<Item = &'a u16>) -> Vec<u16> {
    let mut ports: Vec<u16> = ports.copied().collect();
    ports.sort_by_key(|port| (DEBUG_PORTS.contains(port), *port));
    ports
}

/// A path the way people write it.
fn from_home(path: &Path, home: Option<&Path>) -> String {
    let inside = home.and_then(|home| path.strip_prefix(home).ok()).filter(|inside| !inside.as_os_str().is_empty());
    inside.map_or_else(|| path.display().to_string(), |inside| format!("~/{}", inside.display()))
}

/// The folders of all projects, and of the worktrees of their agents.
struct Places {
    projects: Vec<(PathBuf, String, String)>,
    home: Option<PathBuf>,
}

impl Places {
    fn new(context: &Context) -> AppResult<Self> {
        let connection = context.db.lock()?;
        let mut statement = connection.prepare(
            "SELECT path, id, name FROM projects WHERE NOT for_task
             UNION SELECT a.worktree_path, p.id, p.name FROM agents a JOIN projects p ON p.id = a.project_id
             WHERE a.worktree_path IS NOT NULL AND NOT p.for_task",
        )?;
        let found = statement.query_map([], |row| Ok((PathBuf::from(row.get::<_, String>(0)?), row.get(1)?, row.get(2)?)))?;
        Ok(Self { projects: found.collect::<Result<_, _>>()?, home: context.home.clone() })
    }

    /// The project with the folder, if there is one. They can lie in each other.
    fn project(&self, folder: &Path) -> Option<&(PathBuf, String, String)> {
        self.projects.iter().filter(|(path, ..)| folder.starts_with(path)).max_by_key(|(path, ..)| path.as_os_str().len())
    }

    /// The folder that is the whole of what someone works on, which is where Git begins.
    fn root<'f>(&self, folder: &'f Path) -> Option<&'f Path> {
        let home = self.home.as_deref()?;
        let inside = folder.strip_prefix(home).ok()?;
        let first = inside.components().next()?.as_os_str();
        if first == "Library" || first.to_string_lossy().starts_with('.') {
            return None;
        }
        let mut above = folder.ancestors().take_while(|it| *it != home);
        Some(above.find(|it| it.join(".git").exists()).unwrap_or(folder))
    }

    fn of(&self, folder: &Path) -> Place {
        if let Some((_, id, name)) = self.project(folder) {
            return Place::Project { id: id.clone(), name: name.clone() };
        }
        self.root(folder).map_or(Place::Programs, |root| Place::Folder { name: from_home(root, self.home.as_deref()) })
    }

    fn inner(&self, folder: &Path) -> Option<String> {
        let root = self.project(folder).map(|(path, ..)| path.as_path()).or_else(|| self.root(folder))?;
        let inner = folder.strip_prefix(root).ok()?.display().to_string();
        (!inner.is_empty()).then_some(inner)
    }
}
