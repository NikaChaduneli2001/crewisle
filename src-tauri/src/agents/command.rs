//! What a session is started with, for each of the two tools.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use portable_pty::CommandBuilder;
use serde_json::json;
use uuid::Uuid;

use super::{attachments, store::Agent};
use crate::{
    cli::{Cli, Provider},
    environment::Variables,
    hooks,
    process,
    settings::{Effort, Permissions},
};

pub struct Task<'a> {
    pub instruction: &'a str,
    pub files: &'a [PathBuf],
}

/// Everything one session needs to know.
pub struct Launch<'a> {
    pub cli: &'a Cli,
    pub agent: &'a Agent,
    pub folder: &'a Path,
    pub attachments: &'a Path,
    /// The conversation to go on with.
    pub conversation: Option<&'a str>,
    pub permissions: Permissions,
    pub task: Option<Task<'a>>,
    /// Where Crewisle listens, and as whom and with which token the session reports there.
    pub server: &'a str,
    pub session_id: &'a str,
    pub token: &'a str,
}

impl Launch<'_> {
    pub fn command(&self) -> CommandBuilder {
        let mut command = CommandBuilder::new(self.cli.program());
        command.cwd(self.folder);
        match self.cli.provider {
            Provider::Claude => self.claude(&mut command),
            Provider::Codex => self.codex(&mut command),
        }
        command.env_clear();
        for (name, value) in self.variables() {
            command.env(name, value);
        }
        command
    }

    fn url(&self, route: &str) -> String {
        format!("{}/{route}/{}", self.server, self.session_id)
    }

    fn claude(&self, command: &mut CommandBuilder) {
        let agent = self.agent;
        let settings = hooks::claude::settings(&self.url("hooks"), &self.url("status"), &agent.config_dir, self.attachments);
        command.args(["--name", &agent.name, "--settings", &settings.to_string()]);
        command.args(["--mcp-config", &hooks::claude::tools(&self.url("memory")).to_string()]);
        match self.conversation {
            Some(id) => command.args(["--resume", id]),
            None => command.args(["--session-id", &Uuid::new_v4().to_string()]),
        }
        if let Some(model) = self.claude_model() {
            command.args(["--model", &model]);
        }
        if let Some(effort) = agent.effort {
            command.args(["--effort", effort.as_str()]);
        }
        if agent.lead_id.is_some() {
            // Its terminal is not where the person looks. It asks them through Crewisle instead.
            command.args(["--disallowedTools", "AskUserQuestion"]);
        }
        match self.permissions {
            Permissions::Destructive => command.args(["--permission-mode", "auto"]),
            Permissions::Ask => command.args(["--permission-mode", "manual"]),
            Permissions::Account => {}
        }
        if let Some(task) = &self.task {
            command.args(["--", &attachments::instruction(task.instruction, task.files)]);
        }
    }

    /// A resumed conversation would keep the model it ran on, so going back from a chosen one
    /// to the account's default has to be said.
    fn claude_model(&self) -> Option<String> {
        let goes_back = self.conversation.is_some() && self.agent.conversation_model.is_some();
        self.agent.model.clone().or_else(|| {
            let default = || hooks::claude::own_setting(&self.agent.config_dir, "model")?.as_str().map(String::from);
            goes_back.then(|| default().unwrap_or_else(|| "default".into()))
        })
    }

    fn codex(&self, command: &mut CommandBuilder) {
        if self.conversation.is_some() {
            command.arg("resume");
        }
        command.args(self.cli.first_arguments());
        if runs_through_daemon(self.cli) {
            command.arg("--no-daemon");
        }
        for setting in hooks::codex::settings(&self.url("memory"), self.permissions == Permissions::Destructive) {
            command.args(["-c", &setting]);
        }
        if self.agent.own_folder.is_some() {
            // Crewisle made it, so there is nothing in it to be asked about.
            let folder = json!(self.folder.to_string_lossy());
            command.args(["-c", &format!("projects={{{folder}={{trust_level=\"trusted\"}}}}")]);
        }
        let (model, effort, notices) = self.codex_model();
        if let Some(model) = &model {
            command.args(["--model", model]);
        }
        if let Some(effort) = effort {
            command.args(["-c", &format!("model_reasoning_effort=\"{}\"", effort.as_str())]);
        }
        if let Some(notices) = notices {
            command.args(["-c", &notices]);
        }
        // The sandbox holds what an agent does to its folder. To get out of it, it asks: Codex's
        // own reviewer in the first case, and the person in the second.
        match self.permissions {
            Permissions::Destructive => {
                command.args(["-a", "on-request", "-s", "workspace-write", "-c", "approvals_reviewer=\"auto_review\""]);
            }
            Permissions::Ask => {
                command.args(["-a", "on-request", "-s", "read-only", "-c", "approvals_reviewer=\"user\""]);
            }
            Permissions::Account => {}
        }
        let files = self.task.as_ref().map_or(&[][..], |task| task.files);
        for picture in files.iter().filter(|file| attachments::is_picture(file)) {
            command.args([OsStr::new("--image"), picture.as_os_str()]);
        }
        command.arg("--");
        command.args(self.conversation);
        if let Some(task) = &self.task {
            command.arg(attachments::instruction(task.instruction, &attachments::without_pictures(task.files)));
        }
    }

    /// The model and effort to start with. A resumed conversation would keep the ones it ran on,
    /// so there the account's defaults have to be said too. The last one keeps Codex from
    /// asking whether an older model is really wanted: it was chosen here.
    fn codex_model(&self) -> (Option<String>, Option<Effort>, Option<String>) {
        let (agent, resumes) = (self.agent, self.conversation.is_some());
        if agent.model.is_none() && agent.effort.is_none() && !resumes {
            return (None, None, None);
        }
        let models = self.cli.models(&agent.config_dir).unwrap_or_default();
        let own = |key| own_setting(&agent.config_dir, key);
        let model = agent.model.clone().or_else(|| own("model")).or_else(|| Some(models.first()?.id.clone()));
        let known = models.iter().find(|it| Some(&it.id) == model.as_ref());
        let usual = || own("model_reasoning_effort").as_deref().and_then(Effort::parse).or_else(|| known?.effort);
        let chosen = agent.effort.map(|effort| known.map_or(effort, |model| model.nearest(effort)));
        let effort = chosen.or_else(|| usual().filter(|_| resumes));
        let replaced = models.iter().filter_map(|it| Some(format!("{}={}", json!(it.id), json!(it.successor.as_ref()?))));
        let notices = format!("notice.model_migrations={{{}}}", replaced.collect::<Vec<_>>().join(","));
        (model.filter(|_| resumes || agent.model.is_some()), effort, Some(notices))
    }

    fn variables(&self) -> Variables {
        let mut variables = self.cli.variables(&self.agent.config_dir);
        variables.insert("TERM".into(), "xterm-256color".into());
        variables.insert("COLORTERM".into(), "truecolor".into());
        // On a screen of its own Claude Code draws each step of scrolling itself, which is slow
        // from here. Without it the conversation is in our terminal, which scrolls at once.
        variables.insert("CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN".into(), "1".into());
        // Its newer models are not offered a plan any more. The steps of an agent are those of its
        // plan, so it is asked to go on offering it.
        variables.insert("CLAUDE_CODE_ENABLE_TODO_TOOLS".into(), "1".into());
        if !["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|name| variables.contains_key(OsStr::new(name))) {
            variables.insert("LANG".into(), "en_US.UTF-8".into());
        }
        for name in ["NO_PROXY", "no_proxy"] {
            let direct = variables.entry(name.into()).or_default();
            if !direct.is_empty() {
                direct.push(",");
            }
            direct.push("127.0.0.1");
        }
        variables.insert(hooks::TOKEN.into(), self.token.into());
        variables.insert(hooks::URL.into(), self.url("hooks").into());
        variables
    }
}

