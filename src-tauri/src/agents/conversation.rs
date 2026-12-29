//! What was said in a conversation, from the record that each tool keeps of it. Crewisle only reads it.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::cli::Provider;

/// A record can be very long, so it is read from its end, in larger and larger parts.
const FIRST: u64 = 1024 * 1024;
const MOST: u64 = 64 * FIRST;
/// How a prompt begins that nobody wrote: Claude Code notes its own commands and news as prompts too.
const NOT_WRITTEN: [&str; 7] = [
    "<command-", "<local-command-", "<bash-", "<task-notification", "<system-reminder", "<environment_context", "[Request interrupted",
];

#[derive(Debug, PartialEq)]
pub struct Said {
    /// Whether it went to the agent. Otherwise the agent said it.
    pub is_prompt: bool,
    pub text: String,
    /// Empty if that is not known.
    pub at: String,
}

/// The last things said in a conversation, oldest first. Nothing if there is no record of it.
pub fn latest(provider: Provider, config_dir: &Path, id: &str, count: usize) -> Option<Vec<Said>> {
    let mut file = File::open(find(provider, config_dir, id)?).ok()?;
    let length = file.metadata().ok()?.len();
    let mut size = FIRST.min(length);
    loop {
        let mut end = Vec::new();
        file.seek(SeekFrom::Start(length - size)).ok()?;
        file.by_ref().take(size).read_to_end(&mut end).ok()?;
        let lines = end.split(|&byte| byte == b'\n').skip(usize::from(size < length)); // The first one is cut.
        let mut said: Vec<_> = lines.filter_map(|line| read(provider, line)).collect();
        // What Codex notes in two ways is still said once.
        said.dedup_by(|b, a| (a.is_prompt, &a.text) == (b.is_prompt, &b.text));
        if said.len() >= count || size == length || size >= MOST {
            return Some(said.split_off(said.len().saturating_sub(count)));
        }
        size = (size * 4).min(length);
    }
}

fn find(provider: Provider, config_dir: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-') {
        return None;
    }
    let inside = |folder: &Path| {
        let mut found: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        found.sort();
        found.into_iter().rev()
    };
    match provider {
        // One folder for each that Claude Code was started in.
        Provider::Claude => {
            inside(&config_dir.join("projects")).map(|folder| folder.join(format!("{id}.jsonl"))).find(|path| path.is_file())
        }
        // By year, month and day, of which the latest is the likeliest.
        Provider::Codex => {
            let end = format!("-{id}.jsonl");
            inside(&config_dir.join("sessions"))
                .flat_map(|year| inside(&year))
                .flat_map(|month| inside(&month))
                .flat_map(|day| inside(&day))
                .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(&end)))
        }
    }
}

fn read(provider: Provider, line: &[u8]) -> Option<Said> {
    let line: Value = serde_json::from_slice(line).ok()?;
    let (is_prompt, text) = match provider {
        Provider::Claude => of_claude(&line)?,
        Provider::Codex => of_codex(&line)?,
    };
    let text = text.trim();
    if text.is_empty() || (is_prompt && NOT_WRITTEN.iter().any(|start| text.starts_with(start))) {
        return None;
    }
    Some(Said { is_prompt, text: text.to_owned(), at: line["timestamp"].as_str().unwrap_or_default().to_owned() })
}

fn of_claude(line: &Value) -> Option<(bool, String)> {
    let is_prompt = match line["type"].as_str()? {
        "user" => true,
        "assistant" => false,
        _ => return None,
    };
    // Its own notes, what its subagents say, and the summary that a long conversation goes on with.
    if ["isMeta", "isSidechain", "isCompactSummary"].iter().any(|key| line[*key] == true) {
        return None;
    }
    Some((is_prompt, words(&line["message"]["content"])))
}

