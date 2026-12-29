//! What an agent may do without asking.

mod outside;
mod shell;

use std::{
    collections::BTreeSet,
    env,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
    time::SystemTime,
};

use regex::Regex;

use crate::projects::git;
pub use outside::{is_within, leaves};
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
/// Files that nobody misses, by their names.
const LITTER: [&str; 8] = [".DS_Store", "*.pyc", "*.pyo", "*.tmp", "*.swp", "*.log", "*.orig", "*.tsbuildinfo"];
/// Programs that run SQL. Elsewhere it is only text, such as in a search or a commit message.
const DATABASES: [&str; 12] = [
    "psql", "mysql", "mariadb", "sqlite3", "duckdb", "mongosh", "mongo", "clickhouse-client", "cockroach", "wrangler", "supabase",
    "turso",
];
/// How many names a word with braces is written out to, and how long it can be.
const MAX_SPELLED: usize = 100;
const MAX_NAME: usize = 4096;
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
const ONLY_COPY: &str = "Delete a file that Git has no copy of";
const UNKNOWN: &str = "Delete a file whose name is not known yet";
const OVERWRITTEN: &str = "Overwrite a file that Git has no copy of";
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
/// `since` is when the agent began, before which a file can't be its own.
pub fn destroys(command: &str, folder: &Path, since: SystemTime) -> Option<&'static str> {
    let Some(commands) = shell::read(command) else {
        return SUSPECT.is_match(command).then_some(FILES);
    };
    let temporary = shell::temporary_names(command);
    let mut place = Place { folder: Some(folder.to_owned()), home: folder.to_owned(), since, temporary };
    let uses_database = commands.iter().any(|it| it.words.iter().any(|word| DATABASES.contains(&word.program())));
    for simple in &commands {
        if matches!(simple.program(), "cd" | "pushd" | "popd") {
            place.enter(simple);
        }
        if let Some(what) = simple_destroys(simple, &place) {
            return Some(what);
        }
        if place.overwrites(simple) {
            return Some(OVERWRITTEN);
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
    /// Where it was at first.
    home: PathBuf,
    since: SystemTime,
    /// Variables that hold a new temporary folder.
    temporary: Vec<String>,
}

impl Place {
    fn enter(&mut self, simple: &Simple) {
        let stays = simple.program() == "cd" && !simple.nested;
        // Of what a shell looks up, only the home folder is known here.
        let is_known = |word: &&Word| !word.expands && (!word.pattern || !word.text.contains(['*', '?', '[', '{']));
        let target = simple.words.get(1).filter(is_known).filter(|word| stays && !word.text.starts_with('-'));
        self.folder = match (self.folder.take(), target) {
            (_, Some(word)) if word.pattern && word.text == "~" => env::home_dir(),
            (_, Some(word)) if word.pattern && word.text.starts_with("~/") => env::home_dir().map(|home| home.join(&word.text[2..])),
            (Some(folder), Some(word)) if !word.text.starts_with('~') => Some(folder.join(&word.text)),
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
        if !word.is_literal() || remote || !names.iter().any(|name| BUILT.contains(name)) {
            return false;
        }
        let Some(full) = self.folder.as_deref().map(|folder| tidy(&folder.join(&path))) else { return false };
        // What is not there can't be lost.
        full.symlink_metadata().is_err() || (!git::ignored(built_above(&full)).is_empty() && git::is_untracked(&full))
    }

    /// The same for a word that is only known in part: the folder in front of that part tells.
    fn is_within_disposable(&self, word: &Word, remote: bool) -> bool {
        let known = word.text.find(['$', '`']).map(|at| &word.text[..at]);
        let Some((folder, _)) = known.and_then(|known| known.rsplit_once('/')).filter(|_| !word.text.contains("..")) else {
            return false;
        };
        self.is_temporary(Path::new(folder)) || self.is_disposable(&Word { text: folder.into(), ..Default::default() }, remote)
    }

    /// Whether it is among temporary files, unless the agent works there.
    fn is_temporary(&self, full: &Path) -> bool {
        TEMPORARY.iter().any(|(root, _)| full.starts_with(root)) && !full.starts_with(&self.home)
    }

    /// What `rm` without `-r` would destroy with these. Where there is no Git, nobody has a copy of
    /// anything, but agents delete many files that they made themselves.
    fn loses(&self, words: &[&Word], remote: bool) -> Option<&'static str> {
        let mut files = Vec::new();
        for word in words {
            // Some shells look for these in all folders below, as `find` does. That would take too long here.
            let is_deep = word.pattern && word.text.contains("**");
            let is_litter = word.text.rsplit('/').next().is_some_and(|name| LITTER.contains(&name));
            if self.is_disposable(word, remote) || self.is_within_disposable(word, remote) || (is_deep && is_litter) {
                continue;
            }
            match () {
                _ if remote => return Some(CLOUD),
                _ if word.expands => return Some(UNKNOWN),
                _ if is_deep => return Some(FILES),
                _ => files.extend(self.paths(word)),
            }
        }
        // Without `-r` a folder stays.
        files.retain(|path| path.symlink_metadata().is_ok_and(|about| !about.is_dir()));
        let lost = self.uncopied(files);
        let was_there = |file: &PathBuf| match file.symlink_metadata().and_then(|about| about.created()) {
            Ok(created) => created < self.since,
            Err(_) => true,
        };
        (!lost.ignored.is_empty() || lost.outside.iter().any(was_there)).then_some(ONLY_COPY)
    }

    /// Whether a command writes over a file that Git ignores, as far as it says so itself.
    fn overwrites(&self, simple: &Simple) -> bool {
        if simple.remote {
            return false;
        }
        let mut files: Vec<_> = simple.writes.iter().flat_map(|word| self.paths(word)).collect();
        let (options, names): (Vec<_>, Vec<_>) = simple.words.iter().skip(1).partition(|word| word.text.starts_with('-'));
        let has = |wanted: &[&str]| options.iter().any(|word| wanted.contains(&word.text.as_str()));
        match simple.program() {
            "tee" if !has(&["-a", "--append"]) => files.extend(names.iter().flat_map(|word| self.paths(word))),
            "truncate" => files.extend(names.iter().flat_map(|word| self.paths(word))),
            "cp" | "mv" if !has(&["-n", "--no-clobber"]) => {
                let Some((to, from)) = names.split_last() else { return false };
                for to in self.paths(to) {
                    if to.is_dir() {
                        let from = from.iter().flat_map(|word| self.paths(word));
                        files.extend(from.filter_map(|path| Some(to.join(path.file_name()?))));
                    } else {
                        files.push(to);
                    }
                }
            }
            _ => {}
        }
        files.retain(|path| path.metadata().is_ok_and(|about| about.is_file() && about.len() > 0));
        !self.uncopied(files).ignored.is_empty()
    }

    /// Which of `files` Git has no copy of, and no tool makes again.
    fn uncopied(&self, files: Vec<PathBuf>) -> git::Uncopied {
        let mut found = git::uncopied(files.into_iter().filter(|file| !is_litter(file) && !self.is_temporary(file)));
        let built = git::ignored(found.ignored.iter().flat_map(|file| built_above(file)).collect::<BTreeSet<_>>());
        found.ignored.retain(|file| !built.iter().any(|folder| file.starts_with(folder)));
        found
    }

    /// What a word stands for, as the shell would find it. A name in it does not have to exist.
    fn paths(&self, word: &Word) -> Vec<PathBuf> {
        if word.expands {
            return Vec::new();
        }
        // A `*` stands for no part of a folder's name, and for none that begins with a dot.
        let options =
            glob::MatchOptions { require_literal_separator: true, require_literal_leading_dot: true, ..Default::default() };
        let mut found = Vec::new();
        for text in spelled_out(&word.text) {
            let home = text.strip_prefix("~/").filter(|_| word.pattern).and_then(|rest| Some((env::home_dir()?, rest)));
            let (folder, rest) = match (&home, &self.folder) {
                (Some((home, rest)), _) => (home.as_path(), *rest),
                _ if text.starts_with('/') => (Path::new("/"), text.trim_start_matches('/')),
                (_, Some(folder)) => (folder.as_path(), text.as_str()),
                _ => continue,
            };
            // Also with a `*` in it, it can be the name of a file.
            found.push(tidy(&folder.join(rest)));
            if word.pattern {
                let pattern = format!("{}/{rest}", glob::Pattern::escape(folder.to_string_lossy().trim_end_matches('/')));
                found.extend(glob::glob_with(&pattern, options).into_iter().flatten().flatten().map(|path| tidy(&path)));
            }
        }
        found
    }
}

/// `path` and the folders it is in, of those that usually are built.
fn built_above(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let is_built = |path: &&Path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| BUILT.contains(&name));
    path.ancestors().filter(is_built).map(Path::to_owned)
}

