//! One question to a model, answered without an agent: no tools, no memory and nothing kept.

use std::{fs, path::Path, time::Duration};

use super::{Cli, Provider};
use crate::{
    agents::own_setting,
    error::AppResult,
    process::{self, Finished},
};

const ANSWER_LIMIT: Duration = Duration::from_secs(90);

impl Cli {
    /// What the account's smallest model says to `text`, as `task` tells it to. It runs in `place`,
    /// an empty folder, so that nothing but these two reaches it.
    pub fn ask(&self, home: &Path, place: &Path, task: &str, text: &str) -> AppResult<String> {
        fs::create_dir_all(place)?;
        let (arguments, input) = match self.provider {
            Provider::Claude => (claude(task), text.to_owned()),
            Provider::Codex => (self.codex(home), format!("{task}\n\n{text}")),
        };
        let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
        let mut command = self.command(home, &arguments);
        command.current_dir(place);
        let finished = process::run_with(command, Some(input.into_bytes()), ANSWER_LIMIT);
        let Finished { success, stdout, stderr } = finished.map_err(|problem| self.failed("answer", &problem))?;
        let answer = stdout.trim();
        match success && !answer.is_empty() {
            true => Ok(answer.to_owned()),
            // Claude Code says what is wrong where the answer would be.
            false if !answer.is_empty() => Err(self.failed("answer", answer)),
            false => Err(self.failed("answer", &stderr)),
        }
    }

    fn codex(&self, home: &Path) -> Vec<String> {
        let mut arguments = vec!["exec", "--ephemeral", "--skip-git-repo-check", "--ignore-rules", "--color", "never", "-s", "read-only"];
        // Its tools would only take time to start. But it may also say who answers.
        if own_setting(home, "model_provider").is_none() {
            arguments.push("--ignore-user-config");
        }
        arguments.extend(["-c", "model_reasoning_effort=\"low\""]);
        let mut arguments: Vec<_> = arguments.into_iter().map(str::to_owned).collect();
        let is_small = |hint: &str| ["affordable", "cost-efficient"].iter().any(|word| hint.contains(word));
        if let Some(model) = self.models(home).unwrap_or_default().into_iter().find(|model| is_small(&model.hint)) {
            arguments.extend(["--model".into(), model.id]);
        }
        arguments.push("-".into());
        arguments
    }
}

fn claude(task: &str) -> Vec<String> {
    let arguments = [
        "--print", "--model", "haiku", "--tools", "", "--safe-mode", "--strict-mcp-config", "--no-session-persistence",
        "--output-format", "text", "--system-prompt", task,
    ];
    arguments.map(str::to_owned).to_vec()
}
