//! What an agent has changed in its folder, and the code there. Files are only written when the
//! person saves what they changed in one.

pub mod made;
pub mod save;
mod snapshots;

use std::{
    collections::{BTreeSet, HashMap},
    fmt, fs,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use serde::{Deserialize, Serialize};
use tauri::State;

pub use snapshots::{LeftOut, Snapshots};

use crate::{
    agents::{self, Agent, Runtime},
    database::Db,
    error::{AppError, AppResult},
    projects::git,
};

/// More than this is no code that someone reads.
pub const MAX_TEXT: u64 = 2 * 1024 * 1024;
const MAX_CHANGES: usize = 1000;
pub const MAX_FILES: usize = 20_000;
/// Folders that hold what was installed or built, for projects where Git does not say so.
const NOT_CODE: [&str; 4] = [".git", "node_modules", "target", ".venv"];

/// Since when changes count.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Since {
    /// The start of the agent's task, whether or not it has committed since. What it has pushed is
    /// done with and does not count any more, and neither does what is on another branch.
    Task,
    Commit,
    /// Where the agent's own branch began.
    Branch,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Changes {
    Known {
        /// Not always what was asked for: the start of a task is only known if Crewisle saw it.
        since: Since,
        /// Why something of the task is left out, if it is.
        left_out: Option<LeftOut>,
        /// The first of them, by path.
        files: Vec<Change>,
        count: usize,
        added: u64,
        removed: u64,
    },
    NotRepository,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    path: String,
    /// What a renamed file was called before.
    old_path: Option<String>,
    kind: Kind,
    /// In lines. Absent for what is not text.
    added: Option<u64>,
    removed: Option<u64>,
}

impl Change {
    pub fn path(&self) -> &str {
        &self.path
    }

    #[cfg(test)]
    pub fn new(path: &str, added: u64, removed: u64) -> Self {
        Self { path: path.into(), old_path: None, kind: Kind::Modified, added: Some(added), removed: Some(removed) }
    }
}

/// As one line for an agent, such as `src/mail.js (new, +14 -0)`.
impl fmt::Display for Change {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        match (self.kind, &self.old_path) {
            (Kind::Added, _) => write!(to, "{} (new", self.path)?,
            (Kind::Deleted, _) => write!(to, "{} (deleted", self.path)?,
            (Kind::Renamed, Some(old)) => write!(to, "{} (was {old}", self.path)?,
            _ => write!(to, "{} (changed", self.path)?,
        }
        match (self.added, self.removed) {
            (Some(added), Some(removed)) => write!(to, ", +{added} -{removed})"),
            _ => write!(to, ")"),
        }
    }
}

/// One file before and after.
#[derive(Debug, PartialEq, Serialize)]
pub struct Sides {
    pub before: Content,
    pub after: Content,
    /// Which state of the file `after` is. Absent for one that is gone or can't be edited here.
    pub version: Option<String>,
}

/// How many files the person has changed in the window and not saved.
#[derive(Default)]
pub struct Unsaved(AtomicUsize);

