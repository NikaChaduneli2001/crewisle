//! A separate checkout for each agent, on a branch of its own.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::git::run;
use crate::error::{AppError, AppResult};

/// `crewisle/fix-login-3f9a1c`. A name without Latin letters becomes `agent`.
pub fn branch_name(agent_name: &str, agent_id: &str) -> String {
    let words: String =
        agent_name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    let slug = words.split_whitespace().take(6).collect::<Vec<_>>().join("-");
    let suffix: String = agent_id.chars().take(6).collect();
    format!("crewisle/{}-{suffix}", if slug.is_empty() { "agent" } else { &slug })
}

/// Checks out the project's last commit into `root` on the new branch `branch`.
pub fn create(project: &Path, root: &Path, branch: &str) -> AppResult<()> {
    if let Some(parent) = root.parent() {
        fs::create_dir_all(parent)?;
    }
    let target = root.to_string_lossy();
    run(project, &["worktree", "add", "-b", branch, &target, "HEAD"]).map_err(|problem| {
        AppError::Tool(format!("The worktree could not be made: {problem}"))
    })?;
    match folder(project, root) {
        Ok(folder) if folder.is_dir() => Ok(()),
        _ => {
            let _ = run(project, &["worktree", "remove", &target]);
            Err(AppError::Invalid("This folder is not part of the repository's last commit".into()))
        }
    }
}

/// Where in the worktree the project is, since a project can be a folder inside a repository.
pub fn folder(project: &Path, root: &Path) -> AppResult<PathBuf> {
    let prefix = run(project, &["rev-parse", "--show-prefix"]).map_err(AppError::Tool)?;
    Ok(root.join(prefix.trim_end_matches('\n')))
}

/// Deletes the worktree's folder, unless it holds changes that are not committed. Git checks
/// that again by itself. The branch and its commits always stay.
pub fn remove(project: &Path, root: &Path) -> AppResult<()> {
    if !root.exists() {
        return Ok(());
    }
    let status = run(root, &["status", "--porcelain"]).map_err(AppError::Tool)?;
    match status.lines().count() {
        0 => {}
        1 => return Err(AppError::Invalid("Its worktree has 1 change that is not committed.".into())),
        changes => {
            return Err(AppError::Invalid(format!("Its worktree has {changes} changes that are not committed.")));
        }
    }
    run(project, &["worktree", "remove", &root.to_string_lossy()]).map(drop).map_err(AppError::Tool)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(path: &Path) {
        run(path, &["init", "-b", "main"]).unwrap();
        fs::create_dir(path.join("app")).unwrap();
        fs::write(path.join("app/code.txt"), "original").unwrap();
        run(path, &["add", "."]).unwrap();
        run(path, &["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "-m", "first"])
            .unwrap();
    }

    #[test]
    fn agents_edit_apart_and_unsaved_work_is_never_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Nika's project");
        fs::create_dir(&project).unwrap();
        repository(&project);
        let (one, two) = (dir.path().join("w/one"), dir.path().join("w/two"));
        create(&project.join("app"), &one, "crewisle/one").unwrap();
        create(&project.join("app"), &two, "crewisle/two").unwrap();
        assert_eq!(folder(&project.join("app"), &one).unwrap(), one.join("app/"));

        fs::write(one.join("app/code.txt"), "changed").unwrap();
        for untouched in [&project, &two] {
            assert_eq!(fs::read_to_string(untouched.join("app/code.txt")).unwrap(), "original");
        }
        assert!(remove(&project, &one).unwrap_err().to_string().contains("1 change that is not committed"));
        assert!(one.join("app/code.txt").exists());
        remove(&project, &two).unwrap();
        assert!(!two.exists());
        assert!(run(&project, &["branch"]).unwrap().contains("crewisle/two"));
    }

    #[test]
    fn a_folder_without_commits_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-b", "main"]).unwrap();
        assert!(create(dir.path(), &dir.path().join("w"), "crewisle/x").is_err());
    }

    #[test]
    fn branch_names_are_plain() {
        assert_eq!(branch_name("Fix: Login / OAuth!", "3f9a1c77-x"), "crewisle/fix-login-oauth-3f9a1c");
        assert_eq!(branch_name("ტესტები", "3f9a1c77"), "crewisle/agent-3f9a1c");
    }
}
