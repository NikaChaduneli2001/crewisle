//! Finds and replaces text in all files of a folder.

use std::{fs, path::Path, sync::atomic::{AtomicUsize, Ordering}, thread};

use regex::{NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::{
    agents,
    changes::{self, save, Content, MAX_TEXT},
    database::Db,
    error::{AppError, AppResult},
};

const MAX_MATCHES: usize = 2000;
/// Of one line, in characters before and after what was found.
const AROUND: (usize, usize) = (40, 160);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Query {
    text: String,
    case: bool,
    word: bool,
    regex: bool,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Found {
    files: Vec<FoundFile>,
    count: usize,
    /// There are more than are listed.
    more: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct FoundFile {
    path: String,
    matches: Vec<Match>,
}

/// Places in a line are counted as the window does, in units of UTF-16.
#[derive(Debug, PartialEq, Serialize)]
pub struct Match {
    /// Counted from 1.
    line: usize,
    /// Where it is in the line, and how long it is.
    at: usize,
    length: usize,
    /// The line around it, in parts.
    before: String,
    found: String,
    after: String,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Replaced {
    files: usize,
    count: usize,
    /// Files that could not be written, or that changed meanwhile.
    skipped: Vec<String>,
}

impl Query {
    fn pattern(&self) -> AppResult<Regex> {
        let mut pattern = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        if self.word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        let built = RegexBuilder::new(&pattern).case_insensitive(!self.case).size_limit(4 << 20).build();
        built.map_err(|error| {
            let reason = error.to_string();
            let reason = reason.lines().last().unwrap_or_default().trim_start_matches("error: ").to_owned();
            AppError::Invalid(format!("This is no valid pattern: {reason}"))
        })
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// What is found in each line. An empty match is none.
fn matches(text: &str, pattern: &Regex) -> Vec<Match> {
    let mut found = Vec::new();
    for (number, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        for it in pattern.find_iter(line).filter(|it| !it.is_empty()) {
            let (before, after) = (&line[..it.start()], &line[it.end()..]);
            let start = before.char_indices().rev().nth(AROUND.0).map_or(0, |(at, letter)| at + letter.len_utf8());
            found.push(Match {
                line: number + 1,
                at: units(before),
                length: units(it.as_str()),
                before: before[start..].trim_start().to_owned(),
                found: it.as_str().chars().take(AROUND.1).collect(),
                after: after.chars().take(AROUND.1).collect(),
            });
        }
    }
    found
}

fn search(folder: &Path, query: &Query) -> AppResult<Found> {
    if query.text.is_empty() {
        return Ok(Found::default());
    }
    let pattern = query.pattern()?;
    let paths = changes::files(folder)?.paths;
    let (next, count) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let look = || {
        let mut found = Vec::new();
        while let Some((at, path)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|at| Some((at, paths.get(at)?))) {
            if count.load(Ordering::Relaxed) > MAX_MATCHES {
                break;
            }
            let full = folder.join(path);
            // A link is none of the files, and what it leads to can be anywhere.
            let fits = full.symlink_metadata().is_ok_and(|about| about.is_file() && about.len() <= MAX_TEXT);
            let text = fits.then(|| fs::read(&full).ok()).flatten().filter(|bytes| !bytes.contains(&0));
            let Some(text) = text else { continue };
            let matches = matches(&String::from_utf8_lossy(&text), &pattern);
            if !matches.is_empty() {
                count.fetch_add(matches.len(), Ordering::Relaxed);
                found.push((at, FoundFile { path: path.clone(), matches }));
            }
        }
        found
    };
    let workers = thread::available_parallelism().map_or(2, |count| count.get().min(6));
    let mut found: Vec<_> = thread::scope(|scope| {
        let working: Vec<_> = (0..workers).map(|_| scope.spawn(look)).collect();
        working.into_iter().flat_map(|worker| worker.join().unwrap_or_default()).collect()
    });
    found.sort_by_key(|(at, _)| *at);

    let mut result = Found::default();
    for (_, mut file) in found {
        let left = MAX_MATCHES - result.count;
        result.more |= file.matches.len() > left;
        file.matches.truncate(left);
        result.count += file.matches.len();
        if !file.matches.is_empty() {
            result.files.push(file);
        }
    }
    Ok(result)
}

/// `$1` and `$&` as they are written elsewhere. Here `$1st` would be a group of that name.
fn groups(with: &str) -> String {
    let with = with.replace("$&", "${0}");
    Regex::new(r"\$(\d+)").map_or(with.clone(), |group| group.replace_all(&with, "$${${1}}").into_owned())
}

/// Replaces what the query finds in these files. Each is written only if it is as it was read.
fn replace(folder: &Path, query: &Query, with: &str, paths: &[String]) -> AppResult<Replaced> {
    let pattern = query.pattern()?;
    let with = if query.regex { groups(with) } else { with.to_owned() };
    let with = with.as_str();
    let mut done = Replaced::default();
    for path in paths {
        let Ok((Content::Text { text }, Some(version))) = changes::current(folder, path) else {
            done.skipped.push(path.clone());
            continue;
        };
        let mut count = 0;
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<_> = text
            .split('\n')
            .map(|line| {
                let here = pattern.find_iter(line).filter(|it| !it.is_empty()).count();
                count += here;
                match (here, query.regex) {
                    (0, _) => line.into(),
                    (_, true) => pattern.replace_all(line, with),
                    (_, false) => pattern.replace_all(line, NoExpand(with)),
                }
            })
            .collect();
        if count == 0 {
            continue;
        }
        match save::save(folder, path, &lines.join("\n"), Some(&version)) {
            Ok(Some(_)) => {
                done.files += 1;
                done.count += count;
            }
            _ => done.skipped.push(path.clone()),
        }
    }
    Ok(done)
}

#[tauri::command(async)]
pub fn search_code(db: State<'_, Db>, id: String, query: Query) -> AppResult<Found> {
    search(&agents::place(&db, &id)?.1, &query)
}

#[tauri::command(async)]
pub fn replace_code(db: State<'_, Db>, id: String, query: Query, with: String, paths: Vec<String>) -> AppResult<Replaced> {
    replace(&agents::place(&db, &id)?.1, &query, &with, &paths)
}

#[cfg(test)]
mod tests;
