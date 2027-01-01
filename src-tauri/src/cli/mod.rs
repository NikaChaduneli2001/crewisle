//! The command line tools that do the work: Claude Code and Codex. This is the only place that
//! starts one of them for an account. What a session is started with is in `agents/command.rs`.

mod ask;
pub mod trust;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use serde_json::Value;

use crate::{
    database::Database,
    environment::{self, Variables},
    error::{AppError, AppResult},
    process,
    settings::{self, Effort},
};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// The table only takes the two.
    pub fn parse(text: &str) -> Self {
        if text == "codex" { Self::Codex } else { Self::Claude }
    }

    /// The tool, as its maker calls it.
    pub fn tool(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// Who answers in it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
        }
    }

    /// The variable that says which folder, and so which account, the tool uses.
    fn home_variable(self) -> &'static str {
        match self {
            Self::Claude => "CLAUDE_CONFIG_DIR",
            Self::Codex => "CODEX_HOME",
        }
    }

    /// Prepares the folder of a new account. Codex would keep a sign-in in a plain file unless
    /// it is told to use the Keychain, which Claude Code does by itself.
    pub fn prepare(self, home: &Path) -> AppResult<()> {
        match self {
            Self::Claude => Ok(()),
            Self::Codex => Ok(fs::write(home.join("config.toml"), format!("{KEYCHAIN}\n"))?),
        }
    }
}

/// Said again with every command, in case the account's settings are lost.
const KEYCHAIN: &str = "cli_auth_credentials_store = \"keyring\"";

pub struct Cli {
    pub provider: Provider,
    program: PathBuf,
}

/// Who is signed in, as far as the tool says it. It holds no secret.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthStatus {
    pub logged_in: bool,
    pub email: Option<String>,
    pub subscription_type: Option<String>,
}

/// A model that an account can choose in Codex.
#[derive(Debug, PartialEq, Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub hint: String,
    pub efforts: Vec<Effort>,
    /// How hard it thinks if nobody says.
    #[serde(skip)]
    pub effort: Option<Effort>,
    /// The one that Codex suggests in its place.
    #[serde(skip)]
    pub successor: Option<String>,
}

impl Model {
    /// The level itself, or else the next lower one that the model has.
    pub fn nearest(&self, effort: Effort) -> Effort {
        self.efforts.iter().copied().filter(|level| *level <= effort).max().unwrap_or(effort)
    }
}

/// A model of Codex the way it is written for people, such as GPT-6.2 Sol for `gpt-6.2-sol`.
pub fn model_name(id: &str) -> String {
    let Some(rest) = id.strip_prefix("gpt-") else { return id.into() };
    let words = rest.split('-').map(|word| {
        let mut letters = word.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
    });
    format!("GPT-{}", words.collect::<Vec<_>>().join(" "))
}

/// Reads what `codex debug models` prints. The best one, which is also the default, comes first.
fn read_models(printed: &str) -> Option<Vec<Model>> {
    let printed: Value = serde_json::from_str(printed).ok()?;
    let mut models: Vec<_> = printed["models"].as_array()?.iter().filter(|model| model["visibility"] == "list").collect();
    models.sort_by_key(|model| model["priority"].as_i64());
    let read = |model: &&Value| {
        let effort = |value: &Value| value.as_str().and_then(Effort::parse);
        let id = model["slug"].as_str()?;
        Some(Model {
            id: id.into(),
            name: model_name(id),
            hint: model["description"].as_str().unwrap_or_default().into(),
            efforts: model["supported_reasoning_levels"].as_array()?.iter().filter_map(|it| effort(&it["effort"])).collect(),
            effort: effort(&model["default_reasoning_level"]),
            successor: model["upgrade"]["model"].as_str().map(Into::into),
        })
    };
    Some(models.iter().filter_map(read).collect())
}

impl Cli {
    pub fn locate(db: &Database, provider: Provider) -> AppResult<Self> {
        let chosen = settings::load(db)?.tool_path(provider).map(PathBuf::from);
        let program = chosen.or_else(|| environment::find(provider.as_str())).ok_or_else(|| {
            let tool = provider.tool();
            AppError::Invalid(format!("{tool} was not found. Install it, or choose it in Settings."))
        })?;
        Ok(Self { provider, program })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The environment that binds a process to one account. Inherited variables of its maker
    /// go: a single ANTHROPIC_API_KEY would silently replace the account's own sign-in. So do
    /// those that describe a terminal Crewisle itself was started from.
    pub fn variables(&self, home: &Path) -> Variables {
        const FOREIGN: [&str; 4] = ["CREWISLE_", "TERM_PROGRAM", "TMUX", "VSCODE_"];
        let own: &[&str] = match self.provider {
            Provider::Claude => &["ANTHROPIC_", "CLAUDE"],
            Provider::Codex => &["OPENAI_", "CODEX_"],
        };
        let mut variables = environment::variables().clone();
        variables.retain(|name, _| {
            let name = name.to_string_lossy();
            !FOREIGN.iter().chain(own).any(|prefix| name.starts_with(prefix))
        });
        variables.insert("PATH".into(), environment::path_variable());
        variables.insert(self.provider.home_variable().into(), home.into());
        variables
    }

    /// The arguments that every command of the tool starts with.
    pub fn first_arguments(&self) -> &'static [&'static str] {
        match self.provider {
            Provider::Claude => &[],
            Provider::Codex => &["-c", KEYCHAIN],
        }
    }

