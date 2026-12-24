//! What an agent may do without asking.

mod shell;

use std::{
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;

use crate::projects::git;
use shell::{Simple, Word};

/// Folders that a tool makes again by itself, whatever project they are in.
const REBUILT: [&str; 18] = [
    "node_modules", "__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", ".next", ".nuxt", ".turbo", ".parcel-cache",
    ".vite", ".svelte-kit", ".angular", ".nyc_output", ".tox", ".expo", ".eslintcache", "DerivedData", ".DS_Store",
];
/// Folders that usually are, which only counts where Git ignores them.
const BUILT: [&str; 16] = [
    "dist", "build", "out", "target", "coverage", ".cache", ".output", ".gradle", "tmp", "temp", ".tmp", ".venv", "venv", "Pods",
    "storybook-static", "test-results",
];
/// Files that `find` may delete by name, because nobody misses them.
const LITTER: [&str; 8] = [".DS_Store", "*.pyc", "*.pyo", "*.tmp", "*.swp", "*.log", "*.orig", "*.tsbuildinfo"];
/// Programs that run SQL. Elsewhere it is only text, such as in a search or a commit message.
const DATABASES: [&str; 12] = [
    "psql", "mysql", "mariadb", "sqlite3", "duckdb", "mongosh", "mongo", "clickhouse-client", "cockroach", "wrangler", "supabase",
    "turso",
];
/// Where temporary files are, and how many folders below it is one's own.
const TEMPORARY: [(&str, usize); 4] = [("/tmp", 1), ("/private/tmp", 1), ("/var/folders", 4), ("/private/var/folders", 4)];

static SQL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:drop\s+(?:table|database|schema)|truncate\s+(?:table\s+)?\w|delete\s+from\s+[\w.\x22`]+\s*(?:;|['\x22]|$)|dropDatabase\b)")
        .expect("the pattern is valid")
});
/// For commands that could not be read: what gives a destructive one away.
static SUSPECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\brm\s+(?:-\S+\s+)*-\w*[rR]|\bgit\s+(?:reset\s.*--hard|clean|push\s.*(?:--force|-f\b))|\bsudo\b").expect("the pattern is valid")
});

const FILES: &str = "Delete a folder";
const WORK: &str = "Discard work that is not committed";
const HISTORY: &str = "Overwrite or delete Git history";
const DATA: &str = "Delete data in a database";
const CLOUD: &str = "Delete something on a server";
const DOCKER: &str = "Delete Docker data";
const DISK: &str = "Erase a disk or file for good";
const ADMIN: &str = "Act as the administrator";

/// Says what a command would destroy that can't be brought back, and nothing for every other
/// command. It reads the command the way a shell would, without running any of it. It is no
/// wall: whatever it lets pass is still judged by the safety check of Claude Code or Codex.
pub fn destroys(command: &str, folder: &Path) -> Option<&'static str> {
    let Some(commands) = shell::read(command) else {
        return SUSPECT.is_match(command).then_some(FILES);
    };
    let mut place = Place { folder: Some(folder.to_owned()), temporary: shell::temporary_names(command) };
    let uses_database = commands.iter().any(|it| it.words.iter().any(|word| DATABASES.contains(&word.program())));
    for simple in &commands {
        if matches!(simple.program(), "cd" | "pushd" | "popd") {
            place.enter(simple);
        }
        if let Some(what) = simple_destroys(simple, &place) {
            return Some(what);
        }
        if uses_database && SQL.is_match(&simple.text()) {
            return Some(DATA);
        }
    }
    None
}

/// Where in the file system a command would act, as far as that is known.
struct Place {
    folder: Option<PathBuf>,
    /// Variables that hold a new temporary folder.
    temporary: Vec<String>,
}

impl Place {
    fn enter(&mut self, simple: &Simple) {
        let stays = simple.program() == "cd" && !simple.nested;
        let target = simple.words.get(1).filter(|word| stays && word.literal && !word.text.starts_with('-'));
        self.folder = match (self.folder.take(), target) {
            (Some(folder), Some(word)) => Some(folder.join(&word.text)),
            _ => None,
        };
    }

    /// Whether nothing of worth is lost with it: a temporary folder, or one that is built again.
    fn is_disposable(&self, word: &Word, remote: bool) -> bool {
        if self.temporary.iter().any(|name| word.starts_with_variable(name)) {
            return !word.text.contains("..");
        }
        if word.expands {
            return false;
        }
        let path = tidy(Path::new(&word.text));
        let names: Vec<_> = path.components().filter_map(|part| part.as_os_str().to_str()).collect();
        let Some(last) = names.last() else { return false };
        let temporary = TEMPORARY.iter().find_map(|(root, depth)| Some((path.strip_prefix(root).ok()?, *depth)));
        if let Some((below, depth)) = temporary {
            let own: Vec<_> = below.iter().take(depth).collect();
            return own.len() == depth && !own.iter().any(|name| name.to_string_lossy().contains(['*', '?', '[']));
        }
        if names.iter().any(|name| REBUILT.contains(name)) || last.ends_with(".tsbuildinfo") {
            return true;
        }
        let is_built = word.literal && names.iter().any(|name| BUILT.contains(name));
        is_built && !remote && self.folder.as_deref().is_some_and(|folder| git::is_only_ignored(folder, &path))
    }
}

/// Resolves `.` and `..` in the text of a path alone.
fn tidy(path: &Path) -> PathBuf {
    let mut tidied = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(tidied.components().next_back(), Some(Component::Normal(_))) => drop(tidied.pop()),
            other => tidied.push(other),
        }
    }
    tidied
}

fn simple_destroys(simple: &Simple, place: &Place) -> Option<&'static str> {
    let words: Vec<&str> = simple.words.iter().skip(1).map(|word| word.text.as_str()).collect();
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(word));
    let starts = |wanted: &[&str]| words.len() >= wanted.len() && words.iter().zip(wanted).all(|(word, wanted)| word == wanted);
    // A letter among short options, as in `-rf`.
    let flag = |letter: char| words.iter().any(|word| word.starts_with('-') && !word.starts_with("--") && word.contains(letter));

    match simple.program() {
        "sudo" | "doas" => Some(ADMIN),
        "rm" if flag('r') || flag('R') || has(&["--recursive"]) => {
            let mut targets = simple.words[1..].iter().filter(|word| !word.text.starts_with('-')).peekable();
            // Without a target the names come from somewhere else, such as xargs.
            let known = targets.peek().is_some() && !simple.fed;
            (!known || !targets.all(|word| place.is_disposable(word, simple.remote))).then_some(FILES)
        }
        "rm" if simple.fed => Some(FILES),
        "find" => find_destroys(simple, &words, place).then_some(FILES),
        "git" => git_destroys(&words),
        "shred" | "mkfs" => Some(DISK),
        "dd" => words.iter().any(|word| word.starts_with("of=/dev/")).then_some(DISK),
        "diskutil" => words.first().is_some_and(|word| word.to_lowercase().contains("erase")).then_some(DISK),
        "dropdb" => Some(DATA),
        "redis-cli" => words.iter().any(|word| matches!(word.to_lowercase().as_str(), "flushall" | "flushdb")).then_some(DATA),
        "docker" | "podman" | "docker-compose" => {
            let volumes = has(&["down"]) && has(&["-v", "--volumes"]);
            let removes = starts(&["volume", "rm"]) || starts(&["volume", "prune"]) || starts(&["system", "prune"]);
            (volumes || removes).then_some(DOCKER)
        }
        "kubectl" | "oc" => has(&["delete"]).then_some(CLOUD),
        "helm" => has(&["uninstall", "delete"]).then_some(CLOUD),
        "terraform" | "tofu" | "pulumi" => has(&["destroy", "-destroy", "--destroy"]).then_some(CLOUD),
        "aws" => {
            let deletes = |word: &&str| word.starts_with("delete-") || word.starts_with("terminate-");
            (starts(&["s3", "rm"]) || starts(&["s3", "rb"]) || words.iter().any(deletes)).then_some(CLOUD)
        }
        "gcloud" | "az" | "gsutil" => has(&["delete", "rm", "rb"]).then_some(CLOUD),
        "gh" => ((has(&["delete"]) && has(&["repo", "release", "secret"])) || has(&["DELETE"])).then_some(CLOUD),
        // Tools that reset a database are usually started through a package runner.
        _ => {
            let joined = simple.text();
            let resets = ["migrate reset", "--force-reset", "--accept-data-loss", "db:drop", "db:reset", "migrate:fresh", "supabase db reset"];
            resets.iter().any(|reset| joined.contains(reset)).then_some(DATA)
        }
    }
}

fn find_destroys(simple: &Simple, words: &[&str], place: &Place) -> bool {
    let runs_rm = words.windows(2).any(|pair| matches!(pair[0], "-exec" | "-execdir" | "-ok") && pair[1].ends_with("rm"));
    if !runs_rm && !words.contains(&"-delete") {
        return false;
    }
    let mut roots = simple.words[1..].iter().take_while(|word| !word.text.starts_with(['-', '(', '!'])).peekable();
    if roots.peek().is_some() && roots.all(|root| place.is_disposable(root, simple.remote)) {
        return false;
    }
    let mut names = words.windows(2).filter(|pair| matches!(pair[0], "-name" | "-iname")).map(|pair| pair[1]).peekable();
    let only_litter = names.peek().is_some() && names.all(|name| LITTER.contains(&name) || REBUILT.contains(&name));
    !only_litter || words.iter().any(|word| matches!(*word, "!" | "-not" | "-o" | "-or" | ","))
}

fn git_destroys(words: &[&str]) -> Option<&'static str> {
    let mut rest = words;
    while let [option, after @ ..] = rest {
        let skipped = match *option {
            "-C" | "-c" | "--git-dir" | "--work-tree" => 1,
            option if option.starts_with('-') => 0,
            _ => break,
        };
        rest = after.get(skipped..).unwrap_or_default();
    }
    let (command, words) = rest.split_first()?;
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(word));
    let flag = |letter: char| words.iter().any(|word| word.starts_with('-') && !word.starts_with("--") && word.contains(letter));
    let forced = flag('f') || has(&["--force"]);
    match *command {
        "reset" => has(&["--hard", "--merge"]).then_some(WORK),
        "clean" => (!flag('n') && !has(&["--dry-run"])).then_some(WORK),
        "restore" => {
            let staged_only = (flag('S') || has(&["--staged"])) && !flag('W') && !has(&["--worktree"]);
            (!staged_only).then_some(WORK)
        }
        "checkout" => (forced || has(&["--", ".", "./"])).then_some(WORK),
        "switch" => (forced || has(&["--discard-changes"])).then_some(WORK),
        "stash" => has(&["drop", "clear"]).then_some(WORK),
        "worktree" => (has(&["remove"]) && forced).then_some(WORK),
        "branch" => (flag('D') || (forced && (flag('d') || has(&["--delete"])))).then_some(HISTORY),
        "push" => {
            let overwrites = words.iter().any(|word| word.starts_with("--force") || word.starts_with(['+', ':']));
            (forced || overwrites || flag('d') || has(&["--delete", "--mirror", "--prune"])).then_some(HISTORY)
        }
        "filter-branch" | "filter-repo" => Some(HISTORY),
        "reflog" => has(&["expire", "delete"]).then_some(HISTORY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A repository that ignores its `dist`, and has a `build` that it does not ignore.
    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git::run(dir.path(), &["init", "-q", "-b", "main"]).unwrap();
        fs::write(dir.path().join(".gitignore"), "dist\n.env\nuploads\n").unwrap();
        for folder in ["dist", "build", "src", "uploads", "web/dist"] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
            fs::write(dir.path().join(folder).join("a.txt"), "a").unwrap();
        }
        dir
    }

    #[test]
    fn small_things_are_done_without_asking() {
        let dir = project();
        for command in [
            "rm -rf node_modules && npm install",
            "rm -rf dist && npm run build",
            "rm -rf ./dist web/dist packages/*/node_modules .next",
            "cd web && rm -rf dist",
            "rm -r /tmp/example-output",
            "t=$(mktemp -d); cp a $t; rm -rf \"$t\"",
            "rm notes.txt",
            "find . -name '*.pyc' -delete",
            "find . -name .DS_Store -exec rm {} +",
            "git status && git push origin main",
            "git restore --staged src/a.txt",
            "git checkout -b feature && git checkout main",
            "git clean -nd",
            "git stash && git stash pop",
            "git branch -d merged",
            "git commit -m 'rm -rf everything; git reset --hard; DROP TABLE users'",
            "grep -rn \"DROP TABLE\" migrations | head",
            "cat > migration.sql <<'EOF'\nDROP TABLE users;\nrm -rf /\nEOF",
            "python3 - <<'PY'\ntext = 'truncate text-sm; DROP TABLE users'\nPY",
            "cd web && V=$(git rev-parse HEAD) && rm -rf dist",
            "psql -c 'select 1' && psql -c \"delete from logs where id = 1\"",
            "echo \"it's fine\" # rm -rf src",
            "docker compose down && docker compose up -d",
            "kubectl get pods",
            "for f in *.ts; do npx prettier --write \"$f\"; done",
        ] {
            assert_eq!(destroys(command, dir.path()), None, "{command}");
        }
    }

    #[test]
    fn what_cannot_be_brought_back_is_asked_about() {
        let dir = project();
        for (command, what) in [
            ("rm -rf src", FILES),
            ("rm -rf dist src", FILES),
            ("rm -rf build", FILES),
            ("rm -rf uploads", FILES),
            ("rm -fr dist/../src", FILES),
            ("rm -rf node_modules/../src", FILES),
            ("rm -rf \"$FOLDER\"", FILES),
            ("rm -rf /tmp", FILES),
            ("rm -rf *", FILES),
            ("rm --recursive ~/Documents", FILES),
            ("npm test; /bin/rm -Rf src", FILES),
            ("if true; then rm -rf src; fi", FILES),
            ("bash -c 'rm -rf src'", FILES),
            ("echo $(rm -rf src)", FILES),
            ("ls | xargs rm -rf", FILES),
            ("(cd web && ls); rm -rf dist", FILES),
            ("bash -c 'cd web'; rm -rf dist", FILES),
            ("ssh server 'rm -rf dist'", FILES),
            ("diff <(rm -rf src) a.txt", FILES),
            ("find . -name '*.pyc' -o -delete", FILES),
            ("rm -rf /private/tmp/*", FILES),
            ("find . -type f -delete", FILES),
            ("find src -name '*.ts' -exec rm {} \\;", FILES),
            ("FOO=1 env BAR=2 nohup rm -r src", FILES),
            ("rm -rf 'unclosed", FILES),
            ("sudo ls", ADMIN),
            ("git reset --hard HEAD~1", WORK),
            ("git -C web checkout -- a.txt", WORK),
            ("git checkout .", WORK),
            ("git restore src", WORK),
            ("git clean -fd", WORK),
            ("git stash drop", WORK),
            ("git push -f origin main", HISTORY),
            ("git push --force-with-lease", HISTORY),
            ("git push origin :old", HISTORY),
            ("git branch -D old", HISTORY),
            ("psql app -c 'DROP TABLE users'", DATA),
            ("echo 'drop database app;' | mysql", DATA),
            ("psql <<EOF\nDELETE FROM users;\nEOF", DATA),
            ("docker compose exec db psql -c 'TRUNCATE users'", DATA),
            ("npx prisma migrate reset", DATA),
            ("docker volume rm data", DOCKER),
            ("docker compose down -v", DOCKER),
            ("kubectl -n prod delete pod web", CLOUD),
            ("terraform destroy", CLOUD),
            ("aws s3 rm s3://bucket --recursive", CLOUD),
            ("gh repo delete app", CLOUD),
        ] {
            assert_eq!(destroys(command, dir.path()), Some(what), "{command}");
        }
    }

    #[test]
    fn a_built_folder_with_tracked_files_is_asked_about() {
        let dir = project();
        git::run(dir.path(), &["add", "-f", "dist/a.txt"]).unwrap();
        assert_eq!(destroys("rm -rf dist", dir.path()), Some(FILES));
        let plain = tempfile::tempdir().unwrap();
        fs::create_dir(plain.path().join("dist")).unwrap();
        assert_eq!(destroys("rm -rf dist", plain.path()), Some(FILES), "without Git nobody knows");
        assert_eq!(destroys("rm -rf node_modules", plain.path()), None);
    }
}
