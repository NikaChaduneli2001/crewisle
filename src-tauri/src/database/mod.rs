use std::{
    fs::{DirBuilder, OpenOptions},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use chrono::{SecondsFormat, Utc};
use rusqlite::Connection;
use rusqlite_migration::{Error as MigrationError, MigrationDefinitionError, Migrations, M};

use crate::error::{AppError, AppResult};

/// Applied in order and never edited once released: a schema change is a new step.
const STEPS: &[M<'static>] = &[
    M::up(include_str!("../../migrations/0001_initial.sql")),
    M::up(include_str!("../../migrations/0002_agent_activity.sql")),
    M::up(include_str!("../../migrations/0003_memory.sql")),
    M::up(include_str!("../../migrations/0004_models_and_limits.sql")),
    M::up(include_str!("../../migrations/0005_effort_and_versions.sql")),
    M::up(include_str!("../../migrations/0006_codex.sql")),
    M::up(include_str!("../../migrations/0007_teams.sql")),
    M::up(include_str!("../../migrations/0008_tasks_without_a_project.sql")),
    M::up(include_str!("../../migrations/0009_teams_of_conversations.sql")),
];
const MIGRATIONS: Migrations<'static> = Migrations::from_slice(STEPS);

/// How the database is shared between commands, hooks and agent threads.
pub type Db = Arc<Database>;

/// The one connection to the database. Rust is the only writer, so a mutex is enough.
pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    /// Opens the database. What it has to create is readable by the owner only; SQLite
    /// gives its journal files the mode of the database file, so that comes first.
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
        }
        OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
        Self::prepare(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(mut connection: Connection) -> AppResult<Self> {
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        // What is deleted is overwritten, so that a forgotten memory is really gone.
        connection.pragma_update(None, "secure_delete", "ON")?;
        MIGRATIONS.to_latest(&mut connection).map_err(|error| match error {
            MigrationError::MigrationDefinition(MigrationDefinitionError::DatabaseTooFarAhead) => {
                AppError::Invalid("A newer version of Crewisle has used it. Open that version instead.".into())
            }
            error => error.into(),
        })?;
        Ok(Self { connection: Mutex::new(connection) })
    }

    pub fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        // A failure elsewhere while it was held has rolled its transaction back.
        Ok(self.connection.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Moves everything out of SQLite's journal into the database file, so that the file is
    /// whole by itself while the app is closed.
    pub fn settle(&self) -> AppResult<()> {
        self.lock()?.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    pub fn schema_version(&self) -> AppResult<i64> {
        Ok(self.lock()?.pragma_query_value(None, "user_version", |row| row.get(0))?)
    }
}

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests;
