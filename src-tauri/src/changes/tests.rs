use std::os::unix::fs::{symlink, PermissionsExt};

use tempfile::TempDir;

use super::*;
use crate::database::Database;

struct World {
    snapshots: Snapshots,
    agent: Agent,
    dir: TempDir,
}

fn commit(folder: &Path, message: &str) {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    git::run(folder, &["add", "-A"]).unwrap();
    git::run(folder, &[&identity[..], &["commit", "-m", message]].concat()).unwrap();
}

/// An agent in a folder with an apostrophe and a space, as people have them.
fn world(is_repository: bool) -> World {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("Nika's project");
    fs::create_dir(&project).unwrap();
    if is_repository {
        git::run(&project, &["init", "-b", "main"]).unwrap();
        fs::write(project.join(".gitignore"), "ignored\n").unwrap();
        fs::write(project.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        fs::write(project.join("old.txt"), "a\nb\nc\nd\ne\nf\n").unwrap();
        commit(&project, "first");
    }
    let db = Database::in_memory();
    db.lock()
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a', 'A', '/a', '', '');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '{}', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, status, created_at, updated_at)
                 VALUES ('x', 'X', 'p', 'a', 'shared', 'idle', '', '');",
            project.to_string_lossy().replace('\'', "''")
        ))
        .unwrap();
    let (agent, _) = agents::place(&db, "x").unwrap();
    World { snapshots: Snapshots::new(dir.path().join("snapshots")), agent, dir }
}

impl World {
    fn folder(&self) -> &Path {
        &self.agent.project_path
    }

    fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let path = self.folder().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn begin(&self) {
        self.snapshots.begin(&self.agent.id, self.folder()).unwrap();
    }

    fn list(&self, since: Since) -> (Since, Vec<Change>) {
        match list(&self.snapshots, &self.agent, self.folder(), since).unwrap() {
            Changes::Known { since, files, .. } => (since, files),
            Changes::NotRepository => panic!("it is a repository"),
        }
    }

    /// In short: `M a.txt +1 -0`.
    fn short(&self, since: Since) -> Vec<String> {
        let count = |lines: Option<u64>| lines.map_or("?".into(), |lines| lines.to_string());
        let line = |it: &Change| {
            let kind = &format!("{:?}", it.kind)[..1];
            format!("{kind} {} +{} -{}", it.path, count(it.added), count(it.removed))
        };
        self.list(since).1.iter().map(line).collect()
    }

    fn read(&self, since: Since, path: &str) -> (Content, Content) {
        let sides = read(&self.snapshots, &self.agent, self.folder(), since, path, None).unwrap();
        (sides.before, sides.after)
    }
}

fn text(text: &str) -> Content {
    Content::Text { text: text.into() }
}

#[test]
fn a_task_shows_its_own_changes_even_when_they_are_committed() {
    let w = world(true);
    w.write("a.txt", "one\ntwo\nthree\nmine\n");
    w.write("mine.txt", "not saved yet\n");
    assert_eq!(w.list(Since::Task).0, Since::Commit, "nothing was seen to begin");

    w.begin();
    assert_eq!(w.short(Since::Task), [""; 0]);
    w.write("a.txt", "one\n2\nthree\nmine\n");
    w.write("new/ფაილი.txt", "x\n");
    w.write("ignored/big.log", "x\n");
    fs::rename(w.folder().join("old.txt"), w.folder().join("moved.txt")).unwrap();
    let expected = ["M a.txt +1 -1", "R moved.txt +0 -0", "A new/ფაილი.txt +1 -0"];
    assert_eq!(w.short(Since::Task), expected);
    assert_eq!(w.list(Since::Task).1[1].old_path.as_deref(), Some("old.txt"));
    assert_eq!(w.read(Since::Task, "a.txt"), (text("one\ntwo\nthree\nmine\n"), text("one\n2\nthree\nmine\n")));
    assert_eq!(w.read(Since::Task, "new/ფაილი.txt"), (Content::Missing, text("x\n")));
    assert_eq!(w.short(Since::Commit).len(), 4, "with what was there before the task");

    commit(w.folder(), "second");
    assert_eq!(w.short(Since::Task), expected);
    assert_eq!(w.short(Since::Commit), [""; 0]);
    w.begin();
    assert_eq!(w.short(Since::Task), [""; 0], "the next task starts anew");
}