fn is_litter(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let is_named = |pattern: &str| match pattern.strip_prefix('*') {
        Some(end) => name.ends_with(end),
        None => name == pattern,
    };
    LITTER.iter().any(|pattern| is_named(pattern)) || file.iter().any(|part| REBUILT.iter().any(|name| part == *name))
}

/// `a{,-b}` as `a` and `a-b`, as shells write it out before they look for files.
fn spelled_out(text: &str) -> Vec<String> {
    if text.len() > MAX_NAME {
        return vec![text.to_owned()];
    }
    // The innermost ones first. Without a comma it is only text.
    let group = text.match_indices('}').find_map(|(end, _)| {
        let start = text[..end].rfind('{')?;
        text[start..end].contains(',').then_some((start, end))
    });
    let Some((start, end)) = group else { return vec![text.to_owned()] };
    let parts = text[start + 1..end].split(',').map(|part| format!("{}{part}{}", &text[..start], &text[end + 1..]));
    parts.take(MAX_SPELLED).flat_map(|text| spelled_out(&text)).take(MAX_SPELLED).collect()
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
        "rm" => {
            let targets: Vec<_> = simple.words[1..].iter().filter(|word| !word.text.starts_with('-')).collect();
            place.loses(&targets, simple.remote)
        }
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

    /// A repository that ignores its `dist` and its databases but one, and has a `build` and a `tmp`
    /// that it does not ignore.
    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git::run(dir.path(), &["init", "-q", "-b", "main"]).unwrap();
        fs::write(dir.path().join(".gitignore"), "dist/\n.env\nuploads\n*.db*\n*.log\n").unwrap();
        for folder in ["dist", "build", "src", "uploads", "web/dist"] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
            fs::write(dir.path().join(folder).join("a.txt"), "a").unwrap();
        }
        for folder in ["tmp", "web/[id]"] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        for file in [
            ".env", "dev.db", "test.db-wal", "kept.db", "new.txt", "debug.log", ".git/a.lock", "web/local.db", "web/[id]/a.db",
            "tmp/a.db",
        ] {
            fs::write(dir.path().join(file), "a").unwrap();
        }
        fs::write(dir.path().join("empty.db"), "").unwrap();
        git::run(dir.path(), &["add", "-f", "kept.db", "src"]).unwrap();
        dir
    }

    /// For an agent that begins now, so that nothing in the folder is its own.
    fn asks(command: &str, folder: &Path) -> Option<&'static str> {
        destroys(command, folder, SystemTime::now())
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
            "rm notes.txt new.txt src/a.txt",
            "rm kept.db",
            "rm -f gone.db && touch gone.db",
            "rm dist/a.txt web/dist/*.txt && cd dist && rm *",
            "rm -f debug.log *.log node_modules/x/.env",
            "rm *.txt",
            "rm .git/a.lock",
            "rm uploads",
            "rm **/*.pyc",
            "F=new.txt; rm \"$F\"",
            "for f in new.txt gone.db; do rm -f \"$f\"; done",
            "for f in src/*.txt; do rm $f; done",
            "D=dist; rm -rf \"$D\" && rm -f \"dist/$NAME.js\"",
            "OUT=/tmp/example; rm -f \"$OUT/a.txt\" /tmp/a-$$.txt \"/tmp/a-$(date +%s).txt\"",
            "t=$(mktemp); F=$t; rm \"$t\"",
            "ssh server 'rm -f /tmp/example.txt'",
            "echo a > new.txt && echo a > gone.db && echo a >> dev.db",
            "npm test > debug.log 2>&1; ls >&2; cat < dev.db > /dev/null",
            "echo a > kept.db; echo a > dist/a.txt; echo a > empty.db; echo a > \"$OUT\"",
            "cp dev.db backup.db && cp -n new.txt dev.db && mv new.txt tmp",
            "cat new.txt | tee -a dev.db | tee out.txt",
            "B='delete a release repo > dev.db'; gh pr create --body \"$B\"",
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
            assert_eq!(asks(command, dir.path()), None, "{command}");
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
            ("rm -rf tmp/a.db", FILES),
            ("rm **/*.db", FILES),
            ("D=src; rm -rf \"$D\"", FILES),
            ("C='rm -rf src'; bash -c \"$C\"", FILES),
            ("bash <<< 'rm -rf src'", FILES),
            ("rm -f dev.db", ONLY_COPY),
            ("rm -f ./dev.db 2>/dev/null || true", ONLY_COPY),
            ("rm .env", ONLY_COPY),
            ("rm new.txt gone.db dev.db", ONLY_COPY),
            ("rm *.db", ONLY_COPY),
            ("rm test.db{,-{shm,wal}}", ONLY_COPY),
            ("rm uploads/a.txt", ONLY_COPY),
            ("rm tmp/a.db", ONLY_COPY),
            ("cd web && rm local.db", ONLY_COPY),
            ("rm src/../w*/local.db", ONLY_COPY),
            ("rm 'web/[id]/a.db'", ONLY_COPY),
            ("npm test; bash -c '/bin/rm -- dev.db'", ONLY_COPY),
            ("F=dev.db; rm \"$F\"", ONLY_COPY),
            ("F=\"new.txt dev.db\"; rm $F", ONLY_COPY),
            ("F='*.db'; rm $F", ONLY_COPY),
            ("for f in new dev; do rm -f \"${f}.db\"; done", ONLY_COPY),
            ("for f in *.db; do rm \"$f\"; done", ONLY_COPY),
            ("export D=web; cd \"$D\" && rm local.db", ONLY_COPY),
            ("bash -c 'F=dev.db; rm $F'", ONLY_COPY),
            ("rm \"$PWD/dev.db\"", ONLY_COPY),
            ("rm -f \"$FILE\"", UNKNOWN),
            ("rm \"${FILE%.ts}.js\"", UNKNOWN),
            ("rm $(git ls-files --others)", UNKNOWN),
            ("F=new.txt; F=$(ls | head -1); rm \"$F\"", UNKNOWN),
            ("F=new; F+=.txt; rm \"$F\"", UNKNOWN),
            ("while read -r f; do rm \"$f\"; done < list.txt", UNKNOWN),
            ("ssh server 'rm dev.db'", CLOUD),
            ("ssh server \"cd /srv && rm $FILE\"", CLOUD),
            ("echo a > dev.db", OVERWRITTEN),
            ("> dev.db", OVERWRITTEN),
            ("cat new.txt >| \"web/local.db\"", OVERWRITTEN),
            ("npm test &> dev.db", OVERWRITTEN),
            ("(echo a; echo b) > dev.db", OVERWRITTEN),
            ("cat > .env <<'EOF'\nA=1\nEOF", OVERWRITTEN),
            ("F=dev.db; echo a > \"$F\"", OVERWRITTEN),
            ("cp new.txt dev.db", OVERWRITTEN),
            ("mv -f new.txt tmp/a.db", OVERWRITTEN),
            ("cp src/a.txt uploads", OVERWRITTEN),
            ("truncate -s 0 dev.db", OVERWRITTEN),
            ("echo a | tee dev.db", OVERWRITTEN),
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
            ("psql <<< 'DROP TABLE users'", DATA),
            ("S='DROP TABLE users'; psql -c \"$S\"", DATA),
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
            assert_eq!(asks(command, dir.path()), Some(what), "{command}");
        }
    }

    #[test]
    fn a_built_folder_with_tracked_files_is_asked_about() {
        let dir = project();
        git::run(dir.path(), &["add", "-f", "dist/a.txt"]).unwrap();
        assert_eq!(asks("rm -rf dist", dir.path()), Some(FILES));
        let plain = tempfile::tempdir().unwrap();
        fs::create_dir(plain.path().join("dist")).unwrap();
        assert_eq!(asks("rm -rf dist", plain.path()), Some(FILES), "without Git nobody knows");
        assert_eq!(asks("rm -rf node_modules", plain.path()), None);
        fs::write(plain.path().join("dev.db"), "a").unwrap();
        assert_eq!(asks("rm dev.db", plain.path()), Some(ONLY_COPY), "it was there before the agent");
        assert_eq!(asks("rm a.log gone.txt; echo a > dev.db", plain.path()), None);
        let earlier = SystemTime::now() - std::time::Duration::from_secs(60);
        assert_eq!(destroys("rm dev.db", plain.path(), earlier), None, "the agent made it");
    }

    #[test]
    fn a_folder_can_hold_several_repositories() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["app", "[old] app"] {
            fs::rename(project().keep(), dir.path().join(name)).unwrap();
        }
        let shell = |command: &str| asks(command, dir.path());
        for command in ["rm -rf app/dist", "rm app/new.txt app/dist/a.txt", "rm app/kept.db", "cd app && rm -rf dist"] {
            assert_eq!(shell(command), None, "{command}");
        }
        assert_eq!(shell("rm -rf app/build"), Some(FILES));
        for command in ["rm app/dev.db", "rm */dev.db", "cd '[old] app' && rm *.db"] {
            assert_eq!(shell(command), Some(ONLY_COPY), "{command}");
        }
    }

    #[test]
    fn files_are_found_as_a_shell_finds_them() {
        let dir = project();
        let files = |folder: Option<&Path>, text: &str, literal: bool| {
            let home = dir.path().to_owned();
            let place = Place { folder: folder.map(Path::to_owned), home, since: SystemTime::now(), temporary: Vec::new() };
            let found = place.paths(&Word { text: text.into(), pattern: !literal, ..Default::default() });
            let name = |file: &PathBuf| file.strip_prefix(dir.path()).unwrap().to_string_lossy().into_owned();
            found.iter().filter(|file| file.is_file()).map(name).collect::<Vec<_>>()
        };
        let here = Some(dir.path());
        let full = |text: &str| dir.path().join(text).to_string_lossy().into_owned();
        assert_eq!(files(None, &full("dev.db"), true), ["dev.db"]);
        assert_eq!(files(None, &full("*.db"), false), ["dev.db", "empty.db", "kept.db"]);
        assert_eq!(files(None, "dev.db", true), [""; 0], "nobody knows where that is");
        assert_eq!(files(here, "*", false), ["debug.log", "dev.db", "empty.db", "kept.db", "new.txt", "test.db-wal"]);
        assert_eq!(files(here, "*.db", true), [""; 0], "in quotes it is a name");
        assert_eq!(files(here, "web/../{dev,no,kept}.db", true), ["dev.db", "kept.db"]);
        assert_eq!(files(here, "~/surely/not/there", false), [""; 0]);
    }
}
