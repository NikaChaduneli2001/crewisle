use std::path::Path;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, State};

use crate::{
    database::{now, Database, Db},
    cli::Provider,
    environment,
    error::{AppError, AppResult},
    events::{announce, SETTINGS_CHANGED},
    memory::Layer,
    validate,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPage {
    #[default]
    #[serde(alias = "dashboard")] // Its page until the agents became the first one.
    Agents,
    LastOpened,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    #[default]
    Shared,
    Worktree,
}

/// When the panel at the top of the display is there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Island {
    /// While the main window is minimized, hidden or closed.
    Minimized,
    #[default]
    Always,
    Never,
}

/// When an agent has to ask before it acts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permissions {
    /// Only before something that can't be undone. The tool judges the rest by itself.
    #[default]
    Destructive,
    /// Before every change and command.
    Ask,
    /// Whatever is set in the account's own settings of Claude Code or Codex.
    Account,
}

/// How hard an agent thinks, from the quickest to the deepest. Models that lack a level use the
/// next lower one they have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    /// Only Codex has it.
    Ultra,
}

/// Every preference with its default. Each field is stored as one row, so a value that no
/// longer parses costs only that field its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Settings {
    pub start_page: StartPage,
    pub default_execution_mode: ExecutionMode,
    pub permissions: Permissions,
    pub island: Island,
    /// Whether an agent may bring in others for parts of its task.
    pub helpers: bool,
    /// The model of those it brings in. Without one it is the same as its own.
    pub helper_model: Option<String>,
    pub helper_codex_model: Option<String>,
    /// The same for a designer or a security audit on Claude, whose work shows more of what the model can do.
    pub demanding_helper_model: Option<String>,
    /// How much of an account's current limit, in percent, a task may use before the person is
    /// asked whether anyone else may be brought in. Without a number nobody asks.
    pub team_budget: Option<u32>,
    /// Whether agents add to the memory at all, and below what they may add. What is
    /// remembered already is given to them in any case.
    pub learn: bool,
    pub learn_about_you: bool,
    pub learn_about_projects: bool,
    pub learn_from_work: bool,
    /// The model of new Claude agents. Without one it is up to the account.
    pub default_model: Option<String>,
    /// The same for how hard they think.
    pub default_effort: Option<Effort>,
    /// Both for new Codex agents.
    pub default_codex_model: Option<String>,
    pub default_codex_effort: Option<Effort>,
    /// What to tell with a notification while another app is in front.
    pub notify_needs_you: bool,
    pub notify_done: bool,
    pub notify_failed: bool,
    /// After how many days the activity feed forgets. Without a number it never does.
    pub keep_activity_days: Option<u32>,
    /// Override the detected executables.
    pub claude_path: Option<String>,
    pub codex_path: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_page: StartPage::default(),
            default_execution_mode: ExecutionMode::default(),
            permissions: Permissions::default(),
            island: Island::default(),
            helpers: true,
            helper_model: Some("sonnet".into()),
            helper_codex_model: None,
            demanding_helper_model: None,
            team_budget: Some(15),
            learn: true,
            learn_about_you: true,
            learn_about_projects: true,
            learn_from_work: true,
            default_model: None,
            default_effort: None,
            default_codex_model: None,
            default_codex_effort: None,
            notify_needs_you: true,
            notify_done: true,
            notify_failed: true,
            keep_activity_days: Some(90),
            claude_path: None,
            codex_path: None,
        }
    }
}

impl ExecutionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Worktree => "worktree",
        }
    }
}

impl Effort {
    const ALL: [Self; 6] = [Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max, Self::Ultra];

    /// As both tools take it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.as_str() == text)
    }
}

impl Settings {
    pub fn learns(&self, layer: Layer) -> bool {
        self.learn
            && match layer {
                Layer::Global => self.learn_about_you,
                Layer::Project => self.learn_about_projects,
                Layer::Agent | Layer::Session => self.learn_from_work,
            }
    }

    pub fn tool_path(&self, provider: Provider) -> Option<&str> {
        match provider {
            Provider::Claude => self.claude_path.as_deref(),
            Provider::Codex => self.codex_path.as_deref(),
        }
    }

    pub fn helper_model(&self, provider: Provider, is_demanding: bool) -> Option<&str> {
        match provider {
            Provider::Claude if is_demanding => self.demanding_helper_model.as_deref(),
            Provider::Claude => self.helper_model.as_deref(),
            Provider::Codex => self.helper_codex_model.as_deref(),
        }
    }

    fn with(&self, key: &str, value: Value) -> serde_json::Result<Self> {
        let mut fields = serde_json::to_value(self)?;
        fields[key] = value;
        serde_json::from_value(fields)
    }

    fn validate(&self) -> AppResult<()> {
        validate::model(self.default_model.as_deref())?;
        validate::model(self.default_codex_model.as_deref())?;
        validate::model(self.helper_model.as_deref())?;
        validate::model(self.helper_codex_model.as_deref())?;
        validate::model(self.demanding_helper_model.as_deref())?;
        validate::effort(Provider::Claude, self.default_effort)?;
        if self.keep_activity_days == Some(0) {
            return Err(AppError::Invalid("Activity is kept for at least a day".into()));
        }
        if self.team_budget.is_some_and(|percent| !(1..=100).contains(&percent)) {
            return Err(AppError::Invalid("A task can use 1 to 100% of a limit".into()));
        }
        let mut paths = [&self.claude_path, &self.codex_path].into_iter().flatten();
        match paths.find(|path| !environment::is_executable(Path::new(path))) {
            Some(path) => Err(AppError::Invalid(format!("{path} is not an executable file"))),
            None => Ok(()),
        }
    }
}

