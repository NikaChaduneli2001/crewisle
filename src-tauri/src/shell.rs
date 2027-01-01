//! The person's own shells in an agent's folder, to push or try something without leaving the
//! window. They are no agents: nothing in them is watched, recorded or counted.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsStr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use portable_pty::CommandBuilder;
use serde::Serialize;
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, State,
};

use crate::{
    agents,
    database::Db,
    environment,
    error::{AppError, AppResult},
    events::{announce, SHELL_ENDED},
    terminal::{Size, Terminal},
};

/// The id of the agent, and the number of the shell among those in its folder.
type Key = (String, u32);

/// They go on when nobody looks at them.
#[derive(Clone, Default)]
pub struct Shells(Arc<Mutex<BTreeMap<Key, Arc<Terminal>>>>);

#[derive(Serialize)]
pub struct Shell {
    number: u32,
    /// What runs in it now, which is the shell itself while it waits for a command.
    program: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    agent_id: String,
    number: u32,
}

fn command(folder: &Path) -> CommandBuilder {
    let mut variables = environment::variables().clone();
    let shell = variables.get(OsStr::new("SHELL")).cloned().unwrap_or("/bin/zsh".into());
    variables.insert("PATH".into(), environment::path_variable());
    for (name, value) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "Crewisle")] {
        variables.insert(name.into(), value.into());
    }
    if !["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|name| variables.contains_key(OsStr::new(name))) {
        variables.insert("LANG".into(), "en_US.UTF-8".into());
    }
    // Where Crewisle was opened from, which is not where this shell is.
    for name in ["PWD", "OLDPWD", "SHLVL", "TERM_PROGRAM_VERSION", "TERM_SESSION_ID"] {
        variables.remove(OsStr::new(name));
    }
    let mut command = CommandBuilder::new(shell);
    command.arg("-l");
    command.cwd(folder);
    command.env_clear();
    for (name, value) in variables {
        command.env(name, value);
    }
    command
}

impl Shells {
    fn all(&self) -> MutexGuard<'_, BTreeMap<Key, Arc<Terminal>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, key: &Key) -> AppResult<Arc<Terminal>> {
        self.all().get(key).cloned().ok_or_else(|| AppError::Invalid("This terminal has ended".into()))
    }

    fn of(&self, agent_id: &str) -> Vec<(u32, Arc<Terminal>)> {
        let all = self.all();
        all.iter().filter(|((owner, _), _)| owner == agent_id).map(|((_, number), it)| (*number, it.clone())).collect()
    }

    /// The shell of that number, which is started if there is none.
    fn open(
        &self,
        key: &Key,
        command: impl FnOnce() -> CommandBuilder,
        size: Size,
        on_end: impl FnOnce() + Send + 'static,
    ) -> AppResult<Arc<Terminal>> {
        // Held until it is known, so that its end finds it.
        let mut all = self.all();
        if let Some(terminal) = all.get(key) {
            return Ok(terminal.clone());
        }
        let (shells, ended) = (self.clone(), key.clone());
        let terminal = Terminal::spawn(command(), size, move |_| {
            shells.all().remove(&ended);
            on_end();
        })?;
        all.insert(key.clone(), terminal.clone());
        Ok(terminal)
    }

    /// Ends all in the folder of an agent.
    pub fn close(&self, agent_id: &str) {
        for (_, terminal) in self.of(agent_id) {
            terminal.hang_up();
        }
    }

    pub fn close_all(&self) {
        for terminal in self.all().values() {
            terminal.hang_up();
        }
    }

    /// The ids of the agents in whose folders they are, by the process of each.
    pub fn processes(&self) -> HashMap<u32, String> {
        self.all().iter().map(|((agent_id, _), terminal)| (terminal.pid(), agent_id.clone())).collect()
    }

    /// How many are in the middle of a command.
    pub fn busy_count(&self) -> usize {
        self.all().values().filter(|terminal| terminal.runs_command()).count()
    }
}

#[tauri::command(async)]
pub fn list_shells(shells: State<'_, Shells>, id: String) -> Vec<Shell> {
    shells.of(&id).into_iter().map(|(number, terminal)| Shell { number, program: terminal.program() }).collect()
}

