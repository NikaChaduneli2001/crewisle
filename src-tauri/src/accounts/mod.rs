pub mod limits;
mod sign_in;

use std::{
    fs::{self, DirBuilder},
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    thread,
};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

pub use sign_in::SignIns;

use crate::{
    activity,
    cli::{Cli, Model, Provider},
    database::{now, Database, Db},
    error::{AppError, AppResult},
    events::{announce, ACCOUNTS_CHANGED, PROJECTS_CHANGED},
    validate, DataDir,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    id: String,
    name: String,
    provider: Provider,
    config_dir: PathBuf,
    auth_status: String,
    email: Option<String>,
    plan: Option<String>,
    is_default: bool,
    project_count: u32,
    agent_count: u32,
    checked_at: Option<String>,
    limits: Vec<limits::Limit>,
    sign_in: Option<sign_in::SignInState>,
}

const SELECT: &str = "SELECT id, name, config_dir, auth_status, email, plan, is_default,
           (SELECT count(*) FROM project_accounts WHERE account_id = accounts.id),
           (SELECT count(*) FROM agents WHERE account_id = accounts.id AND aside IS NULL),
           checked_at, provider
    FROM accounts";

fn from_row(row: &Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: row.get(0)?,
        name: row.get(1)?,
        config_dir: PathBuf::from(row.get::<_, String>(2)?),
        auth_status: row.get(3)?,
        email: row.get(4)?,
        plan: row.get(5)?,
        is_default: row.get(6)?,
        project_count: row.get(7)?,
        agent_count: row.get(8)?,
        checked_at: row.get(9)?,
        provider: Provider::parse(&row.get::<_, String>(10)?),
        limits: Vec::new(),
        sign_in: None,
    })
}

fn list(db: &Database) -> AppResult<Vec<Account>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare(&format!("{SELECT} ORDER BY created_at, id"))?;
    let accounts = statement.query_map([], from_row)?;
    Ok(accounts.collect::<Result<_, _>>()?)
}

fn get(db: &Database, id: &str) -> AppResult<Account> {
    db.lock()?.query_row(&format!("{SELECT} WHERE id = ?1"), [id], from_row).optional()?.ok_or_else(gone)
}

fn gone() -> AppError {
    AppError::Invalid("This account no longer exists".into())
}

fn changed(rows: usize) -> AppResult<()> {
    if rows == 0 { Err(gone()) } else { Ok(()) }
}

/// Each account gets a folder of its own that is never reused: both tools tie a sign-in to the
/// folder's path, so a second account at the same path could inherit the first one's.
fn create(db: &Database, data_dir: &DataDir, name: &str, provider: Provider) -> AppResult<Account> {
    let name = validate::name(name)?;
    let id = Uuid::new_v4().to_string();
    let config_dir = data_dir.accounts().join(&id);
    DirBuilder::new().recursive(true).mode(0o700).create(&config_dir)?;
    provider.prepare(&config_dir)?;
    db.lock()?.execute(
        "INSERT INTO accounts (id, name, provider, config_dir, auth_status, is_default, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'signed_out', NOT EXISTS (SELECT 1 FROM accounts), ?5, ?5)",
        params![id, name, provider.as_str(), config_dir.to_string_lossy(), now()],
    )?;
    get(db, &id)
}

fn rename(db: &Database, id: &str, name: &str) -> AppResult<()> {
    let name = validate::name(name)?;
    changed(db.lock()?.execute("UPDATE accounts SET name = ?2, updated_at = ?3 WHERE id = ?1", params![id, name, now()])?)
}

fn make_default(connection: &mut Connection, id: &str) -> AppResult<()> {
    let transaction = connection.transaction()?;
    transaction.execute("UPDATE accounts SET is_default = 0 WHERE is_default = 1", [])?;
    changed(transaction.execute("UPDATE accounts SET is_default = 1, updated_at = ?2 WHERE id = ?1", [id, &now()])?)?;
    Ok(transaction.commit()?)
}

/// The tool that an account signs in to.
fn cli(db: &Database, account: &Account) -> AppResult<Cli> {
    Cli::locate(db, account.provider)
}

