//! Writes what a person changed in a file, without undoing what an agent did to it meanwhile.

use std::{
    fs::OpenOptions,
    io::{ErrorKind, Read, Seek, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

use sha2::{Digest, Sha256};

use super::locate;
use crate::error::{AppError, AppResult};

/// Tells one state of a file from any other.
pub fn version(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// See `save_file`.
pub fn save(folder: &Path, path: &str, text: &str, seen: Option<&str>) -> AppResult<Option<String>> {
    let full = locate(folder, path)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(seen.is_none()).custom_flags(libc::O_NOFOLLOW);
    let mut file = match options.open(full) {
        Err(error) if matches!(error.kind(), ErrorKind::AlreadyExists | ErrorKind::NotFound) => return Ok(None),
        opened => opened?,
    };
    let mut present = Vec::new();
    file.read_to_end(&mut present)?;
    if seen.is_some_and(|seen| seen != version(&present)) {
        return Ok(None);
    }
    let present = String::from_utf8(present).map_err(|_| AppError::Invalid(format!("{path} is not in UTF-8")))?;
    let bytes = with_line_ends(&present, text).into_bytes();
    // Written over and not replaced by a new file, which would lose who may use it and its links.
    file.rewind()?;
    file.write_all(&bytes)?;
    file.set_len(bytes.len() as u64)?;
    Ok(Some(version(&bytes)))
}

/// The window knows only one kind of line end. Lines that were there keep theirs, and new ones
/// get the one that most have, so that Git shows no changes that nobody made.
fn with_line_ends(present: &str, text: &str) -> String {
    if !present.contains('\r') {
        return text.into();
    }
    let (old, new) = (lines(present), text.split('\n').collect::<Vec<_>>());
    let count = |end: &str| old.iter().filter(|line| line.1 == end).count();
    let usual = ["\n", "\r", "\r\n"].into_iter().max_by_key(|end| count(end)).unwrap_or("\n");
    let is_same = |(old, new): &(&(&str, &str), &&str)| old.0 == **new;
    let above = old.iter().zip(&new).take_while(is_same).count();
    let most = old.len().min(new.len()) - above;
    let below = old.iter().rev().zip(new.iter().rev()).take(most).take_while(is_same).count();

    let mut result = String::with_capacity(present.len().max(text.len()));
    for (index, line) in new.iter().enumerate() {
        let left = new.len() - index;
        let was = if index < above {
            Some(old[index].1)
        } else if left <= below {
            Some(old[old.len() - left].1)
        } else {
            None
        };
        result.push_str(line);
        if left > 1 {
            result.push_str(was.filter(|end| !end.is_empty()).unwrap_or(usual));
        }
    }
    result
}

/// Each line, and what ends it. The last one has no end.
fn lines(text: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\r', '\n']) {
        let next = at + if rest[at..].starts_with("\r\n") { 2 } else { 1 };
        found.push((&rest[..at], &rest[at..next]));
        rest = &rest[next..];
    }
    found.push((rest, ""));
    found
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::{symlink, MetadataExt, PermissionsExt},
    };

    use super::*;

    #[test]
    fn a_file_is_saved_only_over_the_state_that_was_seen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("run.sh");
        fs::write(&file, "one, and more\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        fs::hard_link(&file, dir.path().join("same.sh")).unwrap();
        let before = fs::metadata(&file).unwrap();
        let save = |text: &str, seen: Option<&str>| save(dir.path(), "run.sh", text, seen).unwrap();

        let first = version(b"one, and more\n");
        let second = save("two\n", Some(&first)).unwrap();
        assert_eq!(second, version(b"two\n"));
        assert_eq!(fs::read_to_string(dir.path().join("same.sh")).unwrap(), "two\n");
        let after = fs::metadata(&file).unwrap();
        assert_eq!((after.ino(), after.mode()), (before.ino(), before.mode()));

        fs::write(&file, "by an agent\n").unwrap();
        assert_eq!(save("three\n", Some(&second)), None);
        assert_eq!(save("three\n", None), None, "it is there");
        assert_eq!(fs::read_to_string(&file).unwrap(), "by an agent\n");

        fs::remove_file(&file).unwrap();
        assert_eq!(save("three\n", Some(&second)), None, "it is gone");
        assert!(!file.exists());
        assert_eq!(save("three\n", None), Some(version(b"three\n")));
        assert_eq!(fs::read_to_string(&file).unwrap(), "three\n");
    }

    #[test]
    fn nothing_outside_the_folder_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, outside) = (dir.path().join("in"), dir.path().join("outside.txt"));
        fs::create_dir(&folder).unwrap();
        fs::write(&outside, "x").unwrap();
        symlink(&outside, folder.join("link")).unwrap();
        symlink(dir.path(), folder.join("way-out")).unwrap();
        let seen = version(b"x");
        for path in ["../outside.txt", "way-out/outside.txt", "link", ""] {
            assert!(save(&folder, path, "y", Some(&seen)).is_err(), "{path}");
            assert!(!matches!(save(&folder, path, "y", None), Ok(Some(_))), "{path}");
        }
        assert_eq!(fs::read_to_string(&outside).unwrap(), "x");
    }

    #[test]
    fn line_ends_stay_as_they_are() {
        for (present, text, expected) in [
            ("a\nb\n", "a\nc\n", "a\nc\n"),
            ("a\r\nb\r\n", "a\nnew\nb\n", "a\r\nnew\r\nb\r\n"),
            // Mixed ones, of which only the changed lines are touched.
            ("a\nb\r\nc\r\nd\n", "a\nb\nx\ny\nd\n", "a\nb\r\nx\r\ny\r\nd\n"),
            ("a\r\nb", "a\nb\nc", "a\r\nb\r\nc"),
            ("a\r\nb\r\n", "a", "a"),
            ("a\r\nb\r\n", "", ""),
            ("a\rb\r", "a\nc\n", "a\rc\r"),
            ("a\r\na\r\n", "a\na\na\n", "a\r\na\r\na\r\n"),
        ] {
            assert_eq!(with_line_ends(present, text), expected, "{present:?} {text:?}");
            assert_eq!(with_line_ends(present, &present.replace("\r\n", "\n").replace('\r', "\n")), present);
        }
    }
}