impl Unsaved {
    pub fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Missing,
    Text { text: String },
    Binary,
    TooLarge,
    /// Another repository, of which Git only knows the commit.
    Submodule,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Files {
    pub paths: Vec<String>,
    /// There are more than are listed.
    pub more: bool,
}

pub fn is_no_repository(problem: &str) -> bool {
    problem.contains("not a git repository")
}

/// What to compare with.
struct Base {
    since: Since,
    tree: String,
    left_out: Option<LeftOut>,
}

fn base(snapshots: &Snapshots, agent: &Agent, folder: &Path, since: Since) -> AppResult<Base> {
    let tree = |of: &str| git::run(folder, &["rev-parse", "--verify", "--quiet", &format!("{of}^{{tree}}")]);
    let known = match since {
        Since::Task => snapshots.before(&agent.id, folder),
        Since::Branch if agent.worktree_path.is_some() => git::run(&agent.project_path, &["rev-parse", "HEAD"])
            .and_then(|project| git::run(folder, &["merge-base", "HEAD", project.trim()]))
            .and_then(|fork| tree(fork.trim()))
            .ok()
            .map(|tree| (tree, None)),
        _ => None,
    };
    if let Some((tree, left_out)) = known {
        return Ok(Base { since, tree: tree.trim().to_owned(), left_out });
    }
    // Without a commit everything is new.
    let last = tree("HEAD").or_else(|_| git::empty_tree(folder)).map_err(AppError::Tool)?;
    Ok(Base { since: Since::Commit, tree: last.trim().to_owned(), left_out: None })
}

fn list(snapshots: &Snapshots, agent: &Agent, folder: &Path, since: Since) -> AppResult<Changes> {
    let now = match snapshots.now(&agent.id, folder) {
        Ok(now) => now,
        Err(problem) if is_no_repository(&problem) => return Ok(Changes::NotRepository),
        Err(problem) => return Err(AppError::Tool(format!("The changes could not be read: {problem}"))),
    };
    let Base { since, tree, left_out } = base(snapshots, agent, folder, since)?;
    let mut files = compare(snapshots, agent, folder, &tree, &now).map_err(AppError::Tool)?;
    let (count, added, removed) = (files.len(), sum(&files, |file| file.added), sum(&files, |file| file.removed));
    files.truncate(MAX_CHANGES);
    Ok(Changes::Known { since, left_out, files, count, added, removed })
}

fn sum(files: &[Change], lines: fn(&Change) -> Option<u64>) -> u64 {
    files.iter().filter_map(lines).sum()
}

/// What differs between two trees.
pub fn compare(snapshots: &Snapshots, agent: &Agent, folder: &Path, before: &str, now: &str) -> Result<Vec<Change>, String> {
    let mut compare = snapshots.git(&agent.id, folder)?;
    compare.args(["diff-tree", "-r", "-z", "-M", "--raw", "--numstat", "--relative", "--no-ext-diff", before, now]);
    let mut files = parse(&git::run_command(compare, None)?);
    // A commit can have what a snapshot leaves out, such as a very large file. That is not gone.
    let is_there = |path: &str| folder.join(path).symlink_metadata().is_ok_and(|about| !about.is_dir());
    files.retain(|file| file.kind != Kind::Deleted || !is_there(&file.path));
    Ok(files)
}

/// What was changed since an agent's task began, by whomever, and how many lines that are in all.
/// Unlike in the window, what has been pushed counts: another agent may be asked to look at it.
/// Nothing if that is not known, as without Git.
pub fn since_task(snapshots: &Snapshots, agent: &Agent, folder: &Path) -> Option<(Vec<Change>, u64)> {
    let start = snapshots.before_all(&agent.id, folder)?;
    let now = snapshots.now(&agent.id, folder).ok()?;
    let mut files = compare(snapshots, agent, folder, &start, &now).ok()?;
    let lines = sum(&files, |file| file.added) + sum(&files, |file| file.removed);
    files.truncate(MAX_CHANGES);
    Some((files, lines))
}

/// Reads the list of files, and the list with their lines that comes after it.
fn parse(output: &str) -> Vec<Change> {
    let mut parts = output.split('\0');
    let mut files = Vec::new();
    let mut lines = HashMap::new();
    while let Some(part) = parts.next() {
        if let Some(about) = part.strip_prefix(':') {
            let kind = match about.rsplit(' ').next().and_then(|status| status.chars().next()) {
                Some('A') => Kind::Added,
                Some('D') => Kind::Deleted,
                Some('R') => Kind::Renamed,
                _ => Kind::Modified,
            };
            let old_path = if kind == Kind::Renamed { parts.next().map(str::to_owned) } else { None };
            let Some(path) = parts.next() else { break };
            files.push(Change { path: path.to_owned(), old_path, kind, added: None, removed: None });
        } else if let [added, removed, path] = part.splitn(3, '\t').collect::<Vec<_>>()[..] {
            // A renamed file has both of its names after that.
            let path = if path.is_empty() { parts.nth(1).unwrap_or_default() } else { path };
            lines.insert(path, (added.parse().ok(), removed.parse().ok()));
        }
    }
    for file in &mut files {
        (file.added, file.removed) = lines.get(file.path.as_str()).copied().unwrap_or_default();
    }
    files
}

fn read(
    snapshots: &Snapshots,
    agent: &Agent,
    folder: &Path,
    since: Since,
    path: &str,
    old_path: Option<&str>,
) -> AppResult<Sides> {
    let (after, version) = current(folder, path)?;
    match git::run(folder, &["rev-parse", "--git-dir"]) {
        // There is nothing to compare with, so nothing counts as changed.
        Err(problem) if is_no_repository(&problem) => return Ok(Sides { before: after.clone(), after, version }),
        result => result.map_err(AppError::Tool)?,
    };
    let Base { tree, .. } = base(snapshots, agent, folder, since)?;
    let before = former(snapshots, agent, folder, &tree, old_path.unwrap_or(path)).map_err(AppError::Tool)?;
    Ok(Sides { before, after, version })
}

/// A file as it was in `tree`.
pub fn former(snapshots: &Snapshots, agent: &Agent, folder: &Path, tree: &str, path: &str) -> Result<Content, String> {
    let git = |arguments: &[&str]| {
        let mut command = snapshots.git(&agent.id, folder)?;
        command.args(arguments);
        git::run_command(command, None)
    };
    let entry = git(&["ls-tree", "-l", "-z", tree, "--", path])?;
    let about: Vec<_> = entry.split('\t').next().unwrap_or_default().split_whitespace().collect();
    match about[..] {
        [_, "blob", id, size] if size.parse().is_ok_and(|size: u64| size <= MAX_TEXT) => {
            Ok(content(git(&["cat-file", "blob", id])?))
        }
        [_, "blob", ..] => Ok(Content::TooLarge),
        [_, "commit", ..] => Ok(Content::Submodule),
        _ => Ok(Content::Missing),
    }
}

/// Where a file is, if that is really in the folder.
pub fn locate(folder: &Path, path: &str) -> AppResult<PathBuf> {
    let is_inside = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
    let full = folder.join(path);
    let parent = full.parent().unwrap_or(folder).canonicalize()?;
    if path.is_empty() || !is_inside || !parent.starts_with(folder.canonicalize()?) {
        return Err(AppError::Invalid(format!("{path} is not in the agent's folder")));
    }
    Ok(full)
}

/// Where something new would be, along with the folders on the way there, which are made.
pub fn prepare(folder: &Path, path: &str) -> AppResult<PathBuf> {
    let parts: Vec<_> = Path::new(path).components().collect();
    let is_plain = parts.iter().all(|part| matches!(part, Component::Normal(name) if !name.eq_ignore_ascii_case(".git")));
    if parts.is_empty() || !is_plain {
        return Err(AppError::Invalid(format!("“{path}” can't be a name here")));
    }
    let full = folder.join(path);
    let parent = full.parent().unwrap_or(folder);
    // What is there already must not lead out of the folder, or the new folders would be elsewhere.
    let known = parent.ancestors().find(|place| place.symlink_metadata().is_ok()).unwrap_or(folder);
    if !known.canonicalize()?.starts_with(folder.canonicalize()?) {
        return Err(AppError::Invalid(format!("{path} is not in the agent's folder")));
    }
    if !known.is_dir() {
        return Err(AppError::Invalid(format!("{} is a file", known.strip_prefix(folder).unwrap_or(known).display())));
    }
    fs::create_dir_all(parent)?;
    Ok(full)
}

/// A file as it is on the disk, and which state that is if it can be edited here.
pub fn current(folder: &Path, path: &str) -> AppResult<(Content, Option<String>)> {
    let Ok(about) = folder.join(path).symlink_metadata() else { return Ok((Content::Missing, None)) };
    let full = locate(folder, path)?;
    if about.is_symlink() {
        // As Git sees it. What it leads to can be anywhere.
        return Ok((Content::Text { text: fs::read_link(&full)?.to_string_lossy().into_owned() }, None));
    }
    if about.is_dir() {
        return Ok((Content::Submodule, None));
    }
    if about.len() > MAX_TEXT || !about.is_file() {
        return Ok((Content::TooLarge, None));
    }
    let bytes = fs::read(&full)?;
    let version = save::version(&bytes);
    match String::from_utf8(bytes) {
        Ok(text) => {
            let content = content(text);
            let can_edit = content != Content::Binary && !about.permissions().readonly();
            Ok((content, can_edit.then_some(version)))
        }
        // It can be read, but saving it would replace what is not understood here.
        Err(error) => Ok((content(String::from_utf8_lossy(error.as_bytes()).into_owned()), None)),
    }
}

fn content(text: String) -> Content {
    if text.contains('\0') { Content::Binary } else { Content::Text { text } }
}

/// The project's files, without those that Git ignores.
pub fn files(folder: &Path) -> AppResult<Files> {
    let paths = match listed(folder) {
        Ok(paths) => paths,
        Err(problem) if is_no_repository(&problem) => walk(folder),
        Err(problem) => return Err(AppError::Tool(problem)),
    };
    let more = paths.len() > MAX_FILES;
    Ok(Files { paths: paths.into_iter().take(MAX_FILES).collect(), more })
}

/// The files of a repository, as Git tells them.
fn listed(folder: &Path) -> Result<BTreeSet<String>, String> {
    let list = |arguments: &[&str]| git::run(folder, &[&["ls-files", "-z"], arguments].concat());
    let all = list(&["--cached", "--others", "--exclude-standard"])?;
    let mut paths: BTreeSet<_> =
        all.split('\0').filter(|path| !path.is_empty() && !path.ends_with('/')).map(String::from).collect();
    for gone in list(&["--deleted"]).unwrap_or_default().split('\0') {
        paths.remove(gone);
    }
    Ok(paths)
}

/// The files of a folder that is no repository. Those inside it are asked themselves, or what they
/// ignore, such as builds and worktrees, would leave no room for the code.
fn walk(folder: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut open = vec![PathBuf::new()];
    while let Some(inner) = open.pop().filter(|_| found.len() <= MAX_FILES) {
        let full = folder.join(&inner);
        let repository = if full.join(".git").exists() { listed(&full).ok() } else { None };
        if let Some(paths) = repository {
            found.extend(paths.iter().map(|path| inner.join(path).to_string_lossy().into_owned()));
            continue;
        }
        for entry in fs::read_dir(full).into_iter().flatten().flatten() {
            let (name, path) = (entry.file_name(), inner.join(entry.file_name()));
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !NOT_CODE.iter().any(|skipped| name == *skipped) => open.push(path),
                Ok(kind) if !kind.is_dir() => drop(found.insert(path.to_string_lossy().into_owned())),
                _ => {}
            }
        }
    }
    found
}

