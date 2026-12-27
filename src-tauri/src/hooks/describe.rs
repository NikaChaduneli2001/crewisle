//! Turns a tool call into words.

use std::path::Path;

use serde_json::Value;

const SHORT: usize = 140;

/// Tools whose permission request is a question only the terminal can answer.
pub fn is_question(tool: &str) -> bool {
    matches!(tool, "AskUserQuestion" | "ExitPlanMode" | "request_user_input")
}

/// One that doesn't wait: the agent goes on, and the answer is simply the next message.
pub fn is_question_aside(tool: &str) -> bool {
    tool == "request_user_input_async"
}

pub fn edits_files(tool: &str) -> bool {
    matches!(tool, "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "apply_patch")
}

/// The files that such a call would change, as it names them.
pub fn files(input: &Value) -> Vec<&str> {
    let one = input["file_path"].as_str().or(input["notebook_path"].as_str());
    let patch = input["command"].as_str().unwrap_or_default().lines();
    let named = patch.filter_map(|line| {
        let line = line.strip_prefix("*** ")?;
        line.strip_prefix("Move to: ").or_else(|| line.split_once(" File: ").map(|(_, path)| path))
    });
    one.into_iter().chain(named.map(str::trim)).collect()
}

pub struct Request {
    pub title: String,
    pub detail: String,
}

/// What a permission request asks for: a title, and in `detail` exactly what would happen.
pub fn request(tool: &str, input: &Value, cwd: &str) -> Request {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
    let (title, detail) = match tool {
        "Bash" => ("Run a command".into(), text("command")),
        "Write" => (format!("Write {}", file(input, cwd)), text("content")),
        "Edit" => (format!("Edit {}", file(input, cwd)), text("new_string")),
        "apply_patch" => (patch(input, cwd, ["Write", "Delete", "Edit"]), text("command")),
        "Read" => (format!("Read {}", file(input, cwd)), String::new()),
        "WebFetch" => ("Open a web page".into(), text("url")),
        "WebSearch" => ("Search the web".into(), text("query")),
        _ => (name(tool), serde_json::to_string_pretty(input).unwrap_or_default()),
    };
    Request { title, detail }
}

/// One line about a tool call, for the activity feed.
pub fn activity(tool: &str, input: &Value, cwd: &str) -> String {
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let line = match tool {
        "Bash" => format!("Command: {}", text("command")),
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => format!("Edit: {}", file(input, cwd)),
        "apply_patch" => patch(input, cwd, ["Write:", "Delete:", "Edit:"]),
        "Read" => format!("Read: {}", file(input, cwd)),
        "Grep" | "Glob" => format!("Search: {}", text("pattern")),
        "WebFetch" => format!("Web page: {}", text("url")),
        "WebSearch" => format!("Web search: {}", text("query")),
        "Agent" | "Task" => format!("Subagent: {}", text("description")),
        "AskUserQuestion" | "request_user_input" | "request_user_input_async" => format!("Question: {}", question(input)),
        "ExitPlanMode" => "A plan is ready to review".into(),
        _ => name(tool),
    };
    short(&line)
}

/// What to say once the person has answered a tool that only asks them something.
pub fn answer(tool: &str, input: &Value) -> Option<String> {
    match tool {
        "AskUserQuestion" | "request_user_input" => Some(short(&format!("Answered: {}", question(input)))),
        "ExitPlanMode" => Some("The plan was accepted".into()),
        _ => None,
    }
}

fn question(input: &Value) -> &str {
    let first = &input["questions"][0];
    first["question"].as_str().or(first["title"].as_str()).unwrap_or_default()
}

/// Claude Code reports a finished background command the way it reports what a person sent.
/// Returns what such a report says, and nothing for a person's own words.
pub fn notice(prompt: &str) -> Option<&str> {
    let report = prompt.trim_start().strip_prefix("<task-notification>")?;
    let summary = report.split_once("<summary>").and_then(|(_, rest)| rest.split_once("</summary>"));
    Some(summary.map_or("A background task reported back", |(summary, _)| summary.trim()))
}

/// The agents that Claude Code itself still has at work when a turn ends. It goes on by itself once
/// they are done. A command in the background can be a server that never ends, and does not count.
pub fn aside(stop: &Value) -> Option<String> {
    let tasks = stop["background_tasks"].as_array().into_iter().flatten();
    let agents: Vec<_> = tasks.filter(|task| matches!(task["type"].as_str(), Some("subagent" | "workflow"))).collect();
    match agents[..] {
        [] => None,
        [one] => Some(match one["description"].as_str().map(short).filter(|what| !what.is_empty()) {
            Some(what) => format!("its background agent ({what})"),
            None => "its background agent".into(),
        }),
        _ => Some(format!("its {} background agents", agents.len())),
    }
}

/// `text` without what makes words bold, code or a heading, for where it is shown as it is.
pub fn plain(text: &str) -> String {
    let text = text.trim_start();
    let heading = text.trim_start_matches('#');
    let text = if heading.len() < text.len() && heading.starts_with(' ') { heading.trim_start() } else { text };
    text.split('`').enumerate().map(|(at, part)| if at % 2 == 0 { part.replace("**", "") } else { part.to_owned() }).collect()
}

/// The first line of `text`, cut to a length that fits a list.
pub fn short(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    match line.char_indices().nth(SHORT) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line.to_owned(),
    }
}

