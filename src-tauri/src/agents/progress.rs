//! How far an agent is: the steps of its own plan, and the place in the code where it writes.
//! Nothing is guessed. An agent without a plan has no steps here.

use std::{fs, path::Path};

use serde::Serialize;
use serde_json::Value;

use crate::{changes::MAX_TEXT, hooks::describe};

const MAX_STEPS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    Doing,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    #[serde(skip)]
    id: String,
    text: String,
    state: State,
}

/// Where an agent changes a file, or changed one last.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Writing {
    /// In its folder.
    path: String,
    /// Counted from 1.
    line: usize,
    /// It is at it, and has not gone on to something else.
    now: bool,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Progress {
    pub steps: Vec<Step>,
    pub writing: Option<Writing>,
}

/// Whether this is a tool for an agent's own plan. Those do nothing else.
pub fn is_plan(tool: &str) -> bool {
    matches!(tool, "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet" | "TodoWrite" | "update_plan")
}

fn state(text: &str) -> State {
    match text {
        "in_progress" => State::Doing,
        "completed" => State::Done,
        _ => State::Waiting,
    }
}

impl Progress {
    /// Takes in what such a tool has done. Returns whether that changed something.
    pub fn plan(&mut self, tool: &str, input: &Value, result: &Value) -> bool {
        let before = self.steps.clone();
        let text = |key: &str| input[key].as_str().unwrap_or_default();
        match tool {
            "TaskCreate" => {
                if let Some(id) = result["task"]["id"].as_str().filter(|id| self.steps.iter().all(|step| step.id != *id)) {
                    self.steps.push(Step { id: id.into(), text: describe::short(text("subject")), state: State::Waiting });
                    // Several are made at once, and reported as they come.
                    self.steps.sort_by_key(|step| step.id.parse::<u64>().unwrap_or(u64::MAX));
                }
            }
            "TaskUpdate" if result["success"] != false => {
                if text("status") == "deleted" {
                    self.steps.retain(|step| step.id != text("taskId"));
                } else if let Some(step) = self.steps.iter_mut().find(|step| step.id == text("taskId")) {
                    if !text("status").is_empty() {
                        step.state = state(text("status"));
                    }
                    if !text("subject").is_empty() {
                        step.text = describe::short(text("subject"));
                    }
                }
            }
            "TodoWrite" => self.steps = listed(&input["todos"], "content"),
            "update_plan" => self.steps = listed(&input["plan"], "step"),
            _ => {}
        }
        self.steps.truncate(MAX_STEPS);
        self.steps != before
    }

    /// The person gave it something new to do. A plan that is done with belongs to the last task.
    pub fn begin(&mut self) {
        if self.steps.iter().all(|step| step.state == State::Done) {
            self.steps.clear();
        }
        self.writing = None;
    }

    /// It is about to use a tool, or has used it.
    pub fn touch(&mut self, tool: &str, input: &Value, folder: &Path, done: bool) {
        if describe::edits_files(tool) {
            if let Some((path, line)) = place(tool, input, folder, done) {
                self.writing = Some(Writing { path, line, now: true });
            }
        } else {
            self.rest();
        }
    }

    /// It does something else now.
    pub fn rest(&mut self) {
        if let Some(writing) = &mut self.writing {
            writing.now = false;
        }
    }
}

fn listed(steps: &Value, key: &str) -> Vec<Step> {
    let read = |step: &Value| {
        let text = describe::short(step[key].as_str()?);
        Some(Step { id: String::new(), text, state: state(step["status"].as_str().unwrap_or_default()) })
    };
    steps.as_array().into_iter().flatten().filter_map(read).filter(|step| !step.text.is_empty()).collect()
}

/// The file and line that a call changes: before it is `done` by the text it replaces, and then by
/// the one it put there.
fn place(tool: &str, input: &Value, folder: &Path, done: bool) -> Option<(String, usize)> {
    let named = *describe::files(input).first()?;
    let full = folder.join(named);
    // The tool may name the folder by another way that leads to it.
    let inside = full.strip_prefix(folder).map(Path::to_owned).ok().or_else(|| {
        let parent = full.parent()?.canonicalize().ok()?;
        Some(parent.strip_prefix(folder.canonicalize().ok()?).ok()?.join(full.file_name()?))
    })?;
    let path = inside.to_str()?.to_owned();
    let (skipped, text) = match tool {
        "Edit" => (0, input[if done { "new_string" } else { "old_string" }].as_str()?.to_owned()),
        "apply_patch" => hunk(input["command"].as_str()?, done)?,
        _ => return Some((path, 1)),
    };
    let about = full.metadata().ok()?;
    let present = if about.len() <= MAX_TEXT { fs::read_to_string(&full).ok()? } else { return Some((path, 1)) };
    let at = Some(text.as_str()).filter(|text| !text.trim().is_empty()).and_then(|text| present.find(text));
    let line = at.map_or(1, |at| present[..at].matches('\n').count() + 1 + skipped);
    Some((path, line))
}

