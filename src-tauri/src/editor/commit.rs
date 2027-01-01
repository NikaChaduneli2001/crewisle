//! What a commit would hold, and committing and pushing it. Nothing here happens by itself: each is
//! a button that the person presses.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, State};

use super::message;
use crate::{
    agents::{self, Runtime},
    changes,
    cli::Cli,
    database::Db,
    environment,
    error::{AppError, AppResult},
    events::{announce, PROJECTS_CHANGED},
    process::{self, Finished},
    projects::git,
    DataDir,
};

/// A commit can run the project's own checks, and a push can send a lot.
const LIMIT: Duration = Duration::from_secs(300);
const MAX_COMPLAINT: usize = 700;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed,
    /// Two branches changed it, and someone has to decide.
    Conflict,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    path: String,
    old_path: Option<String>,
    kind: Kind,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staging {
    is_repository: bool,
    branch: Option<String>,
    /// The branch of the remote that it goes with, if it has been pushed before.
    upstream: Option<String>,
    has_remote: bool,
    ahead: u32,
    behind: u32,
    staged: Vec<Item>,
    /// What is changed and not staged. A file can be in both.
    unstaged: Vec<Item>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Committed {
    id: String,
    subject: String,
    files: usize,
    /// Why it was not pushed, if it should have been. The commit is there all the same.
    not_pushed: Option<String>,
}

fn kind(letter: char) -> Kind {
    match letter {
        'A' | '?' => Kind::Added,
        'D' => Kind::Deleted,
        'R' | 'C' => Kind::Renamed,
        'U' => Kind::Conflict,
        _ => Kind::Modified,
    }
}

fn parse(output: &str, prefix: &str) -> Staging {
    let mut it = Staging { is_repository: true, ..Default::default() };
    let inside = |path: &str| path.strip_prefix(prefix).unwrap_or(path).to_owned();
    let mut parts = output.split('\0');
    while let Some(part) = parts.next() {
        let Some((sort, rest)) = part.split_once(' ') else { continue };
        match sort {
            "#" => {
                if let Some(head) = rest.strip_prefix("branch.head ") {
                    it.branch = (head != "(detached)").then(|| head.to_owned());
                } else if let Some(upstream) = rest.strip_prefix("branch.upstream ") {
                    it.upstream = Some(upstream.to_owned());
                } else if let Some(counts) = rest.strip_prefix("branch.ab ") {
                    let mut counts = counts.split(' ').map(|count| count[1..].parse().unwrap_or(0));
                    (it.ahead, it.behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
                }
            }
            "1" | "2" => {
                let Some(path) = rest.splitn(if sort == "1" { 8 } else { 9 }, ' ').last() else { continue };
                let old_path = if sort == "2" { parts.next().map(inside) } else { None };
                let mut letters = rest.chars();
                for (letter, list) in [(letters.next(), &mut it.staged), (letters.next(), &mut it.unstaged)] {
                    if let Some(letter) = letter.filter(|letter| *letter != '.') {
                        let old_path = old_path.clone().filter(|_| matches!(letter, 'R' | 'C'));
                        list.push(Item { path: inside(path), old_path, kind: kind(letter) });
                    }
                }
            }
            "u" => {
                let Some(path) = rest.splitn(10, ' ').last() else { continue };
                it.unstaged.push(Item { path: inside(path), old_path: None, kind: Kind::Conflict });
            }
            "?" => it.unstaged.push(Item { path: inside(rest), old_path: None, kind: Kind::Added }),
            _ => {}
        }
    }
    it
}

fn staging(folder: &Path) -> AppResult<Staging> {
    let prefix = match git::run(folder, &["rev-parse", "--show-prefix"]) {
        Ok(prefix) => prefix,
        Err(problem) if changes::is_no_repository(&problem) => return Ok(Staging::default()),
        Err(problem) => return Err(AppError::Tool(problem)),
    };
    let told = git::run(folder, &["status", "--porcelain=v2", "--branch", "--untracked-files=all", "-z", "--", "."]);
    let mut it = parse(&told.map_err(AppError::Tool)?, prefix.trim_end_matches('\n'));
    it.has_remote = git::run(folder, &["remote"]).is_ok_and(|remotes| !remotes.trim().is_empty());
    Ok(it)
}

/// Runs Git the way the person's own terminal would, since it can start their hooks and ask their
/// keys. `Err` has all that it said, as what a hook has to say is rarely in the first line.
fn run(folder: &Path, arguments: &[&str], input: Option<&str>) -> AppResult<String> {
    const OWN: [&str; 5] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "PATH", "LC_ALL"];
    let mut command = git::command(folder).map_err(AppError::Tool)?;
    command.envs(environment::variables().iter().filter(|(name, _)| !OWN.iter().any(|own| *name == own)));
    command.env_remove("GIT_OPTIONAL_LOCKS").env("GIT_TERMINAL_PROMPT", "0").env("GIT_EDITOR", "true").args(arguments);
    let finished = process::run_with(command, input.map(|text| text.as_bytes().to_vec()), LIMIT);
    let Finished { success, stdout, stderr } = finished.map_err(AppError::Tool)?;
    if success {
        return Ok(stdout);
    }
    let said = [stderr.trim(), stdout.trim()].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
    let end = said.len().saturating_sub(MAX_COMPLAINT);
    let end = if end == 0 { &said[..] } else { said[said.ceil_char_boundary(end)..].split_once('\n').map_or("", |(_, rest)| rest) };
    Err(AppError::Tool(if end.is_empty() { "Git gave no reason".into() } else { end.to_owned() }))
}

fn has_commit(folder: &Path) -> bool {
    git::run(folder, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
}

/// Puts files into the next commit, or takes them out of it again. They themselves stay as they are.
fn stage(folder: &Path, paths: &[String], staged: bool) -> AppResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let arguments: &[&str] = match (staged, has_commit(folder)) {
        (true, _) => &["add", "--all"],
        (false, true) => &["reset", "--quiet"],
        (false, false) => &["rm", "--cached", "--quiet", "-r"],
    };
    let listed = paths.join("\0");
    let from = ["--pathspec-from-file=-", "--pathspec-file-nul"];
    run(folder, &[&["--literal-pathspecs"], arguments, &from[..]].concat(), Some(&listed)).map(drop)
}

/// Commits what is staged, or everything if nothing is.
fn commit(folder: &Path, text: &str) -> AppResult<Committed> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Invalid("A commit needs a message".into()));
    }
    let before = staging(folder)?;
    if before.unstaged.iter().any(|item| item.kind == Kind::Conflict) {
        return Err(AppError::Invalid("Some files still have a conflict. Resolve it and stage them first.".into()));
    }
    let all: BTreeSet<_> = before.unstaged.iter().flat_map(|item| [Some(&item.path), item.old_path.as_ref()]).flatten().cloned().collect();
    let all: Vec<_> = if before.staged.is_empty() { all.into_iter().collect() } else { vec![] };
    if before.staged.is_empty() && all.is_empty() {
        return Err(AppError::Invalid("There is nothing to commit".into()));
    }
    // The repository can be larger than the folder, and a commit takes all that is staged in it.
    let everywhere = git::run(folder, &["diff", "--cached", "--name-only", "--no-relative", "-z"]).map_err(AppError::Tool)?;
    let here = git::run(folder, &["diff", "--cached", "--name-only", "--relative", "-z"]).map_err(AppError::Tool)?;
    if everywhere.matches('\0').count() > here.matches('\0').count() {
        return Err(AppError::Invalid("Files outside of this folder are staged too. Commit in the terminal.".into()));
    }
    stage(folder, &all, true)?;
    if let Err(error) = run(folder, &["commit", "--quiet", "--cleanup=whitespace", "--file=-"], Some(text)) {
        // As it was before, since the person did not stage these.
        let _ = stage(folder, &all, false);
        return Err(error);
    }
    let id = git::run(folder, &["rev-parse", "HEAD"]).map_err(AppError::Tool)?.trim().to_owned();
    let files = if all.is_empty() { before.staged.len() } else { all.len() };
    Ok(Committed { id, subject: text.lines().next().unwrap_or_default().into(), files, not_pushed: None })
}

