use super::{super::testing::world, *};
use crate::changes::Content;

fn text(text: &str) -> Content {
    Content::Text { text: text.into() }
}

#[test]
fn another_branch_is_looked_at_while_the_folder_stays_as_it_is() {
    let w = world();
    assert_eq!(list(&w.folder).unwrap().branches, [], "without a commit there is none");
    w.write("a.txt", "one\n");
    w.write("only main/ფაილი.txt", "x\n");
    w.commit("first");
    w.git(&["switch", "-c", "release/2.3"]);
    w.write("a.txt", "two\n");
    w.write("old.txt", "gone since\n");
    w.commit("Fix: the price | a b");
    w.git(&["switch", "main"]);
    w.write("a.txt", "three\n");

    let found = list(&w.folder).unwrap();
    assert_eq!((found.current.as_deref(), found.main.as_deref()), (Some("main"), Some("main")));
    let release = found.branches.iter().find(|branch| branch.name == "release/2.3").unwrap();
    assert_eq!((release.remote, release.subject.as_str(), &release.elsewhere), (false, "Fix: the price | a b", &None));
    assert_eq!((release.ahead, release.behind), (Some(1), Some(0)));
    assert!(release.time > 1_700_000_000);

    assert_eq!(files(&w.folder, "release/2.3").unwrap().paths, ["a.txt", "old.txt", "only main/ფაილი.txt"]);
    let sides = read(&w.snapshots, &w.agent, &w.folder, "release/2.3", "a.txt").unwrap();
    assert_eq!((sides.before, sides.after), (text("two\n"), text("three\n")));
    let sides = read(&w.snapshots, &w.agent, &w.folder, "release/2.3", "old.txt").unwrap();
    assert_eq!((sides.before, sides.after, sides.version), (text("gone since\n"), Content::Missing, None));
    let differ = compare(&w.snapshots, &w.agent, &w.folder, "release/2.3").unwrap();
    assert_eq!(differ.iter().map(Change::path).collect::<Vec<_>>(), ["a.txt", "old.txt"]);
    assert_eq!(w.read("a.txt"), "three\n");
    assert_eq!(current(&w.folder).as_deref(), Some("main"));

    for revision in ["gone", "--all", "", "HEAD:a.txt", "-1"] {
        assert!(files(&w.folder, revision).is_err(), "{revision}");
    }
}

#[test]
fn branches_of_a_remote_and_of_other_folders_are_told_apart() {
    let w = world();
    w.write("a.txt", "one\n");
    w.commit("first");
    w.remote();
    w.git(&["branch", "shared"]);
    w.git(&["branch", "theirs"]);
    w.git(&["push", "origin", "main", "shared", "theirs"]);
    w.git(&["branch", "-D", "theirs"]);
    w.git(&["remote", "set-head", "origin", "main"]);
    let other = w.dir.path().canonicalize().unwrap().join("other");
    w.git(&["worktree", "add", &other.to_string_lossy(), "shared"]);

    let found = list(&w.folder).unwrap();
    let mut names: Vec<_> = found.branches.iter().map(|it| (it.name.as_str(), it.remote, it.elsewhere.clone())).collect();
    names.sort();
    assert_eq!(names, [("main", false, None), ("origin/theirs", true, None), ("shared", false, Some(other))]);

    switch(&w.folder, "origin/theirs", false).unwrap();
    assert_eq!(current(&w.folder).as_deref(), Some("theirs"));
    assert_eq!(w.git(&["rev-parse", "--abbrev-ref", "theirs@{upstream}"]).trim(), "origin/theirs");
    assert!(switch(&w.folder, "shared", false).is_err(), "another folder has it");
}

#[test]
fn switching_never_loses_what_is_not_committed() {
    let w = world();
    w.write("a.txt", "one\n");
    w.write("b.txt", "b\n");
    w.commit("first");
    switch(&w.folder, "feature/new", true).unwrap();
    assert!(switch(&w.folder, "feature/new", true).is_err());
    w.write("a.txt", "two\n");
    w.commit("second");
    w.write("a.txt", "mine\n");
    let problem = switch(&w.folder, "main", false).unwrap_err().to_string();
    assert!(problem.contains("Commit them first"), "{problem}");
    assert_eq!((w.read("a.txt"), current(&w.folder).as_deref()), ("mine\n".into(), Some("feature/new")));

    w.git(&["checkout", "a.txt"]);
    w.write("b.txt", "goes along\n");
    switch(&w.folder, "main", false).unwrap();
    assert_eq!((w.read("a.txt"), w.read("b.txt")), ("one\n".into(), "goes along\n".into()));
    for name in ["", "-f", "a b", "a..b", "@{-1}", "gone", "--detach"] {
        assert!(switch(&w.folder, name, false).is_err(), "{name}");
        assert!(name == "gone" || switch(&w.folder, name, true).is_err(), "{name}");
    }
}

#[test]
fn a_file_has_its_history_and_each_line_its_author() {
    let w = world();
    w.write("src/old name.txt", "one\ntwo\nthree\nfour\n");
    w.commit("first");
    w.write("other.txt", "x\n");
    w.commit("not about it");
    w.git(&["mv", "src/old name.txt", "src/new.txt"]);
    w.commit("renamed");
    w.write("src/new.txt", "one\n2\nthree\nfour\n");
    w.commit("changed");

    let found = history(&w.folder, "src/new.txt").unwrap();
    let short: Vec<_> = found.iter().map(|it| (it.subject.as_str(), it.path.as_str(), it.author.as_str())).collect();
    assert_eq!(short, [("changed", "src/new.txt", "Test"), ("renamed", "src/new.txt", "Test"), ("first", "src/old name.txt", "Test")]);
    let sides = read(&w.snapshots, &w.agent, &w.folder, &found[2].id, &found[2].path).unwrap();
    assert_eq!(sides.before, text("one\ntwo\nthree\nfour\n"));
    assert_eq!(history(&w.folder, "gone.txt").unwrap(), []);

    let of = |line, text: Option<&str>| author(&w.folder, "src/new.txt", line, text.map(String::from));
    let two = of(2, None).unwrap();
    assert_eq!((two.commit.as_ref(), two.subject.as_str(), two.author.as_str()), (Some(&found[0].id), "changed", "Test"));
    assert_eq!(of(1, None).unwrap().subject, "first");
    let typed = Some("new\none\n2\nthree\nfour\n");
    assert_eq!(of(1, typed).unwrap().commit, None);
    assert_eq!(of(3, typed).unwrap().subject, "changed");
    assert_eq!(of(99, None), None);
    assert_eq!(author(&w.folder, "unknown.txt", 1, None), None);
}

#[test]
fn in_a_part_of_a_repository_only_that_part_counts() {
    let mut w = world();
    w.write("app/a.txt", "one\n");
    w.write("b.txt", "b\n");
    w.commit("first");
    w.write("app/a.txt", "two\n");
    w.write("b.txt", "bb\n");
    w.folder.push("app");
    assert_eq!(files(&w.folder, "main").unwrap().paths, ["a.txt"]);
    let differ = compare(&w.snapshots, &w.agent, &w.folder, "main").unwrap();
    assert_eq!(differ.iter().map(Change::path).collect::<Vec<_>>(), ["a.txt"]);
    assert_eq!(read(&w.snapshots, &w.agent, &w.folder, "main", "a.txt").unwrap().before, text("one\n"));
    assert_eq!(history(&w.folder, "a.txt").unwrap()[0].path, "a.txt");
}
