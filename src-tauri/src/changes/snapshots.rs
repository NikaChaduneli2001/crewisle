//! How an agent's folder was at a moment, as a Git tree. Comparing with the last commit is not
//! enough, since agents commit their own work. The trees and the files in them are kept with
//! Crewisle's data, so nothing is added to the project's repository.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::UNIX_EPOCH,
};

use serde::Serialize;

use crate::projects::git;

/// A larger file that Git does not know yet is left out, because each version would be copied.
const MAX_NEW_FILE: u64 = 20 * 1024 * 1024;
/// Puts files into an index, as `Differing` names them.
const ENTRIES: [&str; 4] = ["update-index", "--replace", "-z", "--index-info"];

/// Why something of a task is not among its changes any more.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOut {
    Pushed,
    /// Another branch was checked out since. What was done on the one before stays there.
    Elsewhere,
}

/// How things were when a task began.
struct Start {
    tree: String,
    /// Empty if the repository had none yet, and not there if that is not known.
    commit: Option<String>,
    /// In seconds since 1970, as Git counts.
    begun: u64,
    /// The last time another branch was checked out, if that was since.
    switched: Option<(u64, String)>,
}

impl Start {
    /// The commit up to which all is done with, if that changes what the task is compared with.
    fn settled(&self, folder: &Path, remotes: bool) -> Option<String> {
        let start = Some(self.commit.as_deref()?).filter(|commit| !commit.is_empty());
        let settled = git::settled(folder, start, self.switched.as_ref().map(|_| self.begun), remotes)?;
        let was_there = || start.is_some_and(|start| git::contains(folder, start, &settled));
        (self.switched.is_some() || !was_there()).then_some(settled)
    }
}

/// A file that is not the same in two trees, with its mode and id in each. Where it is not there,
/// the mode is 0.
struct Differing {
    before: String,
    after: String,
    path: String,
}

impl Differing {
    fn is_new(&self) -> bool {
        self.before.starts_with("000000 ")
    }

    fn before(&self) -> String {
        format!("{}\t{}\0", self.before, self.path)
    }

