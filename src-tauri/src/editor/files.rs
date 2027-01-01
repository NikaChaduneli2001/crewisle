//! Makes, moves and removes files for the person. What they remove goes to the Trash.

use std::{
    ffi::{c_char, CString},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};

use tauri::State;

use crate::{
    agents,
    changes::{locate, prepare},
    database::Db,
    error::{AppError, AppResult},
};

// Defined in macos-overlay/Bridge.swift.
extern "C" {
    fn crewisle_trash(path: *const c_char) -> bool;
}

fn taken(path: &str) -> AppError {
    AppError::Invalid(format!("{path} is there already"))
}

fn make(folder: &Path, path: &str, is_folder: bool) -> AppResult<()> {
    let full = prepare(folder, path)?;
    if full.symlink_metadata().is_ok() {
        return Err(taken(path));
    }
    if is_folder {
        fs::create_dir(full)?;
    } else {
        fs::OpenOptions::new().write(true).create_new(true).open(full)?;
    }
    Ok(())
}

fn rename(folder: &Path, from: &str, to: &str) -> AppResult<()> {
    let old = locate(folder, from)?;
    let about = old.symlink_metadata().map_err(|_| AppError::Invalid(format!("{from} is no longer there")))?;
    let new = prepare(folder, to)?;
    if about.is_dir() && new.starts_with(&old) && new != old {
        return Err(AppError::Invalid("A folder can't go into itself".into()));
    }
    // With other capitals it is the same file for macOS, which is no reason to refuse.
    let is_same = |other: fs::Metadata| (other.dev(), other.ino()) == (about.dev(), about.ino());
    if new.symlink_metadata().is_ok_and(|other| !is_same(other)) {
        return Err(taken(to));
    }
    Ok(fs::rename(old, new)?)
}

fn remove(folder: &Path, path: &str, trash: impl Fn(&Path) -> bool) -> AppResult<()> {
    let full = locate(folder, path)?;
    if full.symlink_metadata().is_err() {
        return Ok(());
    }
    if Path::new(path).components().any(|part| part.as_os_str().eq_ignore_ascii_case(".git")) {
        return Err(AppError::Invalid("That belongs to Git".into()));
    }
    if trash(&full) { Ok(()) } else { Err(AppError::Tool(format!("{path} could not be moved to the Trash"))) }
}

fn to_trash(path: &Path) -> bool {
    let Ok(path) = CString::new(path.to_string_lossy().into_owned()) else { return false };
    // SAFETY: the text lives until the call returns, and the function may be called on any thread.
    unsafe { crewisle_trash(path.as_ptr()) }
}

#[tauri::command(async)]
pub fn make_file(db: State<'_, Db>, id: String, path: String, is_folder: bool) -> AppResult<()> {
    make(&agents::place(&db, &id)?.1, &path, is_folder)
}

#[tauri::command(async)]
pub fn rename_file(db: State<'_, Db>, id: String, from: String, to: String) -> AppResult<()> {
    rename(&agents::place(&db, &id)?.1, &from, &to)
}

#[tauri::command(async)]
pub fn trash_file(db: State<'_, Db>, id: String, path: String) -> AppResult<()> {
    remove(&agents::place(&db, &id)?.1, &path, to_trash)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, os::unix::fs::symlink};

    use super::*;

    #[test]
    fn files_are_made_moved_and_removed_only_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, outside) = (dir.path().join("in"), dir.path().join("out"));
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&outside).unwrap();
        symlink(&outside, folder.join("way-out")).unwrap();

        make(&folder, "src/new/a.ts", false).unwrap();
        make(&folder, "docs", true).unwrap();
        assert!(folder.join("src/new/a.ts").is_file() && folder.join("docs").is_dir());
        assert!(make(&folder, "src/new/a.ts", false).unwrap_err().to_string().contains("there already"));
        for path in ["", "../x", "/tmp/x", "way-out/x", "way-out/deep/x", ".git/hooks/x", "src/new/a.ts/x"] {
            assert!(make(&folder, path, false).is_err(), "{path}");
        }
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);

        fs::write(folder.join("src/new/a.ts"), "x").unwrap();
        rename(&folder, "src/new/a.ts", "lib/b.ts").unwrap();
        assert_eq!(fs::read_to_string(folder.join("lib/b.ts")).unwrap(), "x");
        rename(&folder, "lib/b.ts", "lib/B.ts").unwrap();
        assert_eq!(fs::read_dir(folder.join("lib")).unwrap().next().unwrap().unwrap().file_name(), "B.ts");
        fs::write(folder.join("c.ts"), "c").unwrap();
        for (from, to) in [("c.ts", "lib/B.ts"), ("gone", "x"), ("c.ts", "way-out/c.ts"), ("lib", "lib/in/it"), ("../out", "x")] {
            assert!(rename(&folder, from, to).is_err(), "{from} {to}");
        }
        assert_eq!(fs::read_to_string(folder.join("c.ts")).unwrap(), "c");

        let trashed = RefCell::new(Vec::new());
        let trash = |path: &Path| {
            trashed.borrow_mut().push(path.to_owned());
            true
        };
        remove(&folder, "c.ts", trash).unwrap();
        remove(&folder, "gone", trash).unwrap();
        assert!(remove(&folder, "way-out/x/y", trash).is_err() && remove(&folder, "..", trash).is_err() && remove(&folder, "", trash).is_err());
        fs::create_dir(folder.join(".git")).unwrap();
        assert!(remove(&folder, ".git", trash).is_err());
        assert_eq!(*trashed.borrow(), [folder.join("c.ts")]);
        assert!(remove(&folder, "c.ts", |_| false).unwrap_err().to_string().contains("Trash"));
    }
}
