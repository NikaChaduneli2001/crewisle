//! What makes Claude Code report to Crewisle.

use std::path::Path;

use serde_json::{json, Value};

use super::{ANSWER_TIMEOUT, TOKEN, URL};
use crate::memory;

const REPORTED: [&str; 9] = [
    "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionDenied", "Notification", "Stop",
    "StopFailure", "SessionEnd",
];

/// The `--settings` for one session. Hooks add to the person's own and change no file. If
/// Crewisle is gone they fail without blocking, and Claude Code asks in the terminal as usual.
/// The memory that Claude Code would keep for each account is off, because Crewisle's own
/// is for all of them, and its tools change nothing but that. Files that the person attaches
/// are in `attachments`, and reading them needs no further permission.
pub fn settings(url: &str, status_url: &str, config_dir: &Path, attachments: &Path) -> Value {
    let http = |timeout: u32| {
        json!([{ "hooks": [{
            "type": "http",
            "url": url,
            "timeout": timeout,
            "headers": { "Authorization": format!("Bearer ${TOKEN}") },
            "allowedEnvVars": [TOKEN],
        }] }])
    };
    let mut hooks: serde_json::Map<_, _> = REPORTED.iter().map(|event| ((*event).to_owned(), http(5))).collect();
    // The terminal's own prompt stays usable all that time.
    hooks.insert("PermissionRequest".into(), http(ANSWER_TIMEOUT));
    // Claude Code does not send SessionStart to HTTP hooks, so a command passes it on.
    let forward = forward(&format!("\"${URL}\""));
    hooks.insert(
        "SessionStart".into(),
        json!([{ "hooks": [{ "type": "command", "command": forward, "timeout": 5 }] }]),
    );
    let allow = [format!("mcp__{}", memory::tools::SERVER), format!("Read(/{}/**)", attachments.display())];
    json!({
        "hooks": hooks,
        "statusLine": status_line(status_url, config_dir),
        "permissions": { "allow": allow },
        "autoMemoryEnabled": false,
    })
}

/// A command that passes its input on to Crewisle.
fn forward(to: &str) -> String {
    format!(
        "/usr/bin/curl -s -m 3 --noproxy '*' -H \"Authorization: Bearer ${TOKEN}\" \
         -H 'Content-Type: application/json' --data-binary @- {to}"
    )
}

/// What the account's own settings say about one thing.
pub fn own_setting(config_dir: &Path, key: &str) -> Option<Value> {
    let text = std::fs::read_to_string(config_dir.join("settings.json")).ok()?;
    serde_json::from_str::<Value>(&text).ok()?.get(key).cloned()
}

/// Claude Code tells its status line the model in use and the account's limits, and nothing
/// else. This one passes that on and shows nothing. If the account has a status line of its
/// own, that one still shows.
fn status_line(url: &str, config_dir: &Path) -> Value {
    let report = format!("{} >/dev/null 2>&1", forward(&format!("'{url}'")));
    match own_setting(config_dir, "statusLine") {
        Some(mut line) if line["command"].is_string() => {
            let command = line["command"].as_str().unwrap_or_default();
            line["command"] = json!(format!("input=$(cat); printf %s \"$input\" | {report} & printf %s \"$input\" | (\n{command}\n)"));
            line
        }
        _ => json!({ "type": "command", "command": report }),
    }
}

/// The `--mcp-config` that offers the memory tools at `url`.
pub fn tools(url: &str) -> Value {
    json!({ "mcpServers": { memory::tools::SERVER: {
        "type": "http",
        "url": url,
        "headers": { "Authorization": format!("Bearer ${{{TOKEN}}}") },
        "alwaysLoad": true,
    } } })
}

#[cfg(test)]
mod tests {
    use std::{io::Write, process::Stdio};

    use super::*;

    /// Runs the status line with the documented kind of input, as Claude Code does.
    fn shown(config_dir: &Path) -> String {
        let line = status_line("http://127.0.0.1:9/status/s", config_dir);
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", line["command"].as_str().unwrap()]).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child.stdin.take().unwrap().write_all(br#"{"model":{"display_name":"Opus"}}"#).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }

    #[test]
    fn a_status_line_of_the_account_still_shows() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(shown(dir.path()), "");
        let own = json!({ "model": "x", "statusLine": { "type": "command", "padding": 2, "command": "grep -o Opus # mine" } });
        std::fs::write(dir.path().join("settings.json"), own.to_string()).unwrap();
        assert_eq!(shown(dir.path()), "Opus\n");
        assert_eq!(status_line("", dir.path())["padding"], 2);
    }
}