/// The first change of a patch as the text that is there before it or after, and how many lines of
/// that are only there to find the place.
fn hunk(patch: &str, done: bool) -> Option<(usize, String)> {
    let mut lines = Vec::new();
    let mut skipped = None;
    for line in patch.lines().skip_while(|line| !line.starts_with("*** ") || line.starts_with("*** Begin")).skip(1) {
        let (Some(sign), text) = (line.chars().next().or(Some(' ')), line.get(1..).unwrap_or_default()) else { continue };
        match sign {
            '*' if line.starts_with("*** Move to") => continue,
            '@' if lines.is_empty() => continue,
            '*' | '@' => break,
            '-' | '+' => {
                skipped.get_or_insert(lines.len());
                if (sign == '+') == done {
                    lines.push(text);
                }
            }
            _ => lines.push(text),
        }
    }
    Some((skipped?, lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn short(progress: &Progress) -> Vec<String> {
        progress.steps.iter().map(|step| format!("{} {:?}", step.text, step.state)).collect()
    }

    #[test]
    fn the_steps_are_those_of_the_agents_own_plan() {
        let mut it = Progress::default();
        let made = |id: &str| json!({ "task": { "id": id } });
        // As Claude Code 2.1.358 reports it.
        assert!(it.plan("TaskCreate", &json!({ "subject": "Write the test" }), &made("2")));
        assert!(it.plan("TaskCreate", &json!({ "subject": "Find the cause" }), &made("1")));
        assert!(it.plan("TaskUpdate", &json!({ "taskId": "1", "status": "in_progress" }), &json!({ "success": true })));
        assert!(!it.plan("TaskUpdate", &json!({ "taskId": "9", "status": "completed" }), &json!({ "success": true })));
        assert!(!it.plan("TaskList", &json!({}), &json!({})));
        assert_eq!(short(&it), ["Find the cause Doing", "Write the test Waiting"]);
        it.begin();
        assert_eq!(it.steps.len(), 2, "what is not done goes on");
        it.plan("TaskUpdate", &json!({ "taskId": "1", "status": "completed" }), &json!({ "success": true }));
        it.plan("TaskUpdate", &json!({ "taskId": "2", "status": "deleted" }), &json!({ "success": true }));
        assert_eq!(short(&it), ["Find the cause Done"]);
        it.begin();
        assert!(it.steps.is_empty());

        // And as Codex 0.151.0 does.
        let plan = json!({ "plan": [{ "step": "First", "status": "completed" }, { "step": "Second", "status": "pending" }] });
        assert!(it.plan("update_plan", &plan, &json!("Plan updated")));
        assert!(!it.plan("update_plan", &plan, &json!("Plan updated")));
        assert_eq!(short(&it), ["First Done", "Second Waiting"]);
    }

    #[test]
    fn where_it_writes_is_found_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Ana's project");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("a.ts");
        fs::write(&file, "one\ntwo\nthree\nfour\nfive\n").unwrap();
        let mut it = Progress::default();
        let mut at = |tool: &str, input: &Value, done: bool| {
            it.touch(tool, input, &folder, done);
            it.writing.clone().map(|it| (it.path, it.line, it.now))
        };
        let there = |line| Some(("a.ts".to_owned(), line, true));

        let edit = json!({ "file_path": file, "old_string": "four", "new_string": "4\n4" });
        assert_eq!(at("Edit", &edit, false), there(4));
        fs::write(&file, "0\none\ntwo\nthree\n4\n4\nfive\n").unwrap();
        assert_eq!(at("Edit", &edit, true), there(5), "someone added a line above");
        let patch = json!({ "command": "*** Begin Patch\n*** Update File: a.ts\n@@\n two\n-three\n+3\n 4\n*** Update File: b.ts\n@@\n-x\n+y\n*** End Patch" });
        assert_eq!(at("apply_patch", &patch, false), there(4));
        fs::write(&file, "one\ntwo\n3\n4\n").unwrap();
        assert_eq!(at("apply_patch", &patch, true), there(3));
        assert_eq!(at("Bash", &json!({ "command": "ls" }), false), Some(("a.ts".into(), 3, false)));
        let new = json!({ "command": "*** Begin Patch\n*** Add File: new.ts\n+x\n*** End Patch" });
        assert_eq!(at("apply_patch", &new, false).unwrap().0, "a.ts", "it is not there yet");
        assert_eq!(at("Write", &json!({ "file_path": folder.join("new.ts"), "content": "x" }), false).unwrap().0, "new.ts");
        assert_eq!(at("Write", &json!({ "file_path": "/elsewhere/x.ts", "content": "x" }), false).unwrap().0, "new.ts");
    }
}