/// Asks the account's tool who is signed in and stores the answer.
fn check(db: &Database, cli: &Cli, id: &str) -> AppResult<Account> {
    let before = get(db, id)?;
    let result = cli.auth_status(&before.config_dir);
    let (status, email, plan) = match &result {
        // Codex names no plan here. What its agents were told of it still holds.
        Ok(auth) if auth.logged_in && cli.provider == Provider::Codex => ("signed_in", None, before.plan.as_deref()),
        Ok(auth) if auth.logged_in => ("signed_in", auth.email.as_deref(), auth.subscription_type.as_deref()),
        Ok(_) => ("signed_out", None, None),
        Err(_) => ("error", None, None),
    };
    db.lock()?.execute(
        "UPDATE accounts SET auth_status = ?2, email = ?3, plan = ?4, checked_at = ?5 WHERE id = ?1",
        params![id, status, email, plan, now()],
    )?;
    if result.is_ok() && (before.email.as_deref() != email || status == "signed_out") {
        limits::forget(db, id)?;
    }
    result?;
    get(db, id)
}

/// Stores the plan that Codex told an agent, and returns whether that is news.
pub fn set_plan(db: &Database, id: &str, plan: &str) -> AppResult<bool> {
    Ok(db.lock()?.execute("UPDATE accounts SET plan = ?2 WHERE id = ?1 AND plan IS NOT ?2", [id, plan])? > 0)
}

/// Fails unless the account is signed in. The stored answer is trusted when it says so.
pub fn require_sign_in(db: &Database, cli: &Cli, id: &str) -> AppResult<()> {
    let mut account = get(db, id)?;
    if account.auth_status != "signed_in" {
        account = check(db, cli, id)?;
    }
    if account.auth_status == "signed_in" {
        return Ok(());
    }
    Err(AppError::Invalid(format!("Sign in to {} first, under Accounts", account.name)))
}

/// Signs the account out, deletes its folder and forgets it. The record goes last, so a
/// failure on the way leaves something to try again with.
fn remove(db: &Database, data_dir: &DataDir, id: &str) -> AppResult<Account> {
    let account = get(db, id)?;
    if account.agent_count > 0 {
        return Err(AppError::Invalid(format!("{} still has agents. Remove them first.", account.name)));
    }
    if account.config_dir.parent() != Some(data_dir.accounts().as_path()) {
        return Err(AppError::Invalid(format!(
            "{} is not a folder Crewisle made, so it will not be deleted",
            account.config_dir.display()
        )));
    }
    if account.config_dir.exists() {
        cli(db, &account)?.sign_out(&account.config_dir)?;
        delete_folder(&account.config_dir)?;
    }

    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    // Helpers of an earlier conversation can't go on without it.
    transaction.execute("DELETE FROM agents WHERE account_id = ?1 AND aside IS NOT NULL", [id])?;
    transaction.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
    transaction.execute(
        "UPDATE accounts SET is_default = 1
         WHERE NOT EXISTS (SELECT 1 FROM accounts WHERE is_default = 1)
           AND id = (SELECT id FROM accounts ORDER BY created_at, id LIMIT 1)",
        [],
    )?;
    transaction.commit()?;
    Ok(account)
}

fn delete_folder(path: &Path) -> AppResult<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Checks every account once, in the background: sign-ins expire while the app is closed.
pub fn check_all(app: AppHandle) {
    thread::spawn(move || {
        let db = app.state::<Db>();
        let Ok(accounts) = list(&db) else { return };
        for account in accounts {
            if let Err(error) = cli(&db, &account).and_then(|cli| check(&db, &cli, &account.id)) {
                eprintln!("Could not check account {}: {error}", account.id);
            }
            announce(&app, ACCOUNTS_CHANGED, ());
        }
    });
}

#[tauri::command(async)]
pub fn list_accounts(db: State<'_, Db>, sign_ins: State<'_, SignIns>) -> AppResult<Vec<Account>> {
    let mut accounts = list(&db)?;
    let mut limits = limits::all(&db)?;
    for account in &mut accounts {
        account.limits = limits.remove(&account.id).unwrap_or_default();
        account.sign_in = sign_ins.state(&account.id);
    }
    Ok(accounts)
}