    fn command(&self, home: &Path, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command.env_clear().envs(self.variables(home)).args(self.first_arguments()).args(arguments);
        command
    }

    pub fn auth_status(&self, home: &Path) -> AppResult<AuthStatus> {
        let failed = |detail: &str| self.failed("sign-in check", detail);
        let arguments: &[&str] = match self.provider {
            Provider::Claude => &["auth", "status", "--json"],
            Provider::Codex => &["login", "status"],
        };
        let finished = process::run(self.command(home, arguments), TIMEOUT).map_err(|problem| failed(&problem))?;
        match self.provider {
            // It exits with 1 when signed out, so the JSON decides and not the exit code.
            Provider::Claude => serde_json::from_str(&finished.stdout).map_err(|_| failed(&finished.stderr)),
            // It says no more than whether someone is signed in.
            Provider::Codex => {
                let said = format!("{}\n{}", finished.stdout, finished.stderr);
                if finished.success || said.contains("Not logged in") {
                    Ok(AuthStatus { logged_in: finished.success, ..Default::default() })
                } else {
                    Err(failed(&said))
                }
            }
        }
    }

    /// Signs out, which also removes the account's entry from the Keychain.
    pub fn sign_out(&self, home: &Path) -> AppResult<()> {
        let arguments: &[&str] = match self.provider {
            Provider::Claude => &["auth", "logout"],
            Provider::Codex => &["logout"],
        };
        match process::run(self.command(home, arguments), TIMEOUT) {
            Ok(finished) if finished.success => Ok(()),
            Ok(finished) => Err(self.failed("sign-out", &finished.stderr)),
            Err(problem) => Err(self.failed("sign-out", &problem)),
        }
    }

    /// The models that an account can choose, which are up to its plan and the version of Codex.
    /// Claude Code has no such list.
    pub fn models(&self, home: &Path) -> AppResult<Vec<Model>> {
        let finished = process::run(self.command(home, &["debug", "models"]), Duration::from_secs(8));
        let finished = finished.map_err(|problem| self.failed("list of models", &problem))?;
        read_models(&finished.stdout).ok_or_else(|| self.failed("list of models", &finished.stderr))
    }

    fn sign_in_arguments(&self) -> &'static [&'static str] {
        match self.provider {
            Provider::Claude => &["auth", "login", "--claudeai"],
            Provider::Codex => &["login"],
        }
    }

    pub fn sign_in(&self, home: &Path) -> Command {
        self.command(home, self.sign_in_arguments())
    }

    /// The same sign-in as a line to paste into a terminal.
    pub fn sign_in_line(&self, home: &Path) -> String {
        let quoted = self.first_arguments().iter().map(|argument| match *argument {
            KEYCHAIN => quote(KEYCHAIN),
            plain => plain.into(),
        });
        let arguments: Vec<_> = quoted.chain(self.sign_in_arguments().iter().map(|it| (*it).into())).collect();
        let (home, program) = (quote(&home.to_string_lossy()), quote(&self.program.to_string_lossy()));
        format!("{}={home} {program} {}", self.provider.home_variable(), arguments.join(" "))
    }

    fn failed(&self, what: &str, detail: &str) -> AppError {
        let detail = detail.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("no reason given");
        AppError::Tool(format!("{}'s {what} failed: {detail}", self.provider.tool()))
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
pub mod tests {
    use std::{ffi::OsStr, os::unix::fs::PermissionsExt};

    use serde_json::json;

    use super::*;

    /// Stand-ins for both tools that keep their sign-in in the account's folder, as the real
    /// ones do per folder. The real ones are checked by hand, since signing in needs a person.
    pub fn stand_in(directory: &Path, db: &Database, provider: Provider) -> Cli {
        let path = directory.join(provider.as_str());
        let login = r#"
    echo 'Opening browser to sign in…'
    [ -f "$home/refuse" ] && { echo 'Login failed: access denied'; exit 1; }
    [ -f "$home/wait" ] && { sleep 30; exit 1; }
    echo "$(basename "$home")@example.com" > "$login""#;
        let script = match provider {
            Provider::Claude => format!(
                r#"#!/bin/sh
home="$CLAUDE_CONFIG_DIR" login="$CLAUDE_CONFIG_DIR/login"
case "$2" in
  status)
    if [ -n "$ANTHROPIC_API_KEY" ]; then echo '{{"loggedIn":true,"email":"leaked"}}'
    elif [ -f "$login" ]; then printf '{{"loggedIn":true,"email":"%s","subscriptionType":"max"}}' "$(cat "$login")"
    else echo '{{"loggedIn":false}}'; exit 1; fi ;;
  logout) rm -f "$login" ;;
  login) {login} ;;
esac
"#
            ),
            Provider::Codex => format!(
                r#"#!/bin/sh
home="$CODEX_HOME" login="$CODEX_HOME/login"
[ "$2" = 'cli_auth_credentials_store = "keyring"' ] || {{ echo "would use a plain file" >&2; exit 3; }}
case "$3$4" in
  loginstatus)
    if [ -n "$OPENAI_API_KEY" ]; then echo 'Logged in using an API key' >&2
    elif [ -f "$login" ]; then echo 'Logged in using ChatGPT' >&2
    else echo 'Not logged in' >&2; exit 1; fi ;;
  logout) rm -f "$login" ;;
  login) {login} ;;
