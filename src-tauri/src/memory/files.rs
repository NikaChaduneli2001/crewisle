//! The memory as Markdown files, to read and to keep. The database is what counts: the files
//! are written from it and follow every change.

use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use super::store::{self, Entry, Layer, CATEGORIES};
use crate::{database::Database, error::AppResult};

/// Starts every file, and tells the files of Crewisle from anything put next to them.
const MARK: &str = "<!-- Written by Crewisle from its memory. Change it in the app: edits here are replaced. -->";

/// The content of every file, by its path inside the memory folder.
fn render(db: &Database) -> AppResult<BTreeMap<PathBuf, String>> {
    let notes: Vec<_> = store::notes(db)?.into_iter().filter(|entry| entry.status == "active").collect();
    let sessions = store::sessions(db, None)?;
    let folders = folders(db)?;
    let mut files = BTreeMap::new();
    let mut add = |path: PathBuf, title: String, entries: Vec<&Entry>| {
        if !entries.is_empty() {
            let body: String = entries.into_iter().map(section).collect();
            files.insert(path, format!("{MARK}\n\n# {title}\n{body}"));
        }
    };

    for category in CATEGORIES.iter().filter(|category| category.layer != Layer::Agent) {
        let file = format!("{}.md", category.heading.to_lowercase().replace(' ', "-"));
        let of = |project: Option<&str>| {
            notes.iter().filter(|it| it.category == category.id && it.project_id.as_deref() == project).collect()
        };
        if category.layer == Layer::Global {
            add(Path::new("You").join(&file), category.heading.into(), of(None));
            continue;
        }
        for (project, (name, folder)) in &folders.projects {
            add(folder.join(&file), format!("{name}: {}", category.heading), of(Some(project)));
        }
    }
    for (agent, (name, path)) in &folders.agents {
        let own = |entry: &&Entry| entry.agent_id.as_deref() == Some(agent);
        add(path.clone(), name.clone(), notes.iter().filter(own).chain(sessions.iter().filter(own)).collect());
    }
    Ok(files)
}

fn section(entry: &Entry) -> String {
    let day = |time: &str| time.get(..10).unwrap_or_default().to_owned();
    let source = match (entry.layer.as_str(), entry.origin.as_str(), &entry.said, &entry.learned_by) {
        (_, "manual", ..) => "Written by you".into(),
        ("session", ..) => "A session".into(),
        (_, _, Some(said), _) => format!("You said: “{said}”"),
        ("global", ..) => "Confirmed by you".into(),
        (_, _, _, Some(agent)) => format!("Noted by {agent}"),
        _ => "Noted by an agent".into(),
    };
    format!("\n## {}\n\n{}\n\n_{source}, {}_\n", entry.title, entry.content, day(&entry.updated_at))
}

type Named = BTreeMap<String, (String, PathBuf)>;

struct Folders {
    projects: Named,
    agents: Named,
}

/// A folder for each project and a file for each agent, called what they are called. Where
/// two would get the same path, the later one also gets a part of its id.
fn folders(db: &Database) -> AppResult<Folders> {
    let connection = db.lock()?;
    let read = |sql: &str| -> AppResult<Vec<(String, String, String)>> {
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    };
    let mut taken = std::collections::HashSet::new();
    let mut free = |folder: &Path, name: &str, id: &str, ending: &str| {
        let name = file_name(name);
        let path = folder.join(format!("{name}{ending}"));
        if taken.insert(path.to_string_lossy().to_lowercase()) {
            return path;
        }
        folder.join(format!("{name} {}{ending}", id.get(..8).unwrap_or(id)))
    };
    let mut projects = Named::new();
    for (id, name, _) in read("SELECT id, name, '' FROM projects ORDER BY created_at, id")? {
        let path = free(Path::new("Projects"), &name, &id, "");
        projects.insert(id, (name, path));
    }
    let mut agents = Named::new();
    for (id, name, project) in read("SELECT id, name, project_id FROM agents ORDER BY created_at, id")? {
        let path = free(&projects[&project].1.join("Agents"), &name, &id, ".md");
        agents.insert(id, (name, path));
    }
    Ok(Folders { projects, agents })
}

fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c == '/' || c == ':' || c.is_control() { '-' } else { c }).collect();
    let safe = safe.trim().trim_start_matches('.');
    let short: String = safe.chars().take(60).collect();
    if short.is_empty() { "Unnamed".into() } else { short }
}

/// Makes the files in `root` say what the memory says.
pub fn sync(db: &Database, root: &Path) -> AppResult<()> {
    let files = render(db)?;
    DirBuilder::new().recursive(true).mode(0o700).create(root)?;
    for (path, content) in &files {
        let path = root.join(path);
        if fs::read_to_string(&path).is_ok_and(|present| present == *content) {
            continue;
        }
        DirBuilder::new().recursive(true).mode(0o700).create(path.parent().unwrap_or(root))?;
        let half = path.with_extension("md.new");
        OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&half)?.write_all(content.as_bytes())?;
        fs::rename(&half, &path)?;
    }
    clear(root, root, &files)
}

/// Removes files of ours that nothing is remembered for any more, and folders left empty.
fn clear(root: &Path, folder: &Path, files: &BTreeMap<PathBuf, String>) -> AppResult<()> {
    for item in fs::read_dir(folder)? {
        let path = item?.path();
        if path.is_dir() && !path.is_symlink() {
            clear(root, &path, files)?;
            let _ = fs::remove_dir(&path); // Fails while something is in it.
        } else if !path.strip_prefix(root).is_ok_and(|it| files.contains_key(it))
            && fs::read_to_string(&path).is_ok_and(|text| text.starts_with(MARK))
        {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Everything in one text, for the person to take along.
pub fn export(db: &Database) -> AppResult<String> {
    let files = render(db)?;
    let parts: Vec<_> = files.values().map(|text| text.trim_start_matches(MARK).trim()).collect();
    Ok(if parts.is_empty() { "Nothing is remembered yet.\n".into() } else { format!("{}\n", parts.join("\n\n")) })
}
