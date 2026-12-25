use std::{path::Path, process::Command, time::Duration};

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

/// Whether Git ignores all of `target`, so that nothing in it was ever meant to be kept there.
/// What is not there at all counts too.
pub fn is_only_ignored(folder: &Path, target: &Path) -> bool {
    let name = target.to_string_lossy();
    folder.join(target).symlink_metadata().is_err()
        || (run(folder, &["check-ignore", "-q", "--", &name]).is_ok()
            && run(folder, &["ls-files", "--", &name]).is_ok_and(|tracked| tracked.is_empty()))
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
