//! What makes Codex report to Crewisle. Its hooks have the same names and speak the same way as
//! Claude Code's, but they are commands only, and they are passed as single settings.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::{ANSWER_TIMEOUT, TOKEN, URL};
use crate::memory;

/// Each event with the name Codex uses for it where it keeps what is trusted.
const EVENTS: [(&str, &str); 8] = [
    ("SessionStart", "session_start"),
    ("UserPromptSubmit", "user_prompt_submit"),
    ("PreToolUse", "pre_tool_use"),
    ("PostToolUse", "post_tool_use"),
    ("PermissionRequest", "permission_request"),
    ("Stop", "stop"),
    ("SessionEnd", "session_end"),
    ("Interrupt", "interrupt"),
];
/// Shown in the terminal while Crewisle has not answered, which only a request takes.
const WAITS: &str = "Waiting for your answer in Crewisle";

/// The settings of one session, for `-c`. They add to the account's own and change no file.
/// Codex runs a hook only once the person has trusted it, so each of these is vouched for by
/// its hash. That covers none but them: hooks from elsewhere still have to be reviewed. Codex's
/// own memory is off, because Crewisle's is for all accounts and its tools change nothing else.
/// If `guarded`, no tool runs without Crewisle having seen the call.
pub fn settings(memory_url: &str, guarded: bool) -> Vec<String> {
    let mut trusted = Vec::new();
    let mut settings: Vec<_> = EVENTS
        .iter()
        .map(|(event, key)| {
            let hook = Hook::on(event, guarded);
            trusted.push(format!("\"/<session-flags>/config.toml:{key}:0:0\"={{trusted_hash=\"{}\"}}", hook.hash(key)));
            format!("hooks.{event}=[{{hooks=[{}]}}]", hook.setting())
        })
        .collect();
    settings.push(format!("hooks.state={{{}}}", trusted.join(",")));

    let server = format!("mcp_servers.{}", memory::tools::SERVER);
    settings.push(format!("{server}.url={}", quote(memory_url)));
    settings.push(format!("{server}.bearer_token_env_var={}", quote(TOKEN)));
    settings.push(format!("{server}.default_tools_approval_mode=\"approve\""));
    settings.push("features.memories=false".into());
    // It would ask before the first prompt opens. Settings shows how to update.
    settings.push("check_for_update_on_startup=false".into());
    settings
}

struct Hook {
    command: String,
    timeout: u32,
    status: Option<&'static str>,
}

impl Hook {
    fn on(event: &str, guarded: bool) -> Self {
        let send = |seconds: u32| {
            format!(
                "/usr/bin/curl -s -f -m {seconds} --noproxy \"*\" -H \"Authorization: Bearer ${TOKEN}\" \
                 -H \"Content-Type: application/json\" --data-binary @- \"${URL}\""
            )
        };
        // The person's own shell runs it, whichever that is.
        let run = |script: String| format!("/bin/sh -c '{script}'");
        match event {
            // Codex would go on if this failed, so that has to mean no.
            "PreToolUse" if guarded => Self {
                command: run(format!(
                    "{} || {{ echo \"Crewisle could not be asked, so this was not done.\" >&2; exit 2; }}",
                    send(ANSWER_TIMEOUT)
                )),
                timeout: ANSWER_TIMEOUT + 60,
                status: Some(WAITS),
            },
            // If this fails, Codex asks in the terminal.
            "PermissionRequest" => {
                Self { command: run(send(ANSWER_TIMEOUT)), timeout: ANSWER_TIMEOUT + 60, status: Some(WAITS) }
            }
            // Codex is about to go on or to end, and waits no longer.
            "SessionEnd" | "Interrupt" => Self { command: run(send(1)), timeout: 2, status: None },
            _ => Self { command: run(send(4)), timeout: 5, status: None },
        }
    }

    fn setting(&self) -> String {
        let status = self.status.map(|text| format!(",statusMessage={}", quote(text))).unwrap_or_default();
        format!("{{type=\"command\",command={},timeout={}{status}}}", quote(&self.command), self.timeout)
    }

    /// As Codex computes it, over the hook as JSON with its keys in order.
    fn hash(&self, key: &str) -> String {
        let mut hook = json!({ "async": false, "command": self.command });
        if let Some(status) = self.status {
            hook["statusMessage"] = json!(status);
        }
        hook["timeout"] = json!(self.timeout);
        hook["type"] = json!("command");
        let text = json!({ "event_name": key, "hooks": [hook] }).to_string();
        let digest: String = Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect();
        format!("sha256:{digest}")
    }
}

/// A TOML string. JSON writes them the same way.
fn quote(text: &str) -> String {
    Value::from(text).to_string()
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        process::{Command, Output, Stdio},
    };

    use super::*;

    fn run(event: &str, guarded: bool) -> Output {
        let mut command = Command::new("/bin/zsh");
        // Nothing listens on this port.
        command.args(["-c", &Hook::on(event, guarded).command]).env(URL, "http://127.0.0.1:9/hooks/s").env(TOKEN, "t");
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(b"{}");
        child.wait_with_output().unwrap()
    }

    #[test]
    fn a_guarded_agent_does_nothing_without_crewisle() {
        let output = run("PreToolUse", true);
        assert_eq!(output.status.code(), Some(2), "which is how a hook says no");
        assert!(String::from_utf8(output.stderr).unwrap().starts_with("Crewisle could not be asked"));
        // Any other code leaves it to Codex, which then asks in the terminal.
        assert_eq!(run("PermissionRequest", true).status.code(), Some(7));
        assert_eq!(run("PreToolUse", false).status.code(), Some(7));
    }

    /// That Codex computes the same is what `codex_tests.rs` shows: it would ask otherwise.
    #[test]
    fn each_hook_is_vouched_for() {
        let settings = settings("http://127.0.0.1:1/memory/s", true);
        let trusted = settings.iter().find(|it| it.starts_with("hooks.state=")).unwrap();
        for (event, key) in EVENTS {
            assert!(settings.iter().any(|it| it.starts_with(&format!("hooks.{event}="))));
            assert!(trusted.contains(&Hook::on(event, true).hash(key)));
        }
    }
}
