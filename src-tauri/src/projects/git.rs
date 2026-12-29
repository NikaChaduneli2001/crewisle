use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde::Serialize;

use crate::{
    environment,
    process::{self, Finished},
};

/// Checking out a large project into a worktree takes a while.
const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum GitStatus {
    Repository {
        /// Absent when a commit is checked out instead of a branch.
        branch: Option<String>,
        /// A worktree can only be made from a repository that has a commit.
        has_commits: bool,
        changed_files: u32,
        ahead: u32,
        behind: u32,
    },
    NotRepository,
    MissingFolder,
    Unavailable { problem: String },
}

/// Reads a folder's Git state. It takes no locks and starts no file watcher, so it never
/// writes to the project.
pub fn status(path: &Path) -> GitStatus {
    if !path.is_dir() {
        return GitStatus::MissingFolder;
    }
    match run(path, &["status", "--porcelain=v2", "--branch", "--", "."]) {
        Ok(output) => parse(&output),
        Err(problem) if problem.contains("not a git repository") => GitStatus::NotRepository,
        Err(problem) => GitStatus::Unavailable { problem },
    }
}

/// Paths that Git has no copy of.
#[derive(Default)]
pub struct Uncopied {
    /// It leaves them out. One that is tracked is none of those, whatever the rules say.
    pub ignored: Vec<PathBuf>,
    /// They are in no repository.
    pub outside: Vec<PathBuf>,
}

/// Which of `paths` Git has no copy of. It is asked in the folder of each, because one that an
/// agent works in can hold several repositories.
pub fn uncopied(paths: impl IntoIterator<Item = PathBuf>) -> Uncopied {
    let mut folders: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for path in paths {
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            // Without the dot, a colon at its start would have a meaning of its own.
            folders.entry(folder.to_owned()).or_default().push(format!("./{}", name.to_string_lossy()));
        }
    }
    let ask = |folder: &Path, names: &[String]| {
        let mut command = command(folder)?;
        command.args(["check-ignore", "-z", "--stdin"]);
        run_command(command, Some(names.join("\0").into_bytes()))
    };
    let mut found = Uncopied::default();
    for (folder, names) in folders {
        match ask(&folder, &names) {
            Ok(listed) => {
                found.ignored.extend(listed.split('\0').filter(|name| !name.is_empty()).map(|name| folder.join(name)));
            }
            Err(problem) if problem.contains("not a git repository") => {
                found.outside.extend(names.iter().map(|name| folder.join(name)));
            }
            Err(_) => {} // It also fails when it ignores none of them.
        }
    }
    found
}

pub fn ignored(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    uncopied(paths).ignored
}

/// Whether Git has nothing of what is at `path`, as far as it can tell.
pub fn is_untracked(path: &Path) -> bool {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let name = name.to_string_lossy();
    run(folder, &["--literal-pathspecs", "ls-files", "--", &name]).is_ok_and(|tracked| tracked.is_empty())
}

/// The newest commit of the checked out branch that is none of the work since `start`: a remote has
/// it, if `remotes` count, or `start` contains it. This is what the repository remembers of its
/// remotes; none of them is asked. Without a `start` there was no commit yet.
/// With `begun`, in seconds since 1970, what was committed before that is no such work either.
pub fn settled(path: &Path, start: Option<&str>, begun: Option<u64>, remotes: bool) -> Option<String> {
    let begun = begun.map(|begun| format!("--max-age={begun}"));
    let mut own = vec!["rev-list", "--first-parent", "--parents"];
    own.extend(begun.as_deref());
    own.extend(["HEAD", "--not"]);
    own.extend(start);
    own.extend(remotes.then_some("--remotes"));
    match run(path, &own).ok()?.lines().last() {
        Some(oldest) => Some(oldest.split(' ').nth(1)?.to_owned()),
        None => Some(run(path, &["rev-parse", "HEAD"]).ok()?.trim().to_owned()),
    }
}

/// Whether `commit` is `other` or one that came before it.
pub fn contains(path: &Path, other: &str, commit: &str) -> bool {
    commit == other || run(path, &["merge-base", "--is-ancestor", commit, other]).is_ok()
}

/// When another branch was last checked out, in seconds since 1970, and what Git remembers of it,
/// which tells it from another one in the same second.
pub fn last_switch(path: &Path) -> Option<(u64, String)> {
    let switches = ["log", "-g", "-1", "--no-show-signature", "--grep-reflog=^checkout: moving", "--date=unix", "--format=%gd %gs", "HEAD"];
    let last = run(path, &switches).ok()?;
    let (time, about) = last.trim().strip_prefix("HEAD@{")?.split_once("} ")?;
    Some((time.parse().ok()?, about.to_owned()))
}

