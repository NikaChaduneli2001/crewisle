//! What an agent has made in a folder of its own, for people to look at, open and take with them.

use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use serde::Serialize;
use tauri::{ipc::Response, State};

use super::{locate, walk};
use crate::{
    agents,
    database::Db,
    error::{AppError, AppResult},
    process,
};

const MAX_LISTED: usize = 500;
/// Of what is shown in the window as it is, such as a picture.
const MAX_SHOWN: u64 = 30 * 1024 * 1024;
const OPEN_LIMIT: Duration = Duration::from_secs(10);
/// Files that are only looked at when they are opened. An agent can write anything, so what could run
/// is shown in the Finder instead, where the person decides.
const DOCUMENTS: [&str; 41] = [
    "aac", "avif", "bmp", "csv", "doc", "docx", "epub", "gif", "heic", "htm", "html", "ics", "jpeg", "jpg", "json", "key", "log",
    "m4a", "markdown", "md", "mov", "mp3", "mp4", "numbers", "ods", "odt", "pages", "pdf", "png", "ppt", "pptx", "rtf", "svg",
    "tiff", "tsv", "txt", "wav", "webp", "xls", "xlsx", "xml",
];

#[derive(Debug, PartialEq, Serialize)]
pub struct Made {
    /// The ones that were changed last, the latest first.
    files: Vec<MadeFile>,
    count: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct MadeFile {
    path: String,
    /// In bytes.
    size: u64,
    /// When it was last written, in milliseconds since 1970.
    changed: u64,
    /// It opens in its own app. Anything else is shown in the Finder.
    opens: bool,
}

/// What is in the folder, without what is hidden there.
fn list(folder: &Path, limit: usize) -> Made {
    let is_hidden = |path: &str| path.split('/').any(|part| part.starts_with('.'));
    let mut files: Vec<_> = walk(folder)
        .into_iter()
        .filter(|path| !is_hidden(path))
        .filter_map(|path| {
            let about = folder.join(&path).symlink_metadata().ok().filter(fs::Metadata::is_file)?;
            let changed = about.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            let opens = is_document(Path::new(&path));
            Some(MadeFile { path, size: about.len(), changed: changed.as_millis() as u64, opens })
        })
        .collect();
    files.sort_by(|a, b| (Reverse(a.changed), &a.path).cmp(&(Reverse(b.changed), &b.path)));
    let count = files.len();
    files.truncate(limit);
    Made { files, count }
}

/// The files that were changed last, and how many there are.
pub fn names(folder: &Path, limit: usize) -> (Vec<String>, usize) {
    let made = list(folder, limit);
    (made.files.into_iter().map(|file| file.path).collect(), made.count)
}

/// Where a file is. One that leads out of the folder is none of it.
fn find(folder: &Path, path: &str) -> AppResult<PathBuf> {
    let full = locate(folder, path)?;
    match full.symlink_metadata() {
        Ok(about) if about.is_file() => Ok(full),
        _ => Err(AppError::Invalid(format!("{path} is no longer there"))),
    }
}

fn read(folder: &Path, path: &str) -> AppResult<Vec<u8>> {
    let full = find(folder, path)?;
    if full.metadata()?.len() > MAX_SHOWN {
        return Err(AppError::Invalid("This file is too large to show here.".into()));
    }
    Ok(fs::read(full)?)
}

fn is_document(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or_default().to_lowercase();
    DOCUMENTS.contains(&ending.as_str())
}

fn open(arguments: &[&str], path: &Path) -> AppResult<()> {
    let mut command = Command::new("/usr/bin/open");
    command.args(arguments).arg(path);
    let done = process::run(command, OPEN_LIMIT).map_err(AppError::Tool)?;
    if done.success { Ok(()) } else { Err(AppError::Tool(done.stderr.trim().to_owned())) }
}

#[tauri::command(async)]
pub fn list_made(db: State<'_, Db>, id: String, limit: Option<usize>) -> AppResult<Made> {
    Ok(list(&agents::place(&db, &id)?.1, limit.unwrap_or(MAX_LISTED)))
}

/// The content of a file, as it is.
#[tauri::command(async)]
pub fn read_made(db: State<'_, Db>, id: String, path: String) -> AppResult<Response> {
    Ok(Response::new(read(&agents::place(&db, &id)?.1, &path)?))
}

/// Opens a document in its own app, and shows anything else in the Finder.
#[tauri::command(async)]
pub fn open_made(db: State<'_, Db>, id: String, path: String) -> AppResult<()> {
    let full = find(&agents::place(&db, &id)?.1, &path)?;
    open(if is_document(&full) { &[] } else { &["-R"] }, &full)
}

/// Shows the folder in the Finder.
#[tauri::command(async)]
pub fn show_made(db: State<'_, Db>, id: String) -> AppResult<()> {
    open(&[], &agents::place(&db, &id)?.1)
}

/// Where a link in such a file may lead: to a page or a new mail, and to nothing that acts on this Mac.
fn is_web(url: &str) -> bool {
    let url = url.to_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|start| url.starts_with(start))
}