/// Shows a shell in a view, and starts it if there is none of that number.
#[tauri::command(async)]
pub fn open_shell(
    app: AppHandle,
    db: State<'_, Db>,
    shells: State<'_, Shells>,
    id: String,
    number: u32,
    output: Channel<InvokeResponseBody>,
) -> AppResult<()> {
    let folder = agents::place(&db, &id)?.1;
    let ended = Ended { agent_id: id.clone(), number };
    let on_end = move || announce(&app, SHELL_ENDED, ended);
    let terminal = shells.open(&(id, number), || command(&folder), Size { cols: 100, rows: 12 }, on_end)?;
    terminal.attach(output.id(), move |bytes| output.send(InvokeResponseBody::Raw(bytes.to_vec())).is_ok());
    Ok(())
}

/// Ends the view and not the shell.
#[tauri::command(async)]
pub fn detach_shell(shells: State<'_, Shells>, id: String, number: u32, view: u32) {
    if let Ok(terminal) = shells.get(&(id, number)) {
        terminal.detach(view);
    }
}

#[tauri::command(async)]
pub fn write_shell(shells: State<'_, Shells>, id: String, number: u32, keys: String) -> AppResult<()> {
    shells.get(&(id, number))?.write(keys.as_bytes())
}

#[tauri::command(async)]
pub fn resize_shell(shells: State<'_, Shells>, id: String, number: u32, cols: u16, rows: u16) -> AppResult<()> {
    shells.get(&(id, number))?.resize(Size { cols, rows })
}

#[tauri::command(async)]
pub fn close_shell(shells: State<'_, Shells>, id: String, number: u32) {
    if let Ok(terminal) = shells.get(&(id, number)) {
        terminal.hang_up();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    use super::*;

    const LIMIT: Duration = Duration::from_secs(10);

    /// Without the person's own setup, which can take its time or ask something.
    fn plain(folder: &Path) -> CommandBuilder {
        let mut plain = CommandBuilder::new("/bin/zsh");
        plain.args(["-f", "-i"]);
        plain.cwd(folder);
        plain
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + LIMIT;
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn is_the_persons_login_shell_in_the_agents_folder() {
        let command = command(Path::new("/tmp"));
        assert_eq!(command.get_argv()[1..], ["-l"]);
        assert_eq!(command.get_cwd().unwrap(), "/tmp");
        assert_eq!(command.get_env("TERM").unwrap(), "xterm-256color");
        assert_eq!(command.get_env("PATH").unwrap(), &*environment::path_variable());
        assert!(command.get_env("PWD").is_none());
    }

    #[test]
    fn one_shell_serves_all_views_until_it_ends() {
        let dir = tempfile::tempdir().unwrap();
        let shells = Shells::default();
        let key = ("a".to_owned(), 1);
        let (sender, ended) = mpsc::channel();
        let open = |sender: mpsc::Sender<()>| {
            shells.open(&key, || plain(dir.path()), Size::default(), move || sender.send(()).unwrap()).unwrap()
        };
        let first = open(sender.clone());
        first.write(b"touch here; sleep 30\r").unwrap();
        until("it works in the folder", || dir.path().join("here").exists());
        assert_eq!(open(sender.clone()).pid(), first.pid());
        until("a command that runs is seen", || shells.busy_count() == 1);
        until("and which one it is", || first.program().as_deref() == Some("sleep"));

        first.write(b"\x03").unwrap();
        until("it waits for the next command", || shells.busy_count() == 0);
        assert_eq!(first.program().as_deref(), Some("zsh"));
        shells.close("a");
        ended.recv_timeout(Duration::from_secs(3)).expect("a shell ends when its terminal is closed");
        assert!(shells.get(&key).is_err());
        let second = open(sender);
        assert_ne!(second.pid(), first.pid());
        second.write(b"exit\r").unwrap();
        ended.recv_timeout(LIMIT).unwrap();
    }

    #[test]
    fn an_agents_folder_can_have_several_and_they_go_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let shells = Shells::default();
        let open = |owner: &str, number| {
            shells.open(&(owner.to_owned(), number), || plain(dir.path()), Size::default(), || {}).unwrap()
        };
        let numbers = |owner: &str| shells.of(owner).iter().map(|(number, _)| *number).collect::<Vec<_>>();
        assert_ne!(open("a", 2).pid(), open("a", 1).pid());
        open("b", 1);
        assert_eq!((numbers("a"), numbers("b")), (vec![1, 2], vec![1]));

        shells.get(&("a".to_owned(), 1)).unwrap().hang_up();
        until("only that one ends", || numbers("a") == [2]);
        open("a", 1);
        shells.close("a");
        until("all of the agent end", || numbers("a").is_empty());
        assert_eq!(numbers("b"), [1]);
        shells.close_all();
        until("and at last the others", || numbers("b").is_empty());
    }
}