/// The models that a Codex account can choose. Without an id, those of the first one.
#[tauri::command(async)]
pub fn list_codex_models(db: State<'_, Db>, id: Option<String>) -> AppResult<Vec<Model>> {
    let is_wanted = |account: &Account| account.provider == Provider::Codex && id.as_ref().is_none_or(|id| *id == account.id);
    let account = list(&db)?.into_iter().find(is_wanted).ok_or_else(gone)?;
    cli(&db, &account)?.models(&account.config_dir)
}

#[tauri::command(async)]
pub fn add_account(
    app: AppHandle,
    db: State<'_, Db>,
    data_dir: State<'_, DataDir>,
    name: String,
    provider: Provider,
) -> AppResult<Account> {
    let account = create(&db, &data_dir, &name, provider)?;
    announce(&app, ACCOUNTS_CHANGED, ());
    activity::publish(&app, "account.added", &format!("Added account {}", account.name), None)?;
    Ok(account)
}

#[tauri::command(async)]
pub fn rename_account(app: AppHandle, db: State<'_, Db>, id: String, name: String) -> AppResult<()> {
    rename(&db, &id, &name)?;
    announce(&app, ACCOUNTS_CHANGED, ());
    announce(&app, PROJECTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn set_default_account(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    make_default(&mut *db.lock()?, &id)?;
    announce(&app, ACCOUNTS_CHANGED, ());
    Ok(())
}

#[tauri::command(async)]
pub fn check_account(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<Account> {
    let account = check(&db, &cli(&db, &get(&db, &id)?)?, &id);
    announce(&app, ACCOUNTS_CHANGED, ());
    account
}

#[tauri::command(async)]
pub fn sign_in_account(
    app: AppHandle,
    db: State<'_, Db>,
    sign_ins: State<'_, SignIns>,
    id: String,
) -> AppResult<()> {
    let account = get(&db, &id)?;
    let command = cli(&db, &account)?.sign_in(&account.config_dir);
    let handle = app.clone();
    sign_ins.start(&id.clone(), command, move |success| {
        if success {
            if let Err(error) = signed_in(&handle, &id) {
                eprintln!("Could not record the sign-in of account {id}: {error}");
            }
        }
        announce(&handle, ACCOUNTS_CHANGED, ());
    })?;
    announce(&app, ACCOUNTS_CHANGED, ());
    Ok(())
}

fn signed_in(app: &AppHandle, id: &str) -> AppResult<()> {
    let db = app.state::<Db>();
    // Codex doesn't say who signed in, so it can be someone else than before.
    limits::forget(&db, id)?;
    let account = check(&db, &cli(&db, &get(&db, id)?)?, id)?;
    if account.auth_status == "signed_in" {
        activity::publish(app, "account.signed_in", &format!("Signed in to {}", account.name), None)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn cancel_sign_in(app: AppHandle, sign_ins: State<'_, SignIns>, id: String) {
    sign_ins.cancel(&id);
    announce(&app, ACCOUNTS_CHANGED, ());
}

#[tauri::command(async)]
pub fn get_sign_in_line(db: State<'_, Db>, id: String) -> AppResult<String> {
    let account = get(&db, &id)?;
    Ok(cli(&db, &account)?.sign_in_line(&account.config_dir))
}

#[tauri::command(async)]
pub fn sign_out_account(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    let account = get(&db, &id)?;
    let cli = cli(&db, &account)?;
    let result = cli.sign_out(&account.config_dir).and_then(|()| check(&db, &cli, &id));
    announce(&app, ACCOUNTS_CHANGED, ());
    result?;
    activity::publish(&app, "account.signed_out", &format!("Signed out of {}", account.name), None)
}

#[tauri::command(async)]
pub fn remove_account(
    app: AppHandle,
    db: State<'_, Db>,
    sign_ins: State<'_, SignIns>,
    data_dir: State<'_, DataDir>,
    id: String,
) -> AppResult<()> {
    sign_ins.cancel(&id);
    let result = remove(&db, &data_dir, &id);
    announce(&app, ACCOUNTS_CHANGED, ());
    announce(&app, PROJECTS_CHANGED, ());
    activity::publish(&app, "account.removed", &format!("Removed account {}", result?.name), None)
}

#[cfg(test)]
mod tests;