/// Sends the branch to its remote. It never overwrites what is there.
fn push(folder: &Path) -> AppResult<()> {
    let now = staging(folder)?;
    let branch = now.branch.ok_or_else(|| AppError::Invalid("No branch is checked out, so there is nothing to push".into()))?;
    let pushed = if now.upstream.is_some() {
        run(folder, &["push", "--quiet"], None)
    } else {
        let remotes = git::run(folder, &["remote"]).map_err(AppError::Tool)?;
        let remote = remotes.lines().find(|name| *name == "origin").or(remotes.lines().next());
        let remote = remote.ok_or_else(|| AppError::Invalid("This repository has no remote to push to".into()))?;
        run(folder, &["push", "--quiet", "--set-upstream", remote, &format!("refs/heads/{branch}")], None)
    };
    pushed.map(drop).map_err(|error| match error.to_string() {
        text if text.contains("fetch first") || text.contains("non-fast-forward") => {
            AppError::Tool("The remote has commits that are not here. Pull them in the terminal first.".into())
        }
        _ => error,
    })
}

/// Takes back a commit that was just made. Its changes stay in the files, and its message is
/// returned to be used again.
fn undo(folder: &Path, id: &str) -> AppResult<String> {
    let git = |arguments: &[&str]| git::run(folder, arguments).map_err(AppError::Tool);
    if git(&["rev-parse", "HEAD"])?.trim() != id {
        return Err(AppError::Invalid("Something else was committed since, so this stays".into()));
    }
    if !git(&["branch", "--remotes", "--contains", id])?.trim().is_empty() {
        return Err(AppError::Invalid("It was pushed already, so it stays".into()));
    }
    let message = git(&["log", "-1", "--no-show-signature", "--format=%B", id])?.trim().to_owned();
    match git(&["rev-list", "--parents", "-n", "1", id])?.split_whitespace().count() {
        2 => run(folder, &["reset", "--quiet", "--mixed", "HEAD~1"], None)?,
        1 => run(folder, &["update-ref", "-d", "HEAD", id], None)?,
        _ => return Err(AppError::Invalid("It joins two branches, so it stays".into())),
    };
    Ok(message)
}

