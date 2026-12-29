//! Whether something would be changed outside of the folder that a task without a project has for itself.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::{shell, shell::Simple, Place, TEMPORARY};

/// Programs that only show something, or have been judged by what they write.
const READS: [&str; 44] = [
    "[", "[[", "awk", "basename", "cat", "cd", "column", "cut", "date", "diff", "dirname", "du", "echo", "egrep", "export", "false",
    "file", "find", "grep", "head", "jq", "less", "ls", "mdfind", "mdls", "popd", "printf", "pushd", "pwd", "realpath", "rg", "sleep",
    "sort", "source", "stat", "tail", "test", "tr", "tree", "true", "uniq", "wc", "which", "xxd",
];
const GIT_READS: [&str; 12] =
    ["blame", "branch", "describe", "diff", "grep", "log", "ls-files", "remote", "rev-parse", "shortlog", "show", "status"];
/// Where what is written goes nowhere.
const NOWHERE: [&str; 5] = ["/dev/null", "/dev/stdout", "/dev/stderr", "/dev/tty", "/dev/fd"];

/// Whether a command would change something outside of `bounds`, as far as it says so itself. `folder`
/// is where the shell is. Temporary files don't count, and a script can do more than can be seen here.
pub fn leaves(command: &str, folder: &Path, bounds: &[PathBuf]) -> bool {
    let Some(commands) = shell::read(command) else { return false };
    let mut place = Place {
        folder: Some(folder.to_owned()),
        home: folder.to_owned(),
        since: SystemTime::now(),
        temporary: shell::temporary_names(command),
    };
    commands.iter().any(|simple| {
        if matches!(simple.program(), "cd" | "pushd" | "popd") {
            place.enter(simple);
        }
        !simple.remote && place.changes(simple).iter().any(|path| !is_within(path, bounds))
    })
}

/// Whether a file is in one of `bounds`, or a temporary one. It does not have to exist.
pub fn is_within(path: &Path, bounds: &[PathBuf]) -> bool {
    let real = real(path);
    let roots = TEMPORARY.iter().map(|(root, _)| Path::new(root)).chain(NOWHERE.iter().map(Path::new));
    bounds.iter().map(PathBuf::as_path).chain(roots).any(|root| real.starts_with(root))
}

/// Where a path really leads, through every link that is there now.
fn real(path: &Path) -> PathBuf {
    let path = super::tidy(path);
    let there = path.ancestors().find_map(|above| Some((above.canonicalize().ok()?, path.strip_prefix(above).ok()?)));
    match there {
        Some((full, rest)) if rest.as_os_str().is_empty() => full,
        Some((full, rest)) => full.join(rest),
        None => path,
    }
}

impl Place {
    /// What a command would write, move or delete.
    fn changes(&self, simple: &Simple) -> Vec<PathBuf> {
        let mut words: Vec<_> = simple.writes.iter().chain(&simple.adds).collect();
        let names: Vec<_> = simple.words.iter().skip(1).filter(|word| !word.text.starts_with('-')).collect();
        let has = |wanted: &str| simple.words.iter().any(|word| word.text.starts_with(wanted));
        let program = simple.program();
        match program {
            "tee" | "touch" | "mkdir" | "rm" | "rmdir" | "unlink" | "truncate" | "trash" | "mv" | "shred" => words.extend(&names),
            "cp" | "ln" | "install" | "ditto" | "rsync" => words.extend(names.last()),
            "chmod" | "chown" | "chgrp" => words.extend(names.iter().skip(1)),
            _ => {}
        }
        let mut paths: Vec<_> = words.into_iter().flat_map(|word| self.paths(word)).collect();
        if matches!(program, "sed" | "perl") && has("-i") {
            // One of them is what to change in the files and not a file.
            paths.extend(names.iter().flat_map(|word| self.paths(word)).filter(|path| path.is_file()));
        }
        if program == "git" {
            let elsewhere = simple.words.iter().skip_while(|word| word.text != "-C").nth(1);
            let at: Vec<_> = elsewhere.map_or_else(|| self.folder.iter().cloned().collect(), |word| self.paths(word));
            let words = simple.words.iter().map(|word| word.text.as_str());
            if !words.skip(1).any(|word| GIT_READS.contains(&word)) {
                paths.extend(at);
            }
            if has("clone") && names.len() > 2 {
                paths.extend(names.last().into_iter().flat_map(|word| self.paths(word)));
            }
        } else if !program.is_empty() && !READS.contains(&program) {
            // Whatever it does, it does it there.
            paths.extend(self.folder.clone());
        }
        paths
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, os::unix::fs::symlink};

    use super::*;

    #[test]
    fn a_task_is_asked_about_what_it_changes_elsewhere() {
        let home = env::home_dir().unwrap();
        let own = home.join("Crewisle/Espresso machines");
        let asks = |command: &str| leaves(command, &own, std::slice::from_ref(&own));
        for command in [
            "ls ~/Documents && cat ~/.zshrc | head -5",
            "cd ~/Documents && ls -la && grep -rn invoice .",
            "echo a > table.md && echo b >> table.md 2>/dev/null",
            "mkdir -p data/raw && mv table.md data && rm data/table.md",
            "cp ~/Documents/costs.xlsx .",
            "python3 make.py && open -R table.xlsx",
            "cd data && python3 make.py; cd .. && ls",
            "git init && git add . && git commit -m 'to ~/Documents'",
            "git -C ~/Work/shop log --oneline",
            "sed -i '' 's/a/b/' table.md",
            "echo a > /tmp/notes.txt; cp table.md \"$TMPDIR/a\"; npm test > /dev/null 2>&1",
            "ssh server 'rm /srv/a.txt'",
            "sed -n '/total/p' table.md",
        ] {
            assert!(!asks(command), "{command}");
        }
        for command in [
            "echo 'alias a=b' >> ~/.zshrc",
            "echo a > ../other.txt",
            "cp table.md ~/Desktop/",
            "mv ~/Documents/costs.xlsx .",
            "ln -s $PWD/table.md \"$HOME/Desktop/table.md\"",
            "mkdir -p /opt/things",
            "touch ~/Documents/a.txt",
            "D=~/Documents; rm \"$D/a.txt\"",
            "cd ~/Work/shop && npm install",
            "cd ~/Work/shop && git commit -am done",
            "git -C ~/Work/shop checkout main",
            "git clone https://example.com/a.git ~/Work/a",
            "chmod 600 ~/.ssh/config",
            "cat table.md | tee -a ~/notes.md",
            "sed -i '' 's/a/b/' /etc/hosts",
            "bash -c 'echo a > ~/a.txt'",
        ] {
            assert!(asks(command), "{command}");
        }
        assert!(leaves("npm install", &home.join("Work/shop"), &[own]), "its shell has gone there before");
    }

    #[test]
    fn a_link_does_not_hide_where_something_is() {
        let dir = tempfile::tempdir().unwrap();
        let own = fs::canonicalize(dir.path()).unwrap();
        symlink("/etc", own.join("etc")).unwrap();
        assert!(is_within(&own.join("new/a.txt"), std::slice::from_ref(&own)));
        assert!(!is_within(&own.join("etc/new/hosts"), std::slice::from_ref(&own)));
        assert!(!is_within(Path::new("/etc/../etc/hosts"), std::slice::from_ref(&own)));
    }
}
