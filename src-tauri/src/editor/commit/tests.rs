use std::{fs, os::unix::fs::PermissionsExt};

use super::{super::testing::{world, World}, *};

fn short(items: &[Item]) -> Vec<String> {
    items.iter().map(|it| format!("{} {}", &format!("{:?}", it.kind)[..1], it.path)).collect()
}

fn both(w: &World) -> (Vec<String>, Vec<String>) {
    let it = staging(&w.folder).unwrap();
    (short(&it.staged), short(&it.unstaged))
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn everything_is_committed_unless_something_is_staged() {
    let w = world();
    assert_eq!(staging(&w.folder).unwrap().branch.as_deref(), Some("main"));
    w.write("a.txt", "one\n");
    w.write("new folder/ფაილი [1].txt", "x\n");
    assert_eq!(both(&w), (vec![], names(&["A a.txt", "A new folder/ფაილი [1].txt"])));
    stage(&w.folder, &names(&["a.txt"]), true).unwrap();
    assert_eq!(both(&w), (names(&["A a.txt"]), names(&["A new folder/ფაილი [1].txt"])));
    stage(&w.folder, &names(&["a.txt"]), false).unwrap();
    assert_eq!(both(&w).0, [""; 0], "also before the first commit");

    let done = commit(&w.folder, "  First: a\n\n# not a comment\n").unwrap();
    assert_eq!((done.subject.as_str(), done.files), ("First: a", 2));
    assert_eq!(w.git(&["log", "-1", "--format=%B"]).trim(), "First: a\n\n# not a comment");
    assert_eq!(both(&w), (vec![], vec![]));
    assert!(commit(&w.folder, "nothing").is_err() && commit(&w.folder, " \n").is_err());

    w.write("a.txt", "staged\n");
    stage(&w.folder, &names(&["a.txt"]), true).unwrap();
    w.write("a.txt", "staged\nand not\n");
    w.git(&["mv", "new folder/ფაილი [1].txt", "b.txt"]);
    w.write("c.txt", "later\n");
    assert_eq!(both(&w), (names(&["M a.txt", "R b.txt"]), names(&["M a.txt", "A c.txt"])));
    assert_eq!(staging(&w.folder).unwrap().staged[1].old_path.as_deref(), Some("new folder/ფაილი [1].txt"));
    assert_eq!(commit(&w.folder, "second").unwrap().files, 2);
    assert_eq!(w.git(&["show", "HEAD:a.txt"]), "staged\n");
    assert_eq!(both(&w).1, ["M a.txt", "A c.txt"]);
}

#[test]
fn a_commit_that_a_hook_refuses_leaves_all_as_it_was() {
    let w = world();
    w.write("a.txt", "one\n");
    w.commit("first");
    let hook = w.folder.join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\necho 'Running checks'\necho 'a.txt: line 1 is too long' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    w.write("a.txt", "two\n");
    w.write("b.txt", "b\n");
    let problem = commit(&w.folder, "second").unwrap_err().to_string();
    assert!(problem.contains("line 1 is too long"), "{problem}");
    assert_eq!(both(&w), (vec![], names(&["M a.txt", "A b.txt"])));
    stage(&w.folder, &names(&["b.txt"]), true).unwrap();
    assert!(commit(&w.folder, "second").is_err());
    assert_eq!(both(&w).0, ["A b.txt"], "the person staged that");
}

#[test]
fn a_push_sends_the_branch_and_never_overwrites() {
    let w = world();
    w.write("a.txt", "one\n");
    w.commit("first");
    assert!(push(&w.folder).unwrap_err().to_string().contains("no remote"));
    let remote = w.remote();
    w.git(&["switch", "-c", "feature/x"]);
    push(&w.folder).unwrap();
    let now = staging(&w.folder).unwrap();
    assert_eq!((now.upstream.as_deref(), now.ahead, now.has_remote), (Some("origin/feature/x"), 0, true));
    assert_eq!(git::run(&remote, &["log", "--format=%s", "feature/x"]).unwrap(), "first\n");

    w.write("a.txt", "two\n");
    let second = commit(&w.folder, "second").unwrap();
    assert_eq!(staging(&w.folder).unwrap().ahead, 1);
    assert_eq!(undo(&w.folder, &second.id).unwrap(), "second");
    assert_eq!((w.read("a.txt"), both(&w)), ("two\n".into(), (vec![], names(&["M a.txt"]))));
    let second = commit(&w.folder, "second").unwrap();
    push(&w.folder).unwrap();
    assert!(undo(&w.folder, &second.id).unwrap_err().to_string().contains("pushed already"));

    // Someone else pushes from elsewhere.
    w.git(&["reset", "--hard", "HEAD~1"]);
    w.write("a.txt", "three\n");
    let third = commit(&w.folder, "third").unwrap();
    let problem = push(&w.folder).unwrap_err().to_string();
    assert!(problem.contains("Pull them"), "{problem}");
    assert_eq!(git::run(&remote, &["log", "-1", "--format=%s", "feature/x"]).unwrap(), "second\n");
    w.git(&["commit", "--allow-empty", "-m", "fourth"]);
    assert!(undo(&w.folder, &third.id).unwrap_err().to_string().contains("since"));
}

#[test]
fn a_first_commit_can_be_taken_back_and_a_conflict_is_not_committed() {
    let w = world();
    w.write("a.txt", "one\n");
    let first = commit(&w.folder, "first").unwrap();
    assert_eq!(undo(&w.folder, &first.id).unwrap(), "first");
    assert!(w.has("a.txt") && !has_commit(&w.folder));
    commit(&w.folder, "first").unwrap();

    w.git(&["switch", "-c", "other"]);
    w.write("a.txt", "theirs\n");
    w.commit("theirs");
    w.git(&["switch", "main"]);
    w.write("a.txt", "ours\n");
    w.commit("ours");
    assert!(git::run(&w.folder, &["merge", "other"]).is_err());
    assert_eq!(both(&w).1, ["C a.txt"]);
    assert!(commit(&w.folder, "merged").unwrap_err().to_string().contains("conflict"));
    w.write("a.txt", "both\n");
    stage(&w.folder, &names(&["a.txt"]), true).unwrap();
    let merged = commit(&w.folder, "merged").unwrap();
    assert!(undo(&w.folder, &merged.id).unwrap_err().to_string().contains("joins"));
}

#[test]
fn what_is_staged_outside_of_the_folder_is_not_committed_unseen() {
    let mut w = world();
    w.write("app/a.txt", "one\n");
    w.write("b.txt", "b\n");
    w.commit("first");
    w.write("b.txt", "bb\n");
    w.git(&["add", "b.txt"]);
    w.write("app/a.txt", "two\n");
    w.folder.push("app");
    assert_eq!(both(&w), (vec![], names(&["M a.txt"])));
    assert!(commit(&w.folder, "second").unwrap_err().to_string().contains("outside"));
    w.git(&["reset", "--quiet"]);
    assert_eq!(commit(&w.folder, "second").unwrap().files, 1);
    assert_eq!(w.git(&["status", "--porcelain"]).trim(), "M b.txt");
    assert_eq!(staging(w.dir.path()).unwrap(), Staging::default());
}
