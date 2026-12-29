use std::{fs, os::unix::fs::PermissionsExt};

use rusqlite::params;

use super::*;

const T: &str = "2026-01-01T00:00:00.000Z";

fn seeded() -> Database {
    let db = Database::in_memory();
    db.lock()
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES
                 ('a1', 'Work', '/c/a1', '{T}', '{T}'), ('a2', 'Personal', '/c/a2', '{T}', '{T}');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES
                 ('p1', 'One', '/p/one', '{T}', '{T}'), ('p2', 'Two', '/p/two', '{T}', '{T}');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at) VALUES
                 ('g1', 'Backend', 'p1', 'a1', 'worktree', '{T}', '{T}'),
                 ('g2', 'Frontend', 'p1', 'a2', 'shared', '{T}', '{T}');"
        ))
        .unwrap();
    db
}

fn add_memory(db: &Database, id: &str, layer: &str, project: Option<&str>) -> rusqlite::Result<usize> {
    db.lock().unwrap().execute(
        "INSERT INTO memory_entries
             (id, layer, project_id, category, title, content, origin, confidence, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'decision', 't', 'c', 'manual', 1, 'active', ?4, ?4)",
        params![id, layer, project, T],
    )
}

fn count(db: &Database, sql: &str) -> i64 {
    db.lock().unwrap().query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn migrations_are_valid() {
    MIGRATIONS.validate().unwrap();
}

#[test]
fn creates_every_table() {
    let db = Database::in_memory();
    for table in [
        "accounts", "account_limits", "projects", "project_accounts", "agents", "agent_sessions", "agent_events",
        "approvals", "memory_entries", "memory_updates", "tasks", "application_settings",
    ] {
        let sql = format!("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = '{table}'");
        assert_eq!(count(&db, &sql), 1, "missing table {table}");
    }
}

#[test]
fn reopening_keeps_data_and_restricts_access() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/crewisle.db");
    Database::open(&path)
        .unwrap()
        .lock()
        .unwrap()
        .execute("INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'Kept', '/p', ?1, ?1)", [T])
        .unwrap();

    let reopened = Database::open(&path).unwrap();
    assert_eq!(count(&reopened, "SELECT count(*) FROM projects WHERE name = 'Kept'"), 1);
    assert_eq!(reopened.schema_version().unwrap(), STEPS.len() as i64);
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&dir.path().join("nested/crewisle.db-wal")), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
}

#[test]
fn a_settled_database_is_whole_in_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crewisle.db");
    let db = Database::open(&path).unwrap();
    db.lock().unwrap().execute("INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'Kept', '/p', ?1, ?1)", [T]).unwrap();
    db.settle().unwrap();
    fs::copy(&path, dir.path().join("copy.db")).unwrap();
    assert_eq!(count(&Database::open(&dir.path().join("copy.db")).unwrap(), "SELECT count(*) FROM projects"), 1);
}

#[test]
fn data_of_a_newer_version_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crewisle.db");
    Database::open(&path).unwrap().lock().unwrap().pragma_update(None, "user_version", STEPS.len() as i64 + 1).unwrap();
    let Err(error) = Database::open(&path) else { panic!("it was opened") };
    assert!(error.to_string().starts_with("A newer version of Crewisle"));
}

#[test]
fn a_failure_elsewhere_does_not_lock_the_database_forever() {
    let db = Database::in_memory();
    let failed = std::thread::scope(|scope| {
        let holding = || {
            let _held = db.lock().unwrap();
            panic!("expected in this test");
        };
        scope.spawn(holding).join().is_err()
    });
    assert!(failed);
    assert_eq!(db.schema_version().unwrap(), STEPS.len() as i64);
}

#[test]
fn allows_only_one_default_account() {
    let db = seeded();
    let set = |id: &str| db.lock().unwrap().execute("UPDATE accounts SET is_default = 1 WHERE id = ?1", [id]);
    set("a1").unwrap();
    assert!(set("a2").is_err());
}

#[test]
fn account_in_use_cannot_be_deleted() {
    let db = seeded();
    assert!(db.lock().unwrap().execute("DELETE FROM accounts WHERE id = 'a1'", []).is_err());
}

#[test]
fn removing_a_project_keeps_its_events() {
    let db = seeded();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO agent_events (kind, summary, project_id, agent_id, created_at)
             VALUES ('agent.started', 'Started', 'p1', 'g1', ?1)",
            [T],
        )
        .unwrap();
        conn.execute("DELETE FROM projects WHERE id = 'p1'", []).unwrap();
    }
    assert_eq!(count(&db, "SELECT count(*) FROM agents"), 0);
    assert_eq!(count(&db, "SELECT count(*) FROM agent_events WHERE project_id IS NULL"), 1);
}

#[test]
fn memory_scope_must_match_its_layer() {
    let db = seeded();
    assert!(add_memory(&db, "m1", "global", Some("p1")).is_err());
    assert!(add_memory(&db, "m2", "project", None).is_err());
    add_memory(&db, "m3", "global", None).unwrap();
    add_memory(&db, "m4", "project", Some("p1")).unwrap();
}

#[test]
fn memory_is_not_tied_to_accounts() {
    let db = Database::in_memory();
    let sql = "SELECT count(*) FROM pragma_table_info('memory_entries') WHERE name LIKE '%account%'";
    assert_eq!(count(&db, sql), 0);
}