/// Opens a link in the person's browser.
#[tauri::command(async)]
pub fn open_link(url: String) -> AppResult<()> {
    if !is_web(&url) {
        return Err(AppError::Invalid("Only links to web pages can be opened".into()));
    }
    open(&[], Path::new(&url))
}

/// Copies a file to where the person chose, who was asked about one that is there already.
#[tauri::command(async)]
pub fn export_made(db: State<'_, Db>, id: String, path: String, to: PathBuf) -> AppResult<()> {
    let from = find(&agents::place(&db, &id)?.1, &path)?;
    if to.canonicalize().is_ok_and(|to| from.canonicalize().is_ok_and(|from| from == to)) {
        return Ok(()); // Copying a file onto itself would empty it.
    }
    fs::copy(from, to)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn the_latest_files_come_first_and_hidden_ones_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("data")).unwrap();
        fs::create_dir_all(dir.path().join("node_modules/a")).unwrap();
        for (age, path) in [(3, "data/raw.csv"), (1, "Comparison.md"), (2, "make.py"), (0, ".DS_Store"), (0, "node_modules/a/b.js")] {
            let file = fs::File::create(dir.path().join(path)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age * 60)).unwrap();
        }
        symlink("/etc/hosts", dir.path().join("hosts")).unwrap();
        let made = list(dir.path(), 2);
        assert_eq!(made.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["Comparison.md", "make.py"]);
        assert_eq!(made.files.iter().map(|file| file.opens).collect::<Vec<_>>(), [true, false]);
        assert_eq!(made.count, 3);
    }

    #[test]
    fn only_files_in_the_folder_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("own");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.png"), [0, 159]).unwrap();
        fs::write(dir.path().join("secret"), "x").unwrap();
        symlink(dir.path().join("secret"), folder.join("link")).unwrap();
        symlink(dir.path(), folder.join("up")).unwrap();
        assert_eq!(read(&folder, "a.png").unwrap(), [0, 159]);
        for path in ["../secret", "link", "up/secret", "", "/etc/hosts", "gone"] {
            assert!(read(&folder, path).is_err(), "{path}");
        }
    }

    #[test]
    fn only_links_to_the_web_are_opened() {
        for (url, opens) in [
            ("https://example.com/a", true),
            ("HTTP://example.com", true),
            ("mailto:a@example.com", true),
            ("file:///Applications/Calculator.app", false),
            ("/Applications/Calculator.app", false),
            ("x-apple.systempreferences:", false),
            ("-a", false),
        ] {
            assert_eq!(is_web(url), opens, "{url}");
        }
    }

    #[test]
    fn what_could_run_is_not_opened() {
        for (path, opens) in [("a.PDF", true), ("Costs.xlsx", true), ("run.command", false), ("a.app", false), ("a.sh", false), ("a", false)] {
            assert_eq!(is_document(Path::new(path)), opens, "{path}");
        }
    }
}
