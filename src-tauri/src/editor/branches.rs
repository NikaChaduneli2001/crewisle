//! The branches of a repository. Another one is looked at without checking it out, so nothing in
//! the folder changes while agents work there.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::State;

use crate::{
    agents::{self, Agent, Runtime, Status},
    changes::{self, Change, Files, Sides, Snapshots, MAX_FILES},
    database::{Database, Db},
    error::{AppError, AppResult},
    projects::git,
};

const MAX_BRANCHES: usize = 500;
const MAX_HISTORY: &str = "-200";

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branches {
    /// Absent when a commit is checked out instead of a branch.
    current: Option<String>,
    /// The one that the others are measured by.
    main: Option<String>,
    /// The latest first.
    branches: Vec<Branch>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    name: String,
    /// Only a remote has it, as far as this repository knows.
    remote: bool,
    /// Of its latest commit, in seconds since 1970.
    time: i64,
    subject: String,
    /// In commits, measured by the main one. Absent if that is not known.
    ahead: Option<u32>,
    behind: Option<u32>,
    /// Another folder that has it checked out.
    elsewhere: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Commit {
    id: String,
    author: String,
    /// In seconds since 1970.
    time: i64,
    subject: String,
    /// What the file was called then.
    path: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Author {
    /// Absent for a line that is not committed yet.
    commit: Option<String>,
    author: String,
    time: i64,
    subject: String,
}

fn tool(problem: String) -> AppError {
    AppError::Tool(problem)
}

fn current(folder: &Path) -> Option<String> {
    Some(git::run(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok()?.trim().to_owned())
}

/// The branch that the others come from: the one that the remote names, or else the usual names.
fn main_branch(folder: &Path) -> Option<String> {
    let has = |name: &str| git::run(folder, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{name}")]).is_ok();
    let named = git::run(folder, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]).ok();
    let named = named.and_then(|name| name.trim().strip_prefix("origin/").map(str::to_owned));
    named.into_iter().chain(["main".into(), "master".into()]).find(|name| has(name))
}

fn list(folder: &Path) -> AppResult<Branches> {
    let (current, main) = (current(folder), main_branch(folder));
    let read = |distance: &str| {
        let format = format!("%(refname)%00%(committerdate:unix)%00%(worktreepath)%00{distance}%00%(subject)");
        let (limit, format) = (format!("--count={MAX_BRANCHES}"), format!("--format={format}"));
        git::run(folder, &["for-each-ref", "--sort=-committerdate", &limit, &format, "refs/heads", "refs/remotes"])
    };
    // An older Git can't tell the distance.
    let listed = main.as_ref().and_then(|main| read(&format!("%(ahead-behind:refs/heads/{main})")).ok());
    let listed = listed.map_or_else(|| read(""), Ok).map_err(tool)?;
    let here = git::run(folder, &["rev-parse", "--show-toplevel"]).map(|path| PathBuf::from(path.trim_end_matches('\n'))).ok();

    let mut branches = Vec::new();
    for line in listed.lines() {
        let [name, time, place, distance, subject] = line.splitn(5, '\0').collect::<Vec<_>>()[..] else { continue };
        let (remote, name) = match (name.strip_prefix("refs/heads/"), name.strip_prefix("refs/remotes/")) {
            (Some(name), _) => (false, name),
            (_, Some(name)) if !name.ends_with("/HEAD") => (true, name),
            _ => continue,
        };
        let mut counts = distance.split(' ').map(|count| count.parse().ok());
        let (ahead, behind) = (counts.next().flatten(), counts.next().flatten());
        let elsewhere = Some(place).filter(|place| !place.is_empty()).map(PathBuf::from).filter(|place| Some(place) != here.as_ref());
        branches.push(Branch { name: name.into(), remote, time: time.parse().unwrap_or(0), subject: subject.into(), ahead, behind, elsewhere });
    }
    let own: Vec<_> = branches.iter().filter(|branch| !branch.remote).map(|branch| branch.name.clone()).collect();
    branches.retain(|branch| !branch.remote || !branch.name.split_once('/').is_some_and(|(_, name)| own.iter().any(|own| own == name)));
    Ok(Branches { current, main, branches })
}

/// The commit that a name stands for. It reaches Git as nothing else, whatever it says.
fn commit(folder: &Path, revision: &str) -> AppResult<String> {
    let name = format!("{revision}^{{commit}}");
    let found = git::run(folder, &["rev-parse", "--verify", "--quiet", "--end-of-options", &name]);
    let found = found.ok().and_then(|found| found.lines().last().map(str::to_owned));
    found.filter(|id| !id.is_empty()).ok_or_else(|| AppError::Invalid(format!("{revision} is no longer there")))
}

/// What is in the folder on another branch.
fn files(folder: &Path, revision: &str) -> AppResult<Files> {
    let commit = commit(folder, revision)?;
    let listed = git::run(folder, &["ls-tree", "-r", "-z", "--name-only", &commit]).map_err(tool)?;
    let mut paths: Vec<_> = listed.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect();
    let more = paths.len() > MAX_FILES;
    paths.truncate(MAX_FILES);
    Ok(Files { paths, more })
}

/// What makes the folder as it is now differ from another branch.
fn compare(snapshots: &Snapshots, agent: &Agent, folder: &Path, revision: &str) -> AppResult<Vec<Change>> {
    let tree = format!("{}^{{tree}}", commit(folder, revision)?);
    let tree = git::run(folder, &["rev-parse", &tree]).map_err(tool)?;
    let now = snapshots.now(&agent.id, folder).map_err(tool)?;
    changes::compare(snapshots, agent, folder, tree.trim(), &now).map_err(tool)
}

/// A file as it is there, and as it is in the folder.
fn read(snapshots: &Snapshots, agent: &Agent, folder: &Path, revision: &str, path: &str) -> AppResult<Sides> {
    let commit = commit(folder, revision)?;
    let before = changes::former(snapshots, agent, folder, &commit, path).map_err(tool)?;
    let (after, version) = changes::current(folder, path)?;
    Ok(Sides { before, after, version })
}

/// The agents that are at work in the folder, whose files would change under them.
fn at_work(db: &Database, runtime: &Runtime, folder: &Path) -> AppResult<Vec<String>> {
    let top = |path: &Path| git::run(path, &["rev-parse", "--show-toplevel"]).ok();
    let here = top(folder);
    let busy = |agent: &Agent| matches!(agent.status, Status::Starting | Status::Running | Status::WaitingApproval);
    let working = agents::list(db, runtime)?.into_iter().filter(|agent| agent.connected && busy(agent));
    let is_here = |agent: &Agent| agents::place(db, &agent.id).is_ok_and(|(_, place)| place == folder || top(&place) == here);
    Ok(working.filter(is_here).map(|agent| agent.name).collect())
}

/// Checks out a branch, or makes one from what is checked out. Git refuses what would lose changes.
fn switch(folder: &Path, name: &str, make: bool) -> AppResult<()> {
    let checked = git::run(folder, &["check-ref-format", "--branch", name]);
    if checked.is_err() || name.starts_with('-') || name.starts_with('@') {
        return Err(AppError::Invalid(format!("“{name}” can't be the name of a branch")));
    }
    let own = format!("refs/heads/{name}");
    let has_own = git::run(folder, &["rev-parse", "--verify", "--quiet", &own]).is_ok();
    let arguments: &[&str] = match (make, has_own, name.split_once('/')) {
        (true, true, _) => return Err(AppError::Invalid(format!("There is a branch {name} already"))),
        (true, false, _) => &["switch", "--no-track", "-c", name],
        (false, true, _) => &["switch", "--no-guess", name],
        // Only the remote has it, so it gets a branch here that goes with that one.
        (false, false, Some(_)) => &["switch", "--track", name],
        (false, false, None) => return Err(AppError::Invalid(format!("{name} is no longer there"))),
    };
    let complaint = |problem: String| match problem.contains("would be overwritten") {
        true => tool("Files that are not committed would be overwritten. Commit them first.".into()),
        false => tool(problem),
    };
    git::run(folder, arguments).map(drop).map_err(complaint)
}

/// The commits that changed a file, the latest first, also from when it had another name.
fn history(folder: &Path, path: &str) -> AppResult<Vec<Commit>> {
    let format = "--format=%x01%H%x00%an%x00%at%x00%s";
    let arguments = ["log", "--follow", "--relative", "--no-show-signature", MAX_HISTORY, format, "--name-only", "-z", "--", path];
    let listed = match git::run(folder, &arguments) {
        Ok(listed) => listed,
        Err(problem) if changes::is_no_repository(&problem) || problem.contains("does not have any commits") => return Ok(vec![]),
        Err(problem) => return Err(tool(problem)),
    };
    let read = |entry: &str| {
        let [id, author, time, subject, rest] = entry.splitn(5, '\0').collect::<Vec<_>>()[..] else { return None };
        let named = rest.split('\0').map(|name| name.trim_start_matches('\n')).find(|name| !name.is_empty()).unwrap_or(path);
        Some(Commit { id: id.into(), author: author.into(), time: time.parse().ok()?, subject: subject.into(), path: named.into() })
    };
    Ok(listed.split('\x01').filter_map(read).collect())
}

/// Who wrote a line, counted from 1, and when. `text` is what the file says in the window.
fn author(folder: &Path, path: &str, line: u32, text: Option<String>) -> Option<Author> {
    let range = format!("{line},{line}");
    let mut command = git::command(folder).ok()?;
    command.args(["blame", "--porcelain", "-L", &range]);
    if text.is_some() {
        command.args(["--contents", "-"]);
    }
    command.args(["--", path]);
    let told = git::run_command(command, text.map(String::into_bytes)).ok()?;
    let value = |key: &str| told.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(' ')).unwrap_or_default();
    let id = told.split(' ').next()?;
    let is_committed = id.chars().any(|digit| digit != '0');
    Some(Author {
        commit: is_committed.then(|| id.to_owned()),
        author: value("author").into(),
        time: value("author-time").parse().ok()?,
        subject: value("summary").into(),
    })
}

#[tauri::command(async)]
pub fn list_branches(db: State<'_, Db>, id: String) -> AppResult<Branches> {
    list(&agents::place(&db, &id)?.1)
}

#[tauri::command(async)]
pub fn list_branch_files(db: State<'_, Db>, id: String, revision: String) -> AppResult<Files> {
    files(&agents::place(&db, &id)?.1, &revision)
}

#[tauri::command(async)]
pub fn compare_branch(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, revision: String) -> AppResult<Vec<Change>> {
    let (agent, folder) = agents::place(&db, &id)?;
    compare(runtime.snapshots(), &agent, &folder, &revision)
}

#[tauri::command(async)]
pub fn read_branch_file(
    db: State<'_, Db>,
    runtime: State<'_, Runtime>,
    id: String,
    revision: String,
    path: String,
) -> AppResult<Sides> {
    let (agent, folder) = agents::place(&db, &id)?;
    read(runtime.snapshots(), &agent, &folder, &revision, &path)
}

#[tauri::command(async)]
pub fn switch_branch(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, name: String, make: bool) -> AppResult<()> {
    let (_, folder) = agents::place(&db, &id)?;
    let busy = at_work(&db, &runtime, &folder)?;
    // A new branch leaves the files as they are, but an agent would commit to another one than it thinks.
    if let Some((first, more)) = busy.split_first() {
        let who = if more.is_empty() { format!("{first} is") } else { format!("{first} and {} more are", more.len()) };
        return Err(AppError::Invalid(format!("{who} working in this folder. Switch when that is done.")));
    }
    switch(&folder, &name, make)
}

#[tauri::command(async)]
pub fn list_file_history(db: State<'_, Db>, id: String, path: String) -> AppResult<Vec<Commit>> {
    history(&agents::place(&db, &id)?.1, &path)
}

/// Nothing if Git does not know the file.
#[tauri::command(async)]
pub fn get_line_author(db: State<'_, Db>, id: String, path: String, line: u32, text: Option<String>) -> AppResult<Option<Author>> {
    Ok(author(&agents::place(&db, &id)?.1, &path, line, text))
}

#[cfg(test)]
mod tests;