pub fn load(db: &Database) -> AppResult<Settings> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT key, value FROM application_settings")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;

    let mut settings = Settings::default();
    for row in rows {
        let (key, raw) = row?;
        match serde_json::from_str(&raw).and_then(|value| settings.with(&key, value)) {
            Ok(next) => settings = next,
            Err(error) => eprintln!("Ignoring stored setting {key}: {error}"),
        }
    }
    Ok(settings)
}

/// Applies a partial update: all of it, or nothing if any value is invalid.
pub fn update(db: &Database, patch: Map<String, Value>) -> AppResult<Settings> {
    let mut settings = load(db)?;
    for (key, value) in &patch {
        settings = settings.with(key, value.clone())?;
    }
    settings.validate()?;

    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    for (key, value) in &patch {
        transaction.execute(
            "INSERT INTO application_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value.to_string(), now()],
        )?;
    }
    transaction.commit()?;
    Ok(settings)
}

#[tauri::command(async)]
pub fn get_settings(db: State<'_, Db>) -> AppResult<Settings> {
    load(&db)
}

#[tauri::command(async)]
pub fn update_settings(app: AppHandle, db: State<'_, Db>, patch: Map<String, Value>) -> AppResult<Settings> {
    let settings = update(&db, patch)?;
    announce(&app, SETTINGS_CHANGED, &settings);
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn patch(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn agents_work_in_the_project_and_ask_little_by_default() {
        let settings = load(&Database::in_memory()).unwrap();
        assert_eq!(
            serde_json::to_value(settings).unwrap(),
            json!({
                "startPage": "agents", "defaultExecutionMode": "shared", "permissions": "destructive", "island": "always",
                "helpers": true, "helperModel": "sonnet", "helperCodexModel": null, "demandingHelperModel": null, "teamBudget": 15,
                "learn": true, "learnAboutYou": true, "learnAboutProjects": true, "learnFromWork": true,
                "defaultModel": null, "defaultEffort": null, "defaultCodexModel": null, "defaultCodexEffort": null,
                "notifyNeedsYou": true, "notifyDone": true, "notifyFailed": true,
                "keepActivityDays": 90, "claudePath": null, "codexPath": null
            })
        );
    }

    #[test]
    fn updates_survive_a_reopen_and_leave_other_fields_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crewisle.db");
        update(&Database::open(&path).unwrap(), patch(json!({ "startPage": "last_opened" }))).unwrap();
        update(&Database::open(&path).unwrap(), patch(json!({ "claudePath": "/bin/sh" }))).unwrap();

        let settings = load(&Database::open(&path).unwrap()).unwrap();
        assert_eq!(settings.start_page, StartPage::LastOpened);
        assert_eq!(settings.claude_path.as_deref(), Some("/bin/sh"));
        assert_eq!(settings.default_execution_mode, ExecutionMode::Shared);
    }

    #[test]
    fn an_invalid_patch_changes_nothing() {
        let db = Database::in_memory();
        for bad in [
            json!({ "startPage": "last_opened", "defaultExecutionMode": "yolo" }),
            json!({ "startPage": "last_opened", "unknown": 1 }),
            json!({ "startPage": "last_opened", "keepActivityDays": 0 }),
            json!({ "startPage": "last_opened", "teamBudget": 0 }),
            json!({ "startPage": "last_opened", "helperModel": "--print" }),
            json!({ "startPage": "last_opened", "defaultEffort": "ultracode" }),
            json!({ "startPage": "last_opened", "defaultEffort": "ultra" }),
            json!({ "startPage": "last_opened", "codexPath": "/nope/codex" }),
            json!({ "startPage": "last_opened", "claudePath": "/nope/claude" }),
        ] {
            assert!(update(&db, patch(bad)).is_err());
            assert_eq!(load(&db).unwrap(), Settings::default());
        }
    }

    #[test]
    fn an_unreadable_stored_value_falls_back_alone() {
        let db = Database::in_memory();
        update(&db, patch(json!({ "startPage": "last_opened" }))).unwrap();
        db.lock()
            .unwrap()
            .execute("INSERT INTO application_settings VALUES ('defaultExecutionMode', '\"gone\"', '')", [])
            .unwrap();
        let settings = load(&db).unwrap();
        assert_eq!(settings.start_page, StartPage::LastOpened);
        assert_eq!(settings.default_execution_mode, ExecutionMode::Shared);
    }

    #[test]
    fn a_start_page_from_before_is_still_understood() {
        let db = Database::in_memory();
        db.lock()
            .unwrap()
            .execute("INSERT INTO application_settings VALUES ('startPage', '\"dashboard\"', '')", [])
            .unwrap();
        assert_eq!(serde_json::to_value(load(&db).unwrap()).unwrap()["startPage"], "agents");
    }
}