#[tauri::command(async)]
pub fn list_changes(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, since: Since) -> AppResult<Changes> {
    let (agent, folder) = agents::place(&db, &id)?;
    list(runtime.snapshots(), &agent, &folder, since)
}

#[tauri::command(async)]
pub fn read_file(
    db: State<'_, Db>,
    runtime: State<'_, Runtime>,
    id: String,
    since: Since,
    path: String,
    old_path: Option<String>,
) -> AppResult<Sides> {
    let (agent, folder) = agents::place(&db, &id)?;
    read(runtime.snapshots(), &agent, &folder, since, &path, old_path.as_deref())
}

/// Saves what the person made of a file, and tells which state of it that is. `version` is the one
/// they have seen, or none if the file was gone. If it is another by now, nothing is written and
/// nothing returned.
#[tauri::command(async)]
pub fn save_file(
    db: State<'_, Db>,
    id: String,
    path: String,
    text: String,
    version: Option<String>,
) -> AppResult<Option<String>> {
    let folder = agents::place(&db, &id)?.1;
    if version.is_none() {
        prepare(&folder, &path)?; // Its folder can be gone as well.
    }
    save::save(&folder, &path, &text, version.as_deref())
}

/// Only the window knows what is not saved, and quitting asks about it.
#[tauri::command]
pub fn note_unsaved(unsaved: State<'_, Unsaved>, count: usize) {
    unsaved.0.store(count, Ordering::Relaxed);
}

#[tauri::command(async)]
pub fn list_files(db: State<'_, Db>, id: String) -> AppResult<Files> {
    files(&agents::place(&db, &id)?.1)
}

/// The state of the folder an agent works in, which can be a worktree with its own branch.
#[tauri::command(async)]
pub fn get_agent_git(db: State<'_, Db>, id: String) -> AppResult<git::GitStatus> {
    Ok(git::status(&agents::place(&db, &id)?.1))
}

#[cfg(test)]
mod tests;