fn file<'a>(input: &'a Value, cwd: &str) -> &'a str {
    let path = input["file_path"].as_str().or(input["notebook_path"].as_str()).unwrap_or("a file");
    Path::new(path).strip_prefix(cwd).ok().and_then(Path::to_str).unwrap_or(path)
}

/// Codex changes files with one patch that can touch several. Each part names its file.
fn patch(input: &Value, cwd: &str, [add, delete, update]: [&str; 3]) -> String {
    let parts = input["command"].as_str().unwrap_or_default().lines().filter_map(|line| {
        let (verb, path) = line.strip_prefix("*** ")?.split_once(" File: ")?;
        let verb = match verb {
            "Add" => add,
            "Delete" => delete,
            "Update" => update,
            _ => return None,
        };
        Some((verb, Path::new(path).strip_prefix(cwd).ok().and_then(Path::to_str).unwrap_or(path)))
    });
    let parts: Vec<_> = parts.collect();
    match parts.split_first() {
        None => format!("{update} files"),
        Some(((verb, path), [])) => format!("{verb} {path}"),
        Some(((verb, path), more)) => {
            let plural = if more.len() == 1 { "file" } else { "files" };
            format!("{verb} {path} and {} more {plural}", more.len())
        }
    }
}

fn name(tool: &str) -> String {
    match tool.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
        Some((server, tool)) => format!("Use {tool} from {server}"),
        None => format!("Use {tool}"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn requests_show_exactly_what_would_happen() {
        let command = "rm -rf build\n&& echo done";
        let it = request("Bash", &json!({ "command": command, "description": "Tidy up" }), "/p");
        assert_eq!((it.title.as_str(), it.detail.as_str()), ("Run a command", command));
        let it = request("Write", &json!({ "file_path": "/p/src/a.rs", "content": "x" }), "/p");
        assert_eq!((it.title.as_str(), it.detail.as_str()), ("Write src/a.rs", "x"));
        let it = request("mcp__github__create_issue", &json!({ "title": "T" }), "/p");
        assert_eq!(it.title, "Use create_issue from github");
        assert!(it.detail.contains("\"title\": \"T\""));
    }

    #[test]
    fn questions_of_both_tools_are_read() {
        let codex = json!({ "questions": [{ "title": "Which color?", "options": ["Red"] }] });
        assert_eq!(activity("request_user_input_async", &codex, "/p"), "Question: Which color?");
        let claude = json!({ "questions": [{ "question": "Which color?" }] });
        assert_eq!(answer("AskUserQuestion", &claude).unwrap(), "Answered: Which color?");
    }

    #[test]
    fn a_patch_names_its_files() {
        let one = "*** Begin Patch\n*** Update File: /p/src/a.rs\n@@\n-x\n+*** Add File: b\n*** End Patch";
        let it = request("apply_patch", &json!({ "command": one }), "/p");
        assert_eq!((it.title.as_str(), it.detail.as_str()), ("Edit src/a.rs", one));
        let more = "*** Begin Patch\n*** Delete File: old.rs\n*** Add File: new.rs\n+x\n*** End Patch";
        assert_eq!(activity("apply_patch", &json!({ "command": more }), "/p"), "Delete: old.rs and 1 more file");
        assert_eq!(activity("apply_patch", &Value::Null, "/p"), "Edit: files");
        let moved = json!({ "command": "*** Begin Patch\n*** Update File: a.rs\n*** Move to: b.rs\n@@\n*** Add File: c\n" });
        assert_eq!(files(&moved), ["a.rs", "b.rs", "c"]);
        assert_eq!(files(&json!({ "file_path": "/p/a.rs", "content": "*** Add File: x" })), ["/p/a.rs"]);
    }

    #[test]
    fn what_makes_words_bold_code_or_a_heading_is_left_out() {
        assert_eq!(plain("**3 tests** pass, see `src/**/*.ts`"), "3 tests pass, see src/**/*.ts");
        assert_eq!(plain("\n## The `lock` is done\nIt works."), "The lock is done\nIt works.");
        assert_eq!(plain("#12 is fixed"), "#12 is fixed");
    }

    #[test]
    fn a_finished_background_command_is_not_a_persons_words() {
        let report = "<task-notification>\n<status>completed</status>\n<summary>Build completed</summary>";
        assert_eq!(notice(report), Some("Build completed"));
        assert_eq!(notice("<task-notification>"), Some("A background task reported back"));
        assert_eq!(notice("What does <task-notification> mean?"), None);
    }

    #[test]
    fn activity_is_one_short_line() {
        assert_eq!(activity("Read", &json!({ "file_path": "/other/b.rs" }), "/p"), "Read: /other/b.rs");
        assert_eq!(activity("Bash", &json!({ "command": "one\ntwo" }), "/p"), "Command: one");
        let long = activity("Bash", &json!({ "command": "ა".repeat(500) }), "/p");
        assert_eq!(long.chars().count(), SHORT + 1);
        assert_eq!(activity("Unknown", &Value::Null, "/p"), "Use Unknown");
    }
}
