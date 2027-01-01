use std::os::unix::fs::symlink;

use super::{super::testing::world, *};

fn query(text: &str) -> Query {
    Query { text: text.into(), ..Default::default() }
}

/// In short: `a.txt:2:4+3`.
fn short(found: &Found) -> Vec<String> {
    let of = |file: &FoundFile| file.matches.iter().map(|it| format!("{}:{}:{}+{}", file.path, it.line, it.at, it.length)).collect::<Vec<_>>();
    found.files.iter().flat_map(of).collect()
}

#[test]
fn text_is_found_in_every_file_that_git_does_not_ignore() {
    let w = world();
    w.write(".gitignore", "dist\n");
    w.write("a.txt", "first\nსად არის price და Price\r\nprices\n");
    w.write("src/b.ts", "const x = '😀'; total(price);\n");
    w.write("dist/c.js", "price\n");
    w.write("picture.png", b"price\0price");
    symlink(w.folder.join("a.txt"), w.folder.join("link.txt")).unwrap();

    let found = search(&w.folder, &query("price")).unwrap();
    assert_eq!(short(&found), ["a.txt:2:9+5", "a.txt:2:18+5", "a.txt:3:0+5", "src/b.ts:1:22+5"]);
    assert_eq!((found.count, found.more), (4, false));
    let first = &found.files[0].matches[0];
    assert_eq!((first.before.as_str(), first.found.as_str(), first.after.as_str()), ("სად არის ", "price", " და Price"));
    assert_eq!(search(&w.folder, &Query { case: true, ..query("price") }).unwrap().count, 3);
    assert_eq!(search(&w.folder, &Query { word: true, ..query("price") }).unwrap().count, 3);
    assert_eq!(search(&w.folder, &Query { regex: true, ..query(r"total\((\w+)\)") }).unwrap().count, 1);
    assert_eq!(search(&w.folder, &query("total(")).unwrap().count, 1, "it is no pattern");
    assert_eq!(search(&w.folder, &query("")).unwrap(), Found::default());
    assert_eq!(search(&w.folder, &Query { regex: true, ..query("x*") }).unwrap().count, 1, "nothing is not found");
    let problem = search(&w.folder, &Query { regex: true, ..query("a(") }).unwrap_err().to_string();
    assert!(problem.contains("no valid pattern") && problem.contains("unclosed group"), "{problem}");

    w.write("many.txt", "price ".repeat(3_000));
    let found = search(&w.folder, &query("price")).unwrap();
    assert_eq!((found.count, found.more), (MAX_MATCHES, true));
}

#[test]
fn only_the_named_files_are_replaced_in() {
    let w = world();
    w.write("a.txt", "price\r\nno\r\nPRICE price\r\n");
    w.write("b.txt", "price\n");
    w.write("c.txt", "nothing\n");
    symlink(w.folder.join("b.txt"), w.folder.join("link.txt")).unwrap();
    let paths = ["a.txt", "c.txt", "gone.txt", "link.txt"].map(String::from);
    let done = replace(&w.folder, &query("price"), "$1 cost", &paths).unwrap();
    assert_eq!(done, Replaced { files: 1, count: 3, skipped: vec!["gone.txt".into(), "link.txt".into()] });
    assert_eq!(w.read("a.txt"), "$1 cost\r\nno\r\n$1 cost $1 cost\r\n");
    assert_eq!(w.read("b.txt"), "price\n");

    let pattern = Query { regex: true, ..query(r"(\w+)\((\w+)\)") };
    w.write("b.txt", "total(price)\n");
    replace(&w.folder, &pattern, "$2st.$1($&)", &["b.txt".into()]).unwrap();
    assert_eq!(w.read("b.txt"), "pricest.total(total(price))\n");
    assert!(replace(&w.folder, &query("x"), "y", &["../out.txt".into()]).unwrap().skipped.len() == 1);
}
