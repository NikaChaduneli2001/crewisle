use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const ACCOUNTS_CHANGED: &str = "accounts:changed";
pub const PROJECTS_CHANGED: &str = "projects:changed";
pub const SETTINGS_CHANGED: &str = "settings:changed";
pub const AGENTS_CHANGED: &str = "agents:changed";
/// Someone wants to see the agent with this id in the main window.
pub const AGENT_OPENED: &str = "agents:open";
pub const APPROVALS_CHANGED: &str = "approvals:changed";
/// The agents of a team wrote each other or the person, or one was brought in.
pub const TEAM_CHANGED: &str = "team:changed";
pub const MEMORY_CHANGED: &str = "memory:changed";
/// A shell in the folder of an agent has ended.
pub const SHELL_ENDED: &str = "shell:ended";
pub const ACTIVITY_APPENDED: &str = "activity:appended";

/// Tells every open window that something changed. The change itself is already stored, so
/// a failure here only delays what is on screen.
pub fn announce(app: &AppHandle, event: &str, payload: impl Serialize + Clone) {
    if let Err(error) = app.emit(event, payload) {
        eprintln!("Could not announce {event}: {error}");
    }
}