/// What the account's own settings of Codex say about one thing, outside of any table.
pub fn own_setting(home: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(home.join("config.toml")).ok()?;
    let mut lines = text.lines().take_while(|line| !line.trim_start().starts_with('['));
    let value = lines.find_map(|line| line.split_once('=').filter(|(name, _)| name.trim() == key))?.1.trim();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    Some(value[1..].split(quote).next()?.into())
}

/// Newer versions of Codex can share one background process between sessions. An agent has to
/// be a process of its own, with its own environment, that ends when it is stopped.
fn runs_through_daemon(cli: &Cli) -> bool {
    let mut help = Command::new(cli.program());
    help.arg("--help").env("PATH", crate::environment::path_variable());
    process::run(help, Duration::from_secs(10)).is_ok_and(|it| it.stdout.contains("--no-daemon"))
}

#[cfg(test)]
mod tests {
    use super::own_setting;

    #[test]
    fn an_accounts_own_settings_are_read() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(own_setting(dir.path(), "model"), None);
        let config = "cli_auth_credentials_store = \"keyring\"\nmodel_provider = \"x\"\nmodel = \"gpt-6-sol\" # mine\n[a]\nother = \"y\"\n";
        std::fs::write(dir.path().join("config.toml"), config).unwrap();
        assert_eq!(own_setting(dir.path(), "model").as_deref(), Some("gpt-6-sol"));
        assert_eq!(own_setting(dir.path(), "other"), None);
    }
}