#[test]
fn the_repository_stays_as_it_was() {
    let w = world(true);
    w.write("a.txt", "changed\n");
    let all = || {
        let mut found: Vec<_> = walk(&w.folder().join(".git"))
            .into_iter()
            .map(|path| {
                let about = fs::metadata(w.folder().join(".git").join(&path)).unwrap();
                (path, about.len(), about.modified().unwrap())
            })
            .collect();
        found.sort();
        found
    };
    let before = all();
    w.begin();
    w.write("b.txt", "new\n");
    assert_eq!(w.short(Since::Task), ["A b.txt +1 -0"]);
    w.read(Since::Task, "a.txt");
    assert_eq!(all(), before);
    assert_eq!(git::run(w.folder(), &["diff", "--cached", "--name-only"]).unwrap(), "");

    w.snapshots.forget("x").unwrap();
    assert!(!w.dir.path().join("snapshots/x").exists());
    assert_eq!(w.snapshots.base("x"), None);
}

#[test]
fn one_odd_file_does_not_hide_the_others() {
    let w = world(true);
    w.begin();
    w.write("secret", "x");
    fs::set_permissions(w.folder().join("secret"), fs::Permissions::from_mode(0o000)).unwrap();
    fs::File::create(w.folder().join("video.mov")).unwrap().set_len(MAX_TEXT * 20).unwrap();
    fs::File::create(w.folder().join("long.txt")).unwrap().set_len(MAX_TEXT + 1).unwrap();
    w.write("picture.png", b"\x89PNG\0\0");
    symlink("/etc/hosts", w.folder().join("link")).unwrap();
    let nested = w.folder().join("nested");
    fs::create_dir(&nested).unwrap();
    git::run(&nested, &["init"]).unwrap();
    // A folder in the place of a file.
    fs::remove_file(w.folder().join("a.txt")).unwrap();
    w.write("a.txt/inner.txt", "x\n");
    fs::remove_file(w.folder().join("old.txt")).unwrap();
    fs::create_dir(w.folder().join("old.txt")).unwrap();

    let expected = ["D a.txt +0 -3", "A a.txt/inner.txt +1 -0", "A link +1 -0", "A long.txt +? -?", "D old.txt +0 -6", "A picture.png +? -?"];
    assert_eq!(w.short(Since::Task), expected);
    assert_eq!(w.read(Since::Task, "picture.png"), (Content::Missing, Content::Binary));
    assert_eq!(w.read(Since::Task, "long.txt").1, Content::TooLarge);
    assert_eq!(w.read(Since::Task, "link").1, text("/etc/hosts"), "what is outside is not opened");
}

#[test]
fn nothing_outside_the_folder_is_read() {
    let w = world(true);
    fs::write(w.dir.path().join("outside.txt"), "secret").unwrap();
    symlink(w.dir.path(), w.folder().join("way-out")).unwrap();
    for path in ["../outside.txt", "way-out/outside.txt", "/etc/hosts", ""] {
        assert!(current(w.folder(), path).is_err(), "{path}");
    }
    assert_eq!(current(w.folder(), "nope/nope.txt").unwrap(), (Content::Missing, None));
}

#[test]
fn only_what_would_be_saved_as_it_is_can_be_edited() {
    let w = world(true);
    w.write("latin.txt", b"caf\xe9\n");
    w.write("picture.png", b"\x89PNG\0\0");
    w.write("zero.txt", "a\0b");
    w.write("locked.txt", "x\n");
    fs::set_permissions(w.folder().join("locked.txt"), fs::Permissions::from_mode(0o444)).unwrap();
    symlink("a.txt", w.folder().join("link")).unwrap();
    let can_edit = |path| current(w.folder(), path).unwrap().1.is_some();
    assert!(can_edit("a.txt"));
    for path in ["latin.txt", "picture.png", "zero.txt", "locked.txt", "link"] {
        assert!(!can_edit(path), "{path}");
    }
    assert_eq!(current(w.folder(), "latin.txt").unwrap().0, text("caf\u{fffd}\n"));

    // What was saved is the state that is read next.
    let seen = current(w.folder(), "a.txt").unwrap().1;
    let saved = save::save(w.folder(), "a.txt", "mine\n", seen.as_deref()).unwrap();
    assert!(saved.is_some());
    assert_eq!(current(w.folder(), "a.txt").unwrap(), (text("mine\n"), saved));
}