#[test]
fn decided_approvals_need_a_decision_time() {
    let db = seeded();
    let conn = db.lock().unwrap();
    let insert = |id: &str, status: &str, decided: Option<&str>| {
        conn.execute(
            "INSERT INTO approvals (id, agent_id, tool_name, request, status, created_at, decided_at)
             VALUES (?1, 'g1', 'Bash', '{}', ?2, ?3, ?4)",
            params![id, status, T, decided],
        )
    };
    insert("1", "pending", None).unwrap();
    insert("2", "approved", Some(T)).unwrap();
    assert!(insert("3", "approved", None).is_err());
}

#[test]
fn sessions_from_before_know_the_model_of_their_agent() {
    let mut connection = Connection::open_in_memory().unwrap();
    MIGRATIONS.to_version(&mut connection, 4).unwrap();
    connection
        .execute_batch(
            "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a', 'A', '/a', '', '');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '/p', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, model, created_at, updated_at) VALUES
                 ('g1', 'One', 'p', 'a', 'shared', 'opus', '', ''), ('g2', 'Two', 'p', 'a', 'shared', NULL, '', '');
             INSERT INTO agent_sessions (id, agent_id, started_at) VALUES ('s1', 'g1', ''), ('s2', 'g2', '');",
        )
        .unwrap();
    MIGRATIONS.to_latest(&mut connection).unwrap();
    let mut statement = connection.prepare("SELECT model FROM agent_sessions ORDER BY id").unwrap();
    let models: Vec<Option<String>> = statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(models, [Some("opus".to_owned()), None]);
}

#[test]
fn accounts_from_before_codex_keep_everything() {
    let mut connection = Connection::open_in_memory().unwrap();
    MIGRATIONS.to_version(&mut connection, 5).unwrap();
    connection
        .execute_batch(
            "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a', 'A', '/a', '', '');
             INSERT INTO account_limits VALUES ('a', 'five_hour', 12.5, 'r', 't');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '/p', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, effort, effort_in_use, created_at, updated_at)
                 VALUES ('g', 'G', 'p', 'a', 'shared', 'xhigh', 'high', '', '');
             INSERT INTO agent_sessions (id, agent_id, claude_session_id, started_at) VALUES ('s', 'g', 'c1', '');",
        )
        .unwrap();
    MIGRATIONS.to_latest(&mut connection).unwrap();
    let kept: String = connection
        .query_row(
            "SELECT concat_ws(' ', c.provider, l.period, l.used, a.effort, a.effort_in_use, s.conversation_id)
             FROM agents a JOIN accounts c ON c.id = a.account_id JOIN account_limits l ON l.account_id = c.id
                  JOIN agent_sessions s ON s.agent_id = a.id",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, "claude five_hour 12.5 xhigh high c1");
    connection.execute("UPDATE agents SET effort = 'ultra'", []).unwrap();
    assert!(connection.execute("UPDATE agents SET effort = 'huge'", []).is_err());
    assert!(connection.execute("UPDATE accounts SET provider = 'other'", []).is_err());
}

#[test]
fn a_team_from_before_a_new_conversation_goes_with_the_one_it_was_made_in() {
    let mut connection = Connection::open_in_memory().unwrap();
    MIGRATIONS.to_version(&mut connection, 8).unwrap();
    let at = |minute: u32| format!("2026-01-01T00:{minute:02}:00.000Z");
    connection
        .execute_batch(&format!(
            "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a', 'Work', '/c', '', '');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'One', '/p', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, lead_id, created_at, updated_at) VALUES
                 ('left', 'Left', 'p', 'a', 'shared', NULL, '', ''), ('one', 'One', 'p', 'a', 'shared', 'left', '', ''),
                 ('used', 'Used', 'p', 'a', 'shared', 'left', '', ''),
                 ('same', 'Same', 'p', 'a', 'shared', NULL, '', ''), ('two', 'Two', 'p', 'a', 'shared', 'same', '', '');
             INSERT INTO agent_sessions (id, agent_id, account_id, conversation_id, started_at) VALUES
                 ('s1', 'left', 'a', 'first', '{}'), ('s2', 'left', 'a', 'first', '{}'), ('s3', 'left', 'a', 'second', '{}'),
                 ('s4', 'same', 'a', 'first', '{}');
             INSERT INTO team_messages (id, lead_id, kind, sender, sender_id, recipient, recipient_id, text, created_at) VALUES
                 (1, 'left', 'created', 'agent', 'left', 'agent', 'one', '', '{}'),
                 (2, 'same', 'created', 'agent', 'same', 'agent', 'two', '', '{}'),
                 (3, 'left', 'note', 'crewisle', NULL, 'team', NULL, 'New conversation', '{}'),
                 (4, 'left', 'task', 'agent', 'left', 'agent', 'used', '', '{}');",
            at(1), at(2), at(5), at(1), at(3), at(3), at(6), at(7)
        ))
        .unwrap();
    MIGRATIONS.to_latest(&mut connection).unwrap();
    let read = |sql: &str| -> Vec<(String, Option<String>)> {
        let mut statement = connection.prepare(sql).unwrap();
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    };
    let expected = |rows: &[(&str, Option<&str>)]| rows.iter().map(|(id, of)| (id.to_string(), of.map(String::from))).collect::<Vec<_>>();
    assert_eq!(
        read("SELECT id, aside FROM agents ORDER BY id"),
        expected(&[("left", None), ("one", Some("first")), ("same", None), ("two", None), ("used", None)])
    );
    assert_eq!(
        read("SELECT CAST(id AS TEXT), aside FROM team_messages ORDER BY id"),
        expected(&[("1", Some("first")), ("2", None), ("4", None)])
    );
}