esac
"#
            ),
        };
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let key = format!("{}Path", provider.as_str());
        settings::update(db, json!({ key: path }).as_object().unwrap().clone()).unwrap();
        Cli::locate(db, provider).unwrap()
    }

    fn echo(provider: Provider) -> Cli {
        Cli { provider, program: "/bin/echo".into() }
    }

    #[test]
    fn inherited_credentials_never_reach_an_account() {
        let dir = tempfile::tempdir().unwrap();
        for (provider, key) in [(Provider::Claude, "ANTHROPIC_API_KEY"), (Provider::Codex, "OPENAI_API_KEY")] {
            let cli = stand_in(dir.path(), &Database::in_memory(), provider);
            assert!(environment::variables().contains_key(OsStr::new(key)));
            assert_eq!(cli.auth_status(dir.path()).unwrap(), AuthStatus::default());
        }
    }

    #[test]
    fn unreadable_status_is_an_error_and_not_signed_out() {
        assert!(echo(Provider::Claude).auth_status(Path::new("/tmp")).is_err());
        let broken = Cli { provider: Provider::Codex, program: "/usr/bin/false".into() };
        assert!(broken.auth_status(Path::new("/tmp")).is_err());
    }

    #[test]
    fn models_are_read_in_their_order() {
        // The shape that Codex 0.180.0 prints, without what is not read.
        let printed = json!({ "models": [
            { "slug": "gpt-5.6-terra", "display_name": "GPT-5.6-Terra", "description": "Balanced.", "visibility": "list", "priority": 10,
              "default_reasoning_level": "medium", "upgrade": { "model": "gpt-6-sol", "migration_markdown": "" },
              "supported_reasoning_levels": [{ "effort": "low", "description": "" }, { "effort": "max", "description": "" }] },
            { "slug": "codex-auto-review", "visibility": "hide", "priority": 43, "supported_reasoning_levels": [] },
            { "slug": "gpt-6.3-astra", "description": "Most capable.", "visibility": "list", "priority": 1, "default_reasoning_level": "low",
              "upgrade": null, "supported_reasoning_levels": [{ "effort": "ultra" }, { "effort": "persistent" }] },
        ] });
        let models = read_models(&printed.to_string()).unwrap();
        assert_eq!(models.iter().map(|model| model.name.as_str()).collect::<Vec<_>>(), ["GPT-6.3 Astra", "GPT-5.6 Terra"]);
        assert_eq!((&models[0].efforts[..], models[0].effort), (&[Effort::Ultra][..], Some(Effort::Low)));
        assert_eq!((&models[1].efforts[..], models[1].successor.as_deref()), (&[Effort::Low, Effort::Max][..], Some("gpt-6-sol")));
        assert_eq!([Effort::High, Effort::Ultra].map(|effort| models[1].nearest(effort)), [Effort::Low, Effort::Max]);
        assert_eq!(read_models("Error: unrecognized subcommand"), None);
        assert_eq!(model_name("gpt-5.5"), "GPT-5.5");
        assert_eq!(model_name("codex-auto-review"), "codex-auto-review");
    }

    #[test]
    fn the_terminal_line_survives_an_apostrophe() {
        let cases = [
            (Provider::Claude, "CLAUDE_CONFIG_DIR", "auth login --claudeai"),
            (Provider::Codex, "CODEX_HOME", "-c cli_auth_credentials_store = \"keyring\" login"),
        ];
        for (provider, variable, arguments) in cases {
            let line = echo(provider).sign_in_line(Path::new("/tmp/Nika's data"));
            let mut shell = Command::new("/bin/sh");
            let environment = format!("{} /usr/bin/env", line.split(" '/bin/echo'").next().unwrap());
            shell.args(["-c", &format!("{line}; {environment}")]);
            let echoed = process::run(shell, TIMEOUT).unwrap().stdout;
            assert!(echoed.starts_with(&format!("{arguments}\n")), "{echoed}");
            assert!(echoed.contains(&format!("{variable}=/tmp/Nika's data\n")));
        }
    }
}