fn of_codex(line: &Value) -> Option<(bool, String)> {
    let said = &line["payload"];
    if line["type"] != "event_msg" {
        return None;
    }
    let item = &said["item"];
    match (said["type"].as_str()?, item["type"].as_str().unwrap_or_default()) {
        ("item_completed", "UserMessage") => Some((true, words(&item["content"]))),
        ("item_completed", "AgentMessage") => Some((false, words(&item["content"]))),
        // Older versions.
        ("user_message", _) => Some((true, words(&said["message"]))),
        ("agent_message", _) => Some((false, words(&said["message"]))),
        _ => None,
    }
}

/// The text of a message, which is one or comes in parts. Calls of tools and their results have none.
fn words(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts.iter().filter(|part| part["type"].as_str().is_some_and(|kind| kind.eq_ignore_ascii_case("text")));
            texts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn write(path: PathBuf, lines: &[Value]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
    }

    fn said(provider: Provider, home: &Path, count: usize) -> Vec<(bool, String)> {
        latest(provider, home, "c-1", count).unwrap().into_iter().map(|said| (said.is_prompt, said.text)).collect()
    }

    #[test]
    fn only_what_was_said_in_claude_code_counts() {
        let home = tempfile::tempdir().unwrap();
        let prompt = |text: Value| json!({ "type": "user", "timestamp": "t", "message": { "content": text } });
        let answer = |parts: Value| json!({ "type": "assistant", "message": { "content": parts } });
        let mut lines = vec![
            prompt(json!("Fix the login")),
            answer(json!([{ "type": "thinking", "thinking": "Hm" }])),
            answer(json!([{ "type": "text", "text": "I look." }, { "type": "tool_use", "name": "Bash" }])),
            prompt(json!([{ "type": "tool_result", "content": "secret output" }])),
            prompt(json!("<command-name>/clear</command-name>")),
            json!({ "type": "user", "isMeta": true, "message": { "content": "Caveat" } }),
            json!({ "type": "assistant", "isSidechain": true, "message": { "content": "A subagent" } }),
            answer(json!([{ "type": "text", "text": "Done." }])),
        ];
        let path = home.path().join("projects/-p/c-1.jsonl");
        write(path.clone(), &lines);
        assert_eq!(said(Provider::Claude, home.path(), 9), [(true, "Fix the login".into()), (false, "I look.".into()), (false, "Done.".into())]);
        assert_eq!(said(Provider::Claude, home.path(), 1), [(false, "Done.".into())]);
        assert_eq!(latest(Provider::Claude, home.path(), "c-1", 9).unwrap()[0].at, "t");
        for unknown in ["c-2", "", "../-p/c-1"] {
            assert_eq!(latest(Provider::Claude, home.path(), unknown, 9), None, "{unknown}");
        }

        // What a tool returned can be longer than what is read at first.
        lines.push(prompt(json!([{ "type": "tool_result", "content": "x".repeat(3 * FIRST as usize) }])));
        write(path, &lines);
        assert_eq!(said(Provider::Claude, home.path(), 2), [(false, "I look.".into()), (false, "Done.".into())]);
    }

    #[test]
    fn codex_notes_it_in_its_own_way() {
        let home = tempfile::tempdir().unwrap();
        let item = |kind: &str, part: &str, text: &str| {
            json!({ "type": "event_msg", "payload": { "type": "item_completed", "item": { "type": kind, "content": [{ "type": part, "text": text }] } } })
        };
        write(
            home.path().join("sessions/2026/12/29/rollout-2026-12-29T10-00-00-c-1.jsonl"),
            &[
                json!({ "type": "response_item", "payload": { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "# AGENTS.md" }] } }),
                item("UserMessage", "text", "Fix the login"),
                item("Reasoning", "text", "Hm"),
                item("AgentMessage", "Text", "Done."),
                json!({ "type": "event_msg", "payload": { "type": "agent_message", "message": "Done." } }),
            ],
        );
        assert_eq!(said(Provider::Codex, home.path(), 9), [(true, "Fix the login".into()), (false, "Done.".into())]);
    }
}
