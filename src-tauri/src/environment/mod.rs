//! Finds the command line tools Crewisle depends on.

use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::State;

use crate::{cli::Provider, database::Db, error::AppResult, process, settings, DataDir};

const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
const SHELL_TIMEOUT: Duration = Duration::from_secs(10);

/// An app opened from Finder gets a bare PATH, so the usual install locations are added.
const HOME_BINS: [&str; 4] = [".local/bin", ".claude/local", ".bun/bin", ".npm-global/bin"];
const SYSTEM_BINS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

#[derive(Debug, Serialize)]
pub struct Tool {
    path: Option<PathBuf>,
    version: Option<String>,
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    claude: Tool,
    codex: Tool,
    git: Tool,
    data_dir: PathBuf,
    schema_version: i64,
    app_version: &'static str,
}

pub fn is_executable(path: &Path) -> bool {
    path.is_absolute()
        && path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub type Variables = BTreeMap<OsString, OsString>;

/// The environment tools should run in. An app opened from Finder misses what the person's
/// shell sets up, such as the PATH of a Node version manager, so the shell is asked once.
pub fn variables() -> &'static Variables {
    static VARIABLES: OnceLock<Variables> = OnceLock::new();
    VARIABLES.get_or_init(|| {
        let mut variables: Variables = env::vars_os().collect();
        if cfg!(test) {
            // As many people have it. Tests prove that it never reaches an account.
            variables.insert("ANTHROPIC_API_KEY".into(), "inherited".into());
            variables.insert("OPENAI_API_KEY".into(), "inherited".into());
        } else {
            variables.extend(login_shell(&env::var_os("SHELL").unwrap_or("/bin/zsh".into())).unwrap_or_default());
        }
        variables
    })
}

fn login_shell(shell: &OsStr) -> Option<Variables> {
    const MARK: &str = "__CREWISLE_ENVIRONMENT__";
    let mut command = Command::new(shell);
    command.args(["-ilc", &format!("printf %s {MARK}; /usr/bin/env -0; printf %s {MARK}")]);
    let finished = process::run(command, SHELL_TIMEOUT).ok()?;
    let listed = finished.stdout.split(MARK).nth(1)?;
    let pairs = listed.split('\0').filter_map(|pair| pair.split_once('='));
    // These describe the shell that was asked, not the person's setup.
    let own = |name: &str| matches!(name, "_" | "SHLVL" | "PWD" | "OLDPWD");
    Some(pairs.filter(|(name, _)| !own(name)).map(|(name, value)| (name.into(), value.into())).collect())
}

fn search_path() -> Vec<PathBuf> {
    let path = variables().get(OsStr::new("PATH"));
    let mut directories: Vec<PathBuf> = path.map(|path| env::split_paths(path).collect()).unwrap_or_default();
    let home = env::home_dir().into_iter().flat_map(|home| HOME_BINS.map(|bin| home.join(bin)));
    for directory in home.chain(SYSTEM_BINS.map(PathBuf::from)) {
        if !directories.contains(&directory) {
            directories.push(directory);
        }
    }
    directories
}

/// The PATH that every tool Crewisle starts gets.
pub fn path_variable() -> OsString {
    env::join_paths(search_path()).unwrap_or_else(|_| env::var_os("PATH").unwrap_or_default())
}

pub fn find(name: &str) -> Option<PathBuf> {
    find_in(name, &search_path())
}

fn find_in(name: &str, directories: &[PathBuf]) -> Option<PathBuf> {
    directories.iter().map(|directory| directory.join(name)).find(|path| is_executable(path))
}

fn version_of(program: &Path) -> Result<String, String> {
    let mut command = Command::new(program);
    command.arg("--version").env("PATH", path_variable());
    let finished = process::run(command, VERSION_TIMEOUT)?;
    if !finished.success {
        return Err("--version failed".into());
    }
    match finished.stdout.lines().next().map(str::trim) {
        Some(line) if !line.is_empty() => Ok(line.to_owned()),
        _ => Err("--version printed nothing".into()),
    }
}

fn inspect(name: &str, chosen: Option<PathBuf>) -> Tool {
    let Some(path) = chosen.or_else(|| find(name)) else {
        return Tool { path: None, version: None, problem: Some("Not found".into()) };
    };
    let (version, problem) = match version_of(&path) {
        Ok(version) => (Some(version), None),
        Err(problem) => (None, Some(problem)),
    };
    Tool { path: Some(path), version, problem }
}

#[tauri::command(async)]
pub fn get_environment(db: State<'_, Db>, data_dir: State<'_, DataDir>) -> AppResult<Environment> {
    let settings = settings::load(&db)?;
    let chosen = |provider| settings.tool_path(provider).map(PathBuf::from);
    let [claude, codex, git] = [("claude", chosen(Provider::Claude)), ("codex", chosen(Provider::Codex)), ("git", None)]
        .map(|(name, chosen)| thread::spawn(move || inspect(name, chosen)))
        .map(|check| check.join().unwrap_or(Tool { path: None, version: None, problem: Some("Check failed".into()) }));
    Ok(Environment {
        claude,
        codex,
        git,
        data_dir: data_dir.0.clone(),
        schema_version: db.schema_version()?,
        app_version: env!("CARGO_PKG_VERSION"),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn script(directory: &Path, body: &str) -> PathBuf {
        let path = directory.join("tool");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn finds_only_executable_files() {
        let empty = tempfile::tempdir().unwrap();
        let plain = tempfile::tempdir().unwrap();
        let good = tempfile::tempdir().unwrap();
        fs::write(plain.path().join("tool"), "").unwrap();
        let expected = script(good.path(), "true");
        let directories = [empty.path(), plain.path(), good.path()].map(Path::to_path_buf);
        assert_eq!(find_in("tool", &directories), Some(expected));
        assert_eq!(find_in("tool", &directories[..2]), None);
        assert!(!is_executable(Path::new("bin/sh")));
    }

    #[test]
    fn reads_the_login_shell_past_its_greeting() {
        let dir = tempfile::tempdir().unwrap();
        let shell = script(dir.path(), "echo Welcome; export MADE_UP='two\nlines=ok'; exec /bin/sh -c \"$2\"");
        let variables = login_shell(shell.as_os_str()).unwrap();
        assert_eq!(variables[OsStr::new("MADE_UP")], "two\nlines=ok");
        assert!(login_shell(OsStr::new("/nope/shell")).is_none());
    }

    #[test]
    fn reads_the_first_line_of_the_version() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(version_of(&script(dir.path(), "echo '1.2.3 (Tool)'; echo more")).unwrap(), "1.2.3 (Tool)");
        assert!(version_of(&script(dir.path(), "echo 1.2.3; exit 3")).unwrap_err().contains("failed"));
        assert!(version_of(&script(dir.path(), "true")).unwrap_err().contains("nothing"));
    }
}