    fn after(&self) -> String {
        format!("{}\t{}\0", self.after, self.path)
    }
}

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

    /// What the folder is compared with to see what is left of the agent's task: the tree from its
    /// start, but with what is done with as it is now. That is what has been pushed since, and
    /// after a switch to another branch also what makes the two branches differ.
    pub fn before(&self, agent_id: &str, folder: &Path) -> Option<(String, Option<LeftOut>)> {
        let turn = self.turn(agent_id);
        let _turn = lock(&turn.start);
        let start = self.start(agent_id, folder)?;
        let Some(settled) = start.settled(folder, true) else { return Some((start.tree, None)) };
        // It stays the same until the next push or switch, and is asked for with every file that is opened.
        let place = self.root.join(agent_id).join("settled");
        let name = format!("{settled} {:?}", start.switched);
        let kept = fs::read_to_string(&place).ok();
        let kept = kept.as_deref().and_then(|kept| kept.split_once('\n')).filter(|(kept, _)| *kept == name);
        let joined = match kept {
            Some((_, joined)) => joined.to_owned(),
            None => match self.join(agent_id, folder, &start, &settled) {
                Ok(joined) => {
                    let _ = fs::write(place, format!("{name}\n{joined}"));
                    joined
                }
                Err(problem) => {
                    eprintln!("What is done with could not be left out of the changes: {problem}");
                    return Some((start.tree, None));
                }
            },
        };
        let left_out = if start.switched.is_none() { LeftOut::Pushed } else { LeftOut::Elsewhere };
        let is_other = start.switched.is_none() || joined != start.tree;
        Some((joined, is_other.then_some(left_out)))
    }

    /// The same for all of the task, whether or not it has been pushed. What another branch has
    /// that was checked out since is still none of it.
    pub fn before_all(&self, agent_id: &str, folder: &Path) -> Option<String> {
        let turn = self.turn(agent_id);
        let _turn = lock(&turn.start);
        let start = self.start(agent_id, folder)?;
        let settled = start.switched.as_ref().and_then(|_| start.settled(folder, false));
        let joined = settled.and_then(|settled| self.join(agent_id, folder, &start, &settled).ok());
        Some(joined.unwrap_or(start.tree))
    }

    /// What is remembered of the start of the agent's task.
    #[cfg(test)]
    pub fn base(&self, agent_id: &str) -> Option<String> {
        fs::read_to_string(self.root.join(agent_id).join("base")).ok()
    }

    fn start(&self, agent_id: &str, folder: &Path) -> Option<Start> {
        let place = self.root.join(agent_id).join("base");
        let kept = fs::read_to_string(&place).ok()?;
        let begun = place.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
        let (tree, commit) = match kept.split_once('\n') {
            Some((tree, commit)) => (tree.to_owned(), Some(commit.to_owned())),
            // An older Crewisle did not write down the commit.
            None => (kept.trim().to_owned(), git::head_at(folder, begun)),
        };
        let switched = git::last_switch(folder).filter(|(time, _)| *time >= begun);
        Some(Start { tree, commit, begun, switched })
    }

    /// The tree from the start with what differs between its commit and `to` as it is in `to`. What
    /// was there before the task and is not committed stays, so it doesn't count as new.
    fn join(&self, agent_id: &str, folder: &Path, start: &Start, to: &str) -> Result<String, String> {
        let from = match start.commit.as_deref() {
            Some(commit) if !commit.is_empty() => format!("{commit}^{{tree}}"),
            _ => git::empty_tree(folder)?,
        };
        let to = format!("{to}^{{tree}}");
        let git = |arguments: &[&str], input: Option<String>| self.aside(agent_id, folder, arguments, input);
        let _ = fs::remove_file(self.root.join(agent_id).join("aside-index.lock"));
        if start.switched.is_none() {
            let entries = self.differ(agent_id, folder, &from, &to)?.iter().map(Differing::after).collect();
            git(&["read-tree", &start.tree], None)?;
            git(&ENTRIES, Some(entries))?;
        } else {
            let kept = self.still_there(agent_id, folder, &from, &start.tree, &to)?;
            git(&["read-tree", &to], None)?;
            git(&ENTRIES, Some(kept))?;
        }
        Ok(git(&["write-tree"], None)?.trim().to_owned())
    }

    /// What was not committed when the task began, without the files that are now as in `to`. Those
    /// were left behind with the other branch, so they are not what someone has undone.
    fn still_there(&self, agent_id: &str, folder: &Path, from: &str, tree: &str, to: &str) -> Result<String, String> {
        let early: HashSet<_> = self.differ(agent_id, folder, from, tree)?.into_iter().map(|file| file.path).collect();
        let mut early_ones = self.differ(agent_id, folder, to, tree)?;
        early_ones.retain(|file| early.contains(&file.path));
        // Git tells which files are not as in this index, or not there.
        let index = early_ones.iter().map(|file| if file.is_new() { file.after() } else { file.before() }).collect();
        self.aside(agent_id, folder, &["read-tree", "--empty"], None)?;
        self.aside(agent_id, folder, &ENTRIES, Some(index))?;
        let listed = ["ls-files", "-z", "-t", "--full-name", "--modified", "--deleted"];
        let listed = self.aside(agent_id, folder, &listed, None)?;
        let listed: HashSet<_> = listed.split('\0').filter_map(|entry| entry.split_once(' ')).collect();
        let is_as_in_to = |file: &Differing| match file.is_new() {
            true => listed.contains(&("R", file.path.as_str())),
            false => !listed.contains(&("C", file.path.as_str())),
        };
        Ok(early_ones.iter().filter(|file| !is_as_in_to(file)).map(Differing::after).collect())
    }

    fn differ(&self, agent_id: &str, folder: &Path, from: &str, to: &str) -> Result<Vec<Differing>, String> {
        let differ = ["diff-tree", "-r", "-z", "--raw", "--no-renames", "--no-relative", from, to];
        let differ = self.aside(agent_id, folder, &differ, None)?;
        // `:<mode> <mode> <id> <id> <status>`, then the path.
        let (mut parts, mut files) = (differ.split('\0'), Vec::new());
        while let (Some(about), Some(path)) = (parts.next(), parts.next()) {
            if let [before_mode, after_mode, before, after, _] = about.trim_start_matches(':').split(' ').collect::<Vec<_>>()[..] {
                let (before, after) = (format!("{before_mode} {before}"), format!("{after_mode} {after}"));
                files.push(Differing { before, after, path: path.to_owned() });
            }
        }
        Ok(files)
    }

    /// Runs Git with an index that is only for this, so that the one of the snapshots stays.
    fn aside(&self, agent_id: &str, folder: &Path, arguments: &[&str], input: Option<String>) -> Result<String, String> {
        let mut command = self.git(agent_id, folder)?;
        command.env("GIT_INDEX_FILE", self.root.join(agent_id).join("aside-index")).args(arguments);
        git::run_command(command, input.map(String::into_bytes))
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
        if !own.join("objects/info/alternates").exists() {
            self.prepare(agent_id, folder)?; // Git takes the folder for no repository without it.
        }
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
        let folder = dir.path().to_owned();
        thread::spawn(move || sender.send(snapshots.before_all("x", &folder)));
        assert_eq!(base.recv_timeout(Duration::from_secs(10)).unwrap().as_deref(), Some("tree"));
    }
}
