use std::{os::unix::fs::PermissionsExt, sync::mpsc, time::Duration};

use tempfile::TempDir;

use super::{sign_in::SignInState, *};
use crate::cli::tests::stand_in;

struct Fixture {
    db: Database,
    data_dir: DataDir,
    claude: Cli,
    codex: Cli,
    _dir: TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::in_memory();
    let [claude, codex] = [Provider::Claude, Provider::Codex].map(|provider| stand_in(dir.path(), &db, provider));
    Fixture { db, data_dir: DataDir(dir.path().join("data")), claude, codex, _dir: dir }
}

impl Fixture {
    fn add(&self, name: &str) -> Account {
        create(&self.db, &self.data_dir, name, Provider::Claude).unwrap()
    }

    /// Runs a sign-in to its end and returns whether it succeeded.
    fn sign_in(&self, sign_ins: &SignIns, account: &Account) -> bool {
        let (sender, receiver) = mpsc::channel();
        let command = cli(&self.db, account).unwrap().sign_in(&account.config_dir);
        sign_ins.start(&account.id, command, move |success| sender.send(success).unwrap()).unwrap();
        receiver.recv_timeout(Duration::from_secs(10)).unwrap()
    }
}

#[test]
fn accounts_sign_in_independently() {
    let f = fixture();
    let (work, personal) = (f.add("Work"), f.add("Personal"));
    assert_ne!(work.config_dir, personal.config_dir);
    assert_eq!(fs::metadata(&work.config_dir).unwrap().permissions().mode() & 0o777, 0o700);

    assert!(f.sign_in(&SignIns::default(), &work));
    let work = check(&f.db, &f.claude, &work.id).unwrap();
    let personal = check(&f.db, &f.claude, &personal.id).unwrap();
    assert_eq!((work.auth_status.as_str(), work.plan.as_deref()), ("signed_in", Some("max")));
    assert_eq!(work.email, Some(format!("{}@example.com", work.id)));
    assert_eq!((personal.auth_status.as_str(), personal.email), ("signed_out", None));
}

#[test]
fn a_codex_account_is_its_own_and_uses_the_keychain() {
    let f = fixture();
    let codex = create(&f.db, &f.data_dir, "ChatGPT", Provider::Codex).unwrap();
    let config = fs::read_to_string(codex.config_dir.join("config.toml")).unwrap();
    assert_eq!(config, "cli_auth_credentials_store = \"keyring\"\n");
    assert_eq!(check(&f.db, &f.codex, &codex.id).unwrap().auth_status, "signed_out");

    assert!(f.sign_in(&SignIns::default(), &codex));
    assert_eq!(check(&f.db, &f.codex, &codex.id).unwrap().plan, None);
    assert!(set_plan(&f.db, &codex.id, "plus").unwrap());
    assert!(!set_plan(&f.db, &codex.id, "plus").unwrap());
    let checked = check(&f.db, &f.codex, &codex.id).unwrap();
    assert_eq!((checked.auth_status.as_str(), checked.plan.as_deref()), ("signed_in", Some("plus")));

    cli(&f.db, &codex).unwrap().sign_out(&codex.config_dir).unwrap();
    let checked = check(&f.db, &f.codex, &codex.id).unwrap();
    assert_eq!((checked.auth_status.as_str(), checked.plan), ("signed_out", None));
    remove(&f.db, &f.data_dir, &codex.id).unwrap();
    assert!(!codex.config_dir.exists());
}

#[test]
fn a_failed_sign_in_explains_itself_and_can_be_retried() {
    let f = fixture();
    let sign_ins = SignIns::default();
    let account = f.add("Work");
    fs::write(account.config_dir.join("refuse"), "").unwrap();
    assert!(!f.sign_in(&sign_ins, &account));
    let problem = "Login failed: access denied".to_owned();
    assert_eq!(sign_ins.state(&account.id), Some(SignInState::Failed { problem }));

    fs::remove_file(account.config_dir.join("refuse")).unwrap();
    assert!(f.sign_in(&sign_ins, &account));
    assert_eq!(sign_ins.state(&account.id), None);
}

#[test]
fn a_cancelled_sign_in_ends_quietly() {
    let f = fixture();
    let sign_ins = SignIns::default();
    let account = f.add("Work");
    fs::write(account.config_dir.join("wait"), "").unwrap();
    let (sender, receiver) = mpsc::channel::<bool>();
    let start = |sender: mpsc::Sender<bool>| {
        let command = f.claude.sign_in(&account.config_dir);
        sign_ins.start(&account.id, command, move |success| sender.send(success).unwrap())
    };
    start(sender.clone()).unwrap();
    assert_eq!(sign_ins.state(&account.id), Some(SignInState::InProgress));
    assert!(start(sender).is_err(), "a second sign-in must not start beside the first");

    sign_ins.cancel_all();
    assert_eq!(sign_ins.state(&account.id), None);
    // Both senders are gone without a message once the watching thread has ended.
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Err(mpsc::RecvTimeoutError::Disconnected));
}

#[test]
fn there_is_always_one_default() {
    let f = fixture();
    let (first, second) = (f.add("First"), f.add("Second"));
    let defaults = || -> Vec<String> {
        list(&f.db).unwrap().into_iter().filter(|a| a.is_default).map(|a| a.name).collect()
    };
    assert_eq!(defaults(), ["First"]);
    make_default(&mut f.db.lock().unwrap(), &second.id).unwrap();
    assert_eq!(defaults(), ["Second"]);
    assert!(make_default(&mut f.db.lock().unwrap(), "missing").is_err());
    assert_eq!(defaults(), ["Second"]);
    remove(&f.db, &f.data_dir, &second.id).unwrap();
    assert_eq!(defaults(), ["First"]);
    remove(&f.db, &f.data_dir, &first.id).unwrap();
    assert!(defaults().is_empty());
}

#[test]
fn removing_an_account_deletes_only_its_own_folder() {
    let f = fixture();
    let (work, personal) = (f.add("Work"), f.add("Personal"));
    f.sign_in(&SignIns::default(), &personal);
    remove(&f.db, &f.data_dir, &work.id).unwrap();
    assert!(!work.config_dir.exists());
    assert_eq!(check(&f.db, &f.claude, &personal.id).unwrap().auth_status, "signed_in");
}

#[test]
fn a_folder_crewisle_did_not_make_is_never_deleted() {
    let f = fixture();
    let account = f.add("Work");
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().to_string_lossy().into_owned();
    f.db.lock().unwrap().execute("UPDATE accounts SET config_dir = ?1", [&path]).unwrap();
    assert!(remove(&f.db, &f.data_dir, &account.id).is_err());
    assert!(outside.path().exists());
    assert_eq!(list(&f.db).unwrap().len(), 1);
}

#[test]
fn an_account_with_agents_stays() {
    let f = fixture();
    let account = f.add("Work");
    f.db.lock()
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '/p', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at)
             VALUES ('g', 'G', 'p', '{}', 'shared', '', '');",
            account.id
        ))
        .unwrap();
    assert!(remove(&f.db, &f.data_dir, &account.id).unwrap_err().to_string().contains("agents"));
    assert!(account.config_dir.exists());
}

#[test]
fn renaming_validates() {
    let f = fixture();
    let account = f.add("  Work  ");
    assert_eq!(account.name, "Work");
    rename(&f.db, &account.id, "Client").unwrap();
    assert_eq!(get(&f.db, &account.id).unwrap().name, "Client");
    assert!(rename(&f.db, &account.id, " ").is_err());
    assert!(rename(&f.db, "missing", "X").is_err());
}