/// The commit that was checked out at a time, in seconds since 1970, if Git remembers that.
pub fn head_at(path: &Path, time: u64) -> Option<String> {
    Some(run(path, &["rev-parse", "--verify", "--quiet", &format!("HEAD@{{{time}}}")]).ok()?.trim().to_owned())
}

/// The tree with nothing in it.
pub fn empty_tree(path: &Path) -> Result<String, String> {
    Ok(run(path, &["hash-object", "-t", "tree", "--stdin"])?.trim().to_owned())
}

/// Runs Git in `path` and returns what it printed, or its first line of complaint.
pub fn run(path: &Path, arguments: &[&str]) -> Result<String, String> {
    let mut command = command(path)?;
    command.args(arguments);
    finish(process::run(command, TIMEOUT)?)
}

/// The same for a `command` from below, which can read `input`.
pub fn run_command(command: Command, input: Option<Vec<u8>>) -> Result<String, String> {
    finish(process::run_with(command, input, TIMEOUT)?)
}

/// Git in `path`, still without arguments.
pub fn command(path: &Path) -> Result<Command, String> {
    let git = environment::find("git").ok_or("Git was not found")?;
    let mut command = Command::new(git);
    command
        .args(["-c", "core.fsmonitor=false"])
        .current_dir(path)
        .env("PATH", environment::path_variable())
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0");
    for inherited in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(inherited);
    }
    Ok(command)
}

fn finish(finished: Finished) -> Result<String, String> {
    if finished.success {
        return Ok(finished.stdout);
    }
    let complaint = finished.stderr.lines().find(|line| line.starts_with("fatal:") || line.starts_with("error:"));
    let complaint = complaint.or(finished.stderr.lines().next()).unwrap_or("Git gave no reason");
    Err(complaint.trim_start_matches("fatal:").trim_start_matches("error:").trim().to_owned())
}

fn parse(output: &str) -> GitStatus {
    let (mut branch, mut has_commits) = (None, true);
    let (mut changed_files, mut ahead, mut behind) = (0, 0, 0);
    for line in output.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            branch = (head != "(detached)").then(|| head.to_owned());
        } else if line == "# branch.oid (initial)" {
            has_commits = false;
        } else if let Some(counts) = line.strip_prefix("# branch.ab ") {
            let mut counts = counts.split(' ').map(|count| count.trim_start_matches(['+', '-']).parse().unwrap_or(0));
            ahead = counts.next().unwrap_or(0);
            behind = counts.next().unwrap_or(0);
        } else if !line.starts_with('#') {
            changed_files += 1;
        }
    }
    GitStatus::Repository { branch, has_commits, changed_files, ahead, behind }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn git(path: &Path, arguments: &[&str]) {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        run(path, &[&identity, arguments].concat()).unwrap();
    }

    #[test]
    fn follows_a_real_repository() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        assert_eq!(status(path), GitStatus::NotRepository);

        git(path, &["init", "-b", "main"]);
        fs::write(path.join("ა ფაილი.txt"), "1").unwrap();
        let expected = |has_commits, changed_files| GitStatus::Repository {
            branch: Some("main".into()),
            has_commits,
            changed_files,
            ahead: 0,
            behind: 0,
        };
        assert_eq!(status(path), expected(false, 1));

        git(path, &["add", "."]);
        git(path, &["commit", "-m", "first"]);
        assert_eq!(status(path), expected(true, 0));

        git(path, &["checkout", "--detach"]);
        assert!(matches!(status(path), GitStatus::Repository { branch: None, .. }));
    }

    #[test]
    fn reads_distance_from_the_remote() {
        let output = "# branch.oid abc\n# branch.head dev\n# branch.upstream origin/dev\n# branch.ab +2 -13\n1 .M N... a\n? b\n";
        assert_eq!(
            parse(output),
            GitStatus::Repository {
                branch: Some("dev".into()),
                has_commits: true,
                changed_files: 2,
                ahead: 2,
                behind: 13
            }
        );
    }

    #[test]
    fn a_missing_folder_is_not_an_error() {
        assert_eq!(status(Path::new("/nope/project")), GitStatus::MissingFolder);
    }
}
