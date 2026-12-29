//! How an agent's folder was at a moment, as a Git tree. Comparing with the last commit is not
//! enough, since agents commit their own work. The trees and the files in them are kept with
//! Crewisle's data, so nothing is added to the project's repository.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::projects::git;

/// A larger file that Git does not know yet is left out, because each version would be copied.
const MAX_NEW_FILE: u64 = 20 * 1024 * 1024;

pub struct Snapshots {
    root: PathBuf,
    turns: Mutex<HashMap<String, Arc<Turn>>>,
}

/// What of one agent only one can be at. Who needs both takes the index first.
#[derive(Default)]
struct Turn {
    /// Its snapshots share an index, so they are taken one after another.
    index: Mutex<()>,
    /// The start of its task, which can be read while a snapshot is taken: that takes a while, and
    /// a file that is opened should not have to wait for it.
    start: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Snapshots {
    pub fn new(root: PathBuf) -> Self {
        Self { root, turns: Mutex::default() }
    }

    /// Remembers the folder as it is now, before the agent begins a task.
    pub fn begin(&self, agent_id: &str, folder: &Path) -> Result<(), String> {
        let turn = self.turn(agent_id);
        let _turn = (lock(&turn.index), lock(&turn.start));
        // What was kept for the task before is of no use any more. If this fails, an old start
        // must not pass for the new one either.
        self.delete(agent_id)?;
        let commit = git::run(folder, &["rev-parse", "--verify", "--quiet", "HEAD"]).unwrap_or_default();
        let tree = self.take(agent_id, folder)?;
        let start = format!("{tree}\n{}", commit.trim());
        fs::write(self.root.join(agent_id).join("base"), start).map_err(|error| error.to_string())
    }

    /// The tree from the start of the agent's task, if one was taken.
    pub fn base(&self, agent_id: &str) -> Option<String> {
        let turn = self.turn(agent_id);
        let _turn = lock(&turn.start);
        Some(self.start(agent_id)?.0)
    }

    /// The same, but with what has been pushed since as it was pushed, so that comparing with it
    /// leaves that out. Also tells whether anything has been.
    pub fn unpushed(&self, agent_id: &str, folder: &Path) -> Option<(String, bool)> {
        let turn = self.turn(agent_id);
        let _turn = lock(&turn.start);
        let (tree, commit) = self.start(agent_id)?;
        let start = commit.as_deref().map(|commit| Some(commit).filter(|commit| !commit.is_empty()));
        let Some((start, pushed)) = start.and_then(|start| Some((start, git::pushed_since(folder, start)?))) else {
            return Some((tree, false));
        };
        // It stays the same until the next push, and is asked for with every file that is opened.
        let kept = self.root.join(agent_id).join("pushed");
        if let Some(joined) = fs::read_to_string(&kept).ok().as_deref().and_then(|kept| kept.strip_prefix(&pushed)) {
            return Some((joined.trim().to_owned(), true));
        }
        match self.join(agent_id, folder, &tree, start, &pushed) {
            Ok(joined) => {
                let _ = fs::write(kept, format!("{pushed} {joined}"));
                Some((joined, true))
            }
            Err(problem) => {
                eprintln!("What was pushed could not be left out of the changes: {problem}");
                Some((tree, false))
            }
        }
    }

    /// The tree and the commit from the start of the task. There is no commit if the repository had
    /// none, and it is not known for a task that an older Crewisle saw begin.
    fn start(&self, agent_id: &str) -> Option<(String, Option<String>)> {
        let kept = fs::read_to_string(self.root.join(agent_id).join("base")).ok()?;
        Some(match kept.split_once('\n') {
            Some((tree, commit)) => (tree.to_owned(), Some(commit.to_owned())),
            None => (kept, None),
        })
    }

    /// `tree` with every file that differs between the commits `from` and `to` as it is in `to`.
    /// What was there before the task and is not committed stays, so it doesn't count as new.
    fn join(&self, agent_id: &str, folder: &Path, tree: &str, from: Option<&str>, to: &str) -> Result<String, String> {
        let index = self.root.join(agent_id).join("pushed-index");
        let git = |arguments: &[&str], input: Option<Vec<u8>>| {
            let mut command = self.git(agent_id, folder)?;
            command.env("GIT_INDEX_FILE", &index).args(arguments);
            git::run_command(command, input)
        };
        let from = from.map_or_else(|| git::empty_tree(folder), |from| Ok(format!("{from}^{{tree}}")))?;
        let differ = ["diff-tree", "-r", "-z", "--raw", "--no-renames", "--no-relative", &from, &format!("{to}^{{tree}}")];
        let differ = git(&differ, None)?;
        // `:<mode> <mode> <id> <id> <status>`, then the path. A file that is gone has the mode 0.
        let mut parts = differ.split('\0');
        let mut entries = String::new();
        while let (Some(about), Some(path)) = (parts.next(), parts.next()) {
            if let [_, mode, _, id, _] = about.split(' ').collect::<Vec<_>>()[..] {
                entries += &format!("{mode} {id}\t{path}\0");
            }
        }
        let _ = fs::remove_file(index.with_extension("lock"));
        git(&["read-tree", tree], None)?;
        git(&["update-index", "-z", "--index-info"], Some(entries.into_bytes()))?;
        Ok(git(&["write-tree"], None)?.trim().to_owned())
    }

    /// The tree of the folder as it is now.
    pub fn now(&self, agent_id: &str, folder: &Path) -> Result<String, String> {
        let turn = self.turn(agent_id);
        let _turn = lock(&turn.index);
        self.take(agent_id, folder)
    }

    pub fn forget(&self, agent_id: &str) -> Result<(), String> {
        let turn = self.turn(agent_id);
        let _turn = (lock(&turn.index), lock(&turn.start));
        lock(&self.turns).remove(agent_id);
        self.delete(agent_id)
    }

    /// Git in `folder`, which knows the agent's snapshots along with the repository.
    pub fn git(&self, agent_id: &str, folder: &Path) -> Result<Command, String> {
        let own = self.root.join(agent_id);
        let mut command = git::command(folder)?;
        command
            .args(["-c", "core.hooksPath=/dev/null", "-c", "core.safecrlf=false", "-c", "core.splitIndex=false"])
            .env("GIT_INDEX_FILE", own.join("index"))
            .env("GIT_OBJECT_DIRECTORY", own.join("objects"))
            .env("GIT_LITERAL_PATHSPECS", "1");
        Ok(command)
    }

    fn turn(&self, agent_id: &str) -> Arc<Turn> {
        lock(&self.turns).entry(agent_id.to_owned()).or_default().clone()
    }

    fn delete(&self, agent_id: &str) -> Result<(), String> {
        match fs::remove_dir_all(self.root.join(agent_id)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        }
    }

    fn take(&self, agent_id: &str, folder: &Path) -> Result<String, String> {
        self.prepare(agent_id, folder)?;
        // A file can go or change while it is read, as others work in the folder too.
        self.update(agent_id, folder).or_else(|_| self.update(agent_id, folder))?;
        let mut write = self.git(agent_id, folder)?;
        write.arg("write-tree");
        Ok(git::run_command(write, None)?.trim().to_owned())
    }

    /// Makes the index and the place for new objects. The repository's own index is where it
    /// starts, because that knows which files are unchanged without reading them.
    fn prepare(&self, agent_id: &str, folder: &Path) -> Result<(), String> {
        let places = ["rev-parse", "--path-format=absolute", "--git-path", "objects", "--git-path", "index"];
        let places = git::run(folder, &places)?;
        let (objects, index) = places.trim_end().split_once('\n').ok_or("Git did not say where its files are")?;
        let own = self.root.join(agent_id);
        let prepare = || {
            fs::create_dir_all(own.join("objects/info"))?;
            fs::write(own.join("objects/info/alternates"), format!("{objects}\n"))?;
            // Left by a Git that was cut off. Nobody else is at it now.
            let _ = fs::remove_file(own.join("index.lock"));
            if !own.join("index").exists() && Path::new(index).exists() {
                fs::copy(index, own.join("index"))?;
            }
            Ok(())
        };
        prepare().map_err(|error: std::io::Error| error.to_string())
    }

    /// Takes everything that differs from the index into it.
    fn update(&self, agent_id: &str, folder: &Path) -> Result<(), String> {
        let mut list = self.git(agent_id, folder)?;
        list.args(["ls-files", "-z", "-t", "--modified", "--deleted", "--others", "--exclude-standard"]);
        let listed = git::run_command(list, None)?;
        let (mut changed, mut replaced) = (Vec::new(), Vec::new());
        for (tag, path) in listed.split('\0').filter_map(|entry| entry.split_once(' ')) {
            let (full, is_new) = (folder.join(path), tag == "?");
            if !is_new && full.is_dir() && !full.is_symlink() && !full.join(".git").exists() {
                replaced.push(path);
            } else if is_kept(&full, path, is_new) {
                changed.push(path);
            }
        }
        // A file that is a folder now has to go first, or Git stumbles over it.
        for (how, mut paths) in [("--force-remove", replaced), ("--remove", changed)] {
            paths.dedup();
            if paths.is_empty() {
                continue;
            }
            let mut update = self.git(agent_id, folder)?;
            update.args(["update-index", "--add", "--replace", how, "-z", "--stdin"]);
            git::run_command(update, Some(paths.join("\0").into_bytes()))?;
        }
        Ok(())
    }
}

/// Git gives up on all files when it can't read one.
fn is_kept(full: &Path, path: &str, is_new: bool) -> bool {
    if path.ends_with('/') {
        return false; // Another repository inside this one.
    }
    match full.symlink_metadata() {
        Ok(about) if about.is_file() => (!is_new || about.len() <= MAX_NEW_FILE) && File::open(full).is_ok(),
        Ok(about) => about.is_symlink() || about.is_dir(),
        Err(_) => !is_new,
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use super::*;

    #[test]
    fn the_start_of_a_task_can_be_read_while_a_snapshot_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("x")).unwrap();
        fs::write(dir.path().join("x/base"), "tree").unwrap();
        let snapshots = Arc::new(Snapshots::new(dir.path().into()));
        let turn = snapshots.turn("x");
        let _taking = lock(&turn.index);
        let (sender, base) = mpsc::channel();
        thread::spawn(move || sender.send(snapshots.base("x")));
        assert_eq!(base.recv_timeout(Duration::from_secs(10)).unwrap().as_deref(), Some("tree"));
    }
}