#[test]
fn a_repository_without_commits_is_all_new() {
    let w = world(false);
    git::run(w.folder(), &["init", "-b", "main"]).unwrap();
    w.write("a.txt", "1\n");
    assert_eq!(w.short(Since::Commit), ["A a.txt +1 -0"]);
    w.begin();
    w.write("a.txt", "2\n");
    assert_eq!(w.short(Since::Task), ["M a.txt +1 -1"]);
    assert_eq!(w.read(Since::Commit, "a.txt"), (Content::Missing, text("2\n")));
}

#[test]
fn a_folder_without_git_still_shows_its_code() {
    let w = world(false);
    w.write("src/main.rs", "fn main() {}\n");
    w.write("node_modules/x/index.js", "");
    assert!(is_no_repository(&w.snapshots.begin("x", w.folder()).unwrap_err()));
    let changes = list(&w.snapshots, &w.agent, w.folder(), Since::Task).unwrap();
    assert_eq!(changes, Changes::NotRepository);
    assert_eq!(files(w.folder()).unwrap(), Files { paths: vec!["src/main.rs".into()], more: false });
    let (before, after) = w.read(Since::Task, "src/main.rs");
    assert_eq!((before, after), (text("fn main() {}\n"), text("fn main() {}\n")));
}

#[test]
fn repositories_side_by_side_say_themselves_what_is_code() {
    let w = world(false);
    w.write("notes.md", "x\n");
    for name in ["app", "libs/shared"] {
        w.write(&format!("{name}/.gitignore"), "dist\n");
        w.write(&format!("{name}/src/ფაილი.ts"), "x\n");
        w.write(&format!("{name}/dist/built.js"), "x\n");
        git::run(&w.folder().join(name), &["init", "-b", "main"]).unwrap();
    }
    let expected = ["app/.gitignore", "app/src/ფაილი.ts", "libs/shared/.gitignore", "libs/shared/src/ფაილი.ts", "notes.md"];
    assert_eq!(files(w.folder()).unwrap().paths, expected);
    assert_eq!(w.read(Since::Task, "app/src/ფაილი.ts").1, text("x\n"));
}

#[test]
fn a_project_inside_a_repository_sees_only_itself() {
    let mut w = world(true);
    w.write("app/code.txt", "1\n");
    commit(w.folder(), "app");
    let root = w.agent.project_path.clone();
    w.agent.project_path = root.join("app");
    w.begin();
    fs::write(root.join("a.txt"), "changed\n").unwrap();
    fs::write(root.join("app/code.txt"), "2\n").unwrap();
    git::run(&root, &["add", "a.txt"]).unwrap();
    assert_eq!(w.short(Since::Task), ["M code.txt +1 -1"]);
    assert_eq!(w.short(Since::Commit), ["M code.txt +1 -1"]);
    assert_eq!(w.read(Since::Task, "code.txt"), (text("1\n"), text("2\n")));
    assert_eq!(files(w.folder()).unwrap().paths, ["code.txt"]);
}

#[test]
fn a_worktree_shows_all_of_its_branch() {
    let mut w = world(true);
    let project = w.agent.project_path.clone();
    let root = w.dir.path().join("worktree");
    git::run(&project, &["worktree", "add", "-b", "own", &root.to_string_lossy()]).unwrap();
    w.agent.worktree_path = Some(root.clone());
    let short = |since| {
        let changes = list(&w.snapshots, &w.agent, &root, since).unwrap();
        let Changes::Known { since, files, .. } = changes else { panic!() };
        (since, files.into_iter().map(|file| file.path).collect::<Vec<_>>())
    };
    fs::write(root.join("b.txt"), "1\n").unwrap();
    commit(&root, "on the branch");
    fs::write(root.join("c.txt"), "1\n").unwrap();
    fs::write(project.join("elsewhere.txt"), "1\n").unwrap();
    commit(&project, "on main meanwhile");
    assert_eq!(short(Since::Branch), (Since::Branch, vec!["b.txt".into(), "c.txt".into()]));
    assert_eq!(short(Since::Commit), (Since::Commit, vec!["c.txt".into()]));
}

#[test]
fn deleted_files_are_not_listed_as_code() {
    let w = world(true);
    fs::remove_file(w.folder().join("a.txt")).unwrap();
    w.write("b.txt", "");
    w.write("ignored/x", "");
    assert_eq!(files(w.folder()).unwrap().paths, [".gitignore", "b.txt", "old.txt"]);
}