fn place(db: &Db, id: &str) -> AppResult<PathBuf> {
    Ok(agents::place(db, id)?.1)
}

#[tauri::command(async)]
pub fn get_staging(db: State<'_, Db>, id: String) -> AppResult<Staging> {
    staging(&place(&db, &id)?)
}

#[tauri::command(async)]
pub fn stage_files(db: State<'_, Db>, id: String, paths: Vec<String>, staged: bool) -> AppResult<()> {
    stage(&place(&db, &id)?, &paths, staged)
}

/// Has a small model of the agent's account write the message. It is only shown, not used.
#[tauri::command(async)]
pub fn write_commit_message(
    db: State<'_, Db>,
    runtime: State<'_, Runtime>,
    data_dir: State<'_, DataDir>,
    id: String,
) -> AppResult<String> {
    let (agent, folder) = agents::place(&db, &id)?;
    let cli = Cli::locate(&db, agent.provider)?;
    let staged = !staging(&folder)?.staged.is_empty();
    message::write(&cli, &data_dir.questions(), runtime.snapshots(), &agent, &folder, staged)
}

#[tauri::command(async)]
pub fn commit_changes(app: AppHandle, db: State<'_, Db>, id: String, message: String, and_push: bool) -> AppResult<Committed> {
    let folder = place(&db, &id)?;
    let mut done = commit(&folder, &message)?;
    if and_push {
        done.not_pushed = push(&folder).err().map(|error| error.to_string());
    }
    announce(&app, PROJECTS_CHANGED, ());
    Ok(done)
}

#[tauri::command(async)]
pub fn push_commits(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    push(&place(&db, &id)?)?;
    announce(&app, PROJECTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn undo_commit(app: AppHandle, db: State<'_, Db>, id: String, commit: String) -> AppResult<String> {
    let message = undo(&place(&db, &id)?, &commit)?;
    announce(&app, PROJECTS_CHANGED, ());
    Ok(message)
}

#[cfg(test)]
mod tests;
