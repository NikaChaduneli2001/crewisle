//! The person's own shell in an agent's folder, to push or try something without leaving the
//! window. It is no agent: nothing in it is watched, recorded or counted.

use std::{
    collections::HashMap,
    ffi::OsStr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use portable_pty::CommandBuilder;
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

/// One for each agent, by its id. It goes on when nobody looks at it.
#[derive(Clone, Default)]
pub struct Shells(Arc<Mutex<HashMap<String, Arc<Terminal>>>>);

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
    fn all(&self) -> MutexGuard<'_, HashMap<String, Arc<Terminal>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, agent_id: &str) -> AppResult<Arc<Terminal>> {
        self.all().get(agent_id).cloned().ok_or_else(|| AppError::Invalid("This terminal has ended".into()))
    }

    /// The agent's shell, which is started if there is none.
    fn open(
        &self,
        agent_id: &str,
        command: impl FnOnce() -> CommandBuilder,
        size: Size,
        on_end: impl FnOnce() + Send + 'static,
    ) -> AppResult<Arc<Terminal>> {
        // Held until it is known, so that its end finds it.
        let mut all = self.all();
        if let Some(terminal) = all.get(agent_id) {
            return Ok(terminal.clone());
        }
        let (shells, id) = (self.clone(), agent_id.to_owned());
        let terminal = Terminal::spawn(command(), size, move |_| {
            shells.all().remove(&id);
            on_end();
        })?;
        all.insert(agent_id.to_owned(), terminal.clone());
        Ok(terminal)
    }

    pub fn close(&self, agent_id: &str) {
        if let Ok(terminal) = self.get(agent_id) {
            terminal.hang_up();
        }
    }

    pub fn close_all(&self) {
        for terminal in self.all().values() {
            terminal.hang_up();
        }
    }

    /// How many are in the middle of a command.
    pub fn busy_count(&self) -> usize {
        self.all().values().filter(|terminal| terminal.runs_command()).count()
    }
}

/// Shows an agent's shell in a view, and starts it if there is none.
#[tauri::command(async)]
pub fn open_shell(
    app: AppHandle,
    db: State<'_, Db>,
    shells: State<'_, Shells>,
    id: String,
    output: Channel<InvokeResponseBody>,
) -> AppResult<()> {
    let folder = agents::place(&db, &id)?.1;
    let ended = id.clone();
    let on_end = move || announce(&app, SHELL_ENDED, ended);
    let terminal = shells.open(&id, || command(&folder), Size { cols: 100, rows: 12 }, on_end)?;
    terminal.attach(output.id(), move |bytes| output.send(InvokeResponseBody::Raw(bytes.to_vec())).is_ok());
    Ok(())
}

/// Ends the view and not the shell.
#[tauri::command(async)]
pub fn detach_shell(shells: State<'_, Shells>, id: String, view: u32) {
    if let Ok(terminal) = shells.get(&id) {
        terminal.detach(view);
    }
}

#[tauri::command(async)]
pub fn write_shell(shells: State<'_, Shells>, id: String, keys: String) -> AppResult<()> {
    shells.get(&id)?.write(keys.as_bytes())
}

#[tauri::command(async)]
pub fn resize_shell(shells: State<'_, Shells>, id: String, cols: u16, rows: u16) -> AppResult<()> {
    shells.get(&id)?.resize(Size { cols, rows })
}

#[tauri::command(async)]
pub fn close_shell(shells: State<'_, Shells>, id: String) {
    shells.close(&id);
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
        let (sender, ended) = mpsc::channel();
        let open = |sender: mpsc::Sender<()>| {
            shells.open("a", || plain(dir.path()), Size::default(), move || sender.send(()).unwrap()).unwrap()
        };
        let first = open(sender.clone());
        first.write(b"touch here; sleep 30\r").unwrap();
        until("it works in the folder", || dir.path().join("here").exists());
        assert_eq!(open(sender.clone()).pid(), first.pid());
        until("a command that runs is seen", || shells.busy_count() == 1);

        first.write(b"\x03").unwrap();
        until("it waits for the next command", || shells.busy_count() == 0);
        shells.close("a");
        ended.recv_timeout(Duration::from_secs(3)).expect("a shell ends when its terminal is closed");
        assert!(shells.get("a").is_err());
        let second = open(sender);
        assert_ne!(second.pid(), first.pid());
        second.write(b"exit\r").unwrap();
        ended.recv_timeout(LIMIT).unwrap();
    }
}
