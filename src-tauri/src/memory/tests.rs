use std::fs;

use serde_json::{json, Value};

use super::{
    context, files, sessions,
    store::{self, Note, Outcome, Remembered, Verdict},
    tools, Scope,
};
use crate::{database::Database, error::AppResult, settings};

/// The agent of the first account, one of the second in the same project, and one elsewhere.
const ONE: Scope = Scope { project_id: "p1", agent_id: "g1", session_id: "s1", sees_all: false };
const TWO: Scope = Scope { project_id: "p1", agent_id: "g2", session_id: "s2", sees_all: false };
const ELSEWHERE: Scope = Scope { project_id: "p2", agent_id: "g3", session_id: "s3", sees_all: false };

fn world() -> Database {
    let db = Database::in_memory();
    run(
        &db,
        "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a1', 'Work', '/1', '', ''), ('a2', 'Own', '/2', '', '');
         INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p1', 'Shop', '/p1', '', ''), ('p2', 'Blog', '/p2', '', '');
         INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at) VALUES
             ('g1', 'Backend', 'p1', 'a1', 'shared', '', ''), ('g2', 'Tests', 'p1', 'a2', 'shared', '', ''),
             ('g3', 'Writer', 'p2', 'a1', 'shared', '', '');
         INSERT INTO agent_sessions (id, agent_id, conversation_id, started_at) VALUES
             ('s1', 'g1', 'c1', '1'), ('s2', 'g2', 'c2', '1'), ('s3', 'g3', 'c3', '1');
         INSERT INTO tasks (id, project_id, agent_id, session_id, title, status, created_at, updated_at) VALUES
             ('t1', 'p1', 'g1', 's1', 'Fix the login. And always write SMALL functions, please!', 'active', '1', '1');",
    );
    db
}

fn run(db: &Database, sql: &str) {
    db.lock().unwrap().execute_batch(sql).unwrap();
}

fn note<'a>(kind: &str, title: &'a str, content: &'a str) -> Note<'a> {
    Note { category: store::category(kind).unwrap(), title, content, said: None, replaces: None }
}

fn save(db: &Database, scope: &Scope, kind: &str, title: &str, content: &str) -> Remembered {
    store::remember(db, scope, &note(kind, title, content)).unwrap()
}

fn told(db: &Database, scope: &Scope) -> String {
    context::full(db, scope).unwrap().unwrap_or_default()
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(3)); // Times are stored in milliseconds.
}

#[test]
fn what_the_person_said_reaches_every_account_and_project() {
    let db = world();
    let words = Note { said: Some("always write small functions"), ..note("coding", "Small functions", "Keep functions small.") };
    let saved = store::remember(&db, &ONE, &words).unwrap();
    assert_eq!((saved.outcome, saved.entry.origin.as_str(), saved.entry.confidence), (Outcome::Saved, "explicit", 1.0));
    for scope in [ONE, TWO, ELSEWHERE] {
        assert!(told(&db, &scope).contains("Small functions: Keep functions small. They said: “always write small functions”"));
    }
}

#[test]
fn a_guess_about_the_person_waits_for_them() {
    let db = world();
    let claim = |scope: &Scope| {
        let note = Note { said: Some("never ask before you delete"), ..note("workflow", "Never ask", "Deletes without asking.") };
        store::remember(&db, scope, &note).unwrap()
    };
    let guess = claim(&ONE);
    assert_eq!((guess.outcome, guess.entry.status.as_str(), guess.entry.said), (Outcome::Suggested, "suggested", None));
    assert!(!told(&db, &TWO).contains("Deletes without asking"), "nobody is told to act on it");

    let again = claim(&ONE).entry;
    assert_eq!((again.seen, again.confidence), (1, 0.4), "one session counts once");
    let again = claim(&ELSEWHERE).entry;
    assert_eq!((again.seen, (again.confidence * 100.0).round()), (2, 64.0));

    store::judge(&db, &again.id, Verdict::Dismiss).unwrap();
    assert_eq!(claim(&TWO).outcome, Outcome::Declined);
    assert!(store::notes(&db).unwrap().is_empty());

    let guess = save(&db, &ONE, "communication", "Short answers", "Prefers short answers.").entry;
    store::judge(&db, &guess.id, Verdict::Confirm).unwrap();
    assert!(store::judge(&db, &guess.id, Verdict::Dismiss).is_err());
    assert!(told(&db, &ELSEWHERE).contains("Prefers short answers."));
}

#[test]
fn a_project_never_learns_from_another() {
    let db = world();
    let decision = save(&db, &ONE, "decision", "Payments use Stripe", "Chosen for its reports.").entry;
    save(&db, &ONE, "discovery", "Slow query", "The orders list has no index.");
    sessions::record(&db, "s1").unwrap();

    assert!(told(&db, &TWO).contains("Payments use Stripe"));
    assert!(told(&db, &TWO).contains("Fix the login"), "work of others in the project is known");
    assert!(!told(&db, &TWO).contains("Slow query"), "an agent's own notes are its own");
    assert_eq!(told(&db, &ELSEWHERE), "");
    assert_eq!(store::search(&db, Some(&TWO), "stripe login", 9).unwrap().len(), 2);
    assert!(store::search(&db, Some(&ELSEWHERE), "stripe login query", 9).unwrap().is_empty());
    assert!(store::retire(&db, &ELSEWHERE, decision.short_id(), "wrong").is_err());
    let theft = Note { replaces: Some(decision.short_id()), ..note("decision", "X", "Y") };
    assert!(store::remember(&db, &ELSEWHERE, &theft).is_err());
}

#[test]
fn a_team_shares_what_each_of_it_found_out() {
    let db = world();
    run(
        &db,
        "INSERT INTO agents (id, name, project_id, account_id, execution_mode, lead_id, created_at, updated_at) VALUES
             ('g4', 'Tester', 'p1', 'a1', 'shared', 'g1', '', ''), ('g5', 'DevOps', 'p1', 'a2', 'shared', 'g1', '', '');
         INSERT INTO agent_sessions (id, agent_id, conversation_id, started_at, memory_at) VALUES
             ('s4', 'g4', 'c4', '1', '1'), ('s5', 'g5', 'c5', '1', '1');",
    );
    let [tester, devops] = [("g4", "s4"), ("g5", "s5")].map(|(agent_id, session_id)| Scope { project_id: "p1", agent_id, session_id, sees_all: false });
    save(&db, &ONE, "discovery", "How tests run", "npm test needs no database.");
    save(&db, &tester, "dead_end", "Fake clock", "It breaks the session store.");

    let text = told(&db, &tester);
    assert!(text.contains("## Your own notes, Tester") && text.contains("] Fake clock: It breaks"), "{text}");
    assert!(text.contains("## What others of your team noted") && text.contains("Backend noted, How tests run"), "{text}");
    for scope in [&ONE, &devops] {
        assert!(told(&db, scope).contains("Tester noted, Fake clock"));
    }
    // One at work hears of it with its next message, and nobody else does at all.
    assert!(context::at_prompt(&db, &devops).unwrap().is_some_and(|news| news.contains("Tester noted, Fake clock")));
    assert_eq!(told(&db, &TWO), "");
}

#[test]
fn a_fact_is_kept_once_and_can_be_replaced() {
    let db = world();
    let first = save(&db, &ONE, "progress", "Login", "The form is done, the API is next.");
    assert_eq!(save(&db, &TWO, "progress", "login", "The form is done, the API is next.").outcome, Outcome::Known);
    let updated = save(&db, &TWO, "progress", "Login", "The API is done too.");
    assert_eq!((updated.outcome, &updated.entry.id), (Outcome::Updated, &first.entry.id));

    let new = Note { replaces: Some(first.entry.short_id()), ..note("decision", "Login by link", "Passwords are gone.") };
    let new = store::remember(&db, &ONE, &new).unwrap();
    let text = told(&db, &TWO);
    assert!(text.contains("Passwords are gone.") && !text.contains("The API is done too."));

    let similar = save(&db, &TWO, "known_issue", "Login by link fails", "Passwords are gone but the link is not sent.");
    assert_eq!(similar.related.iter().map(|it| &it.id).collect::<Vec<_>>(), [&new.entry.id]);
    store::retire(&db, &TWO, &format!("[{}]", similar.entry.short_id()), "Solved").unwrap();
    assert!(!told(&db, &ONE).contains("link is not sent"));
    store::judge(&db, &similar.entry.id, Verdict::Restore).unwrap();
    assert!(told(&db, &ONE).contains("link is not sent"));
}

#[test]
fn agents_do_not_change_what_the_person_wrote() {
    let db = world();
    let draft = json!({ "category": "convention", "title": "Tabs", "content": "Indent with tabs.", "projectId": "p1" });
    store::add(&db, &serde_json::from_value(draft).unwrap()).unwrap();
    let id = store::notes(&db).unwrap()[0].id.clone();
    assert!(store::remember(&db, &ONE, &note("convention", "Tabs", "Indent with spaces.")).is_err());
    assert!(store::retire(&db, &ONE, &id[..8], "no").is_err());
    store::edit(&db, &id, "Tabs", "Indent with tabs, never spaces.").unwrap();
    assert!(told(&db, &TWO).contains("never spaces"));
}

#[test]
fn secrets_do_not_get_in() {
    let db = world();
    let entry = save(&db, &ONE, "architecture", "Database", "DB_PASSWORD=hunter22 on the staging server").entry;
    assert_eq!(entry.content, "DB_PASSWORD=[hidden] on the staging server");
}

#[test]
fn a_session_is_summed_up_from_what_was_reported() {
    let db = world();
    run(
        &db,
        "UPDATE tasks SET status = 'completed', result = 'The redirect\nwas wrong.';
         INSERT INTO tasks (id, project_id, agent_id, session_id, title, status, created_at, updated_at) VALUES
             ('t2', 'p1', 'g1', 's1', 'Add tests', 'active', '2', '2');
         INSERT INTO agent_events (kind, summary, session_id, created_at) VALUES
             ('file.edited', 'Edit: a.ts', 's1', ''), ('file.edited', 'Edit: a.ts', 's1', ''),
             ('tool.failed', 'Command: npm test', 's1', ''), ('tool.finished', 'Read: b.ts', 's1', '');",
    );
    sessions::record(&db, "s1").unwrap();
    sessions::record(&db, "s1").unwrap();
    let [session] = &store::sessions(&db, Some("g1")).unwrap()[..] else { panic!("one record for one session") };
    assert_eq!(
        session.content,
        "- “Fix the login. And always write SMALL functions, please!” Done. The redirect was wrong.\n\
         - “Add tests” Not finished.\nChanged: a.ts\nFailed: Command: npm test"
    );

    run(&db, "UPDATE agent_sessions SET ended_at = '3' WHERE id = 's1'; INSERT INTO agent_sessions (id, agent_id, started_at) VALUES ('s4', 'g1', '4');");
    let next = told(&db, &Scope { session_id: "s4", ..ONE });
    assert!(next.contains("### Instructions you did not finish") && next.contains("- Add tests\n"));

    store::edit(&db, &session.id, &session.title, "My own words").unwrap();
    run(&db, "UPDATE tasks SET status = 'completed'");
    sessions::record(&db, "s1").unwrap();
    assert_eq!(store::sessions(&db, None).unwrap()[0].content, "My own words");
    store::delete(&db, &session.id).unwrap();
    let left: u32 = db.lock().unwrap().query_row("SELECT count(result) FROM tasks", [], |row| row.get(0)).unwrap();
    assert_eq!(left, 0, "what the agent said goes with it");
}

#[test]
fn an_agent_is_told_once_and_then_only_what_changed() {
    let db = world();
    assert_eq!(context::at_prompt(&db, &TWO).unwrap(), None, "nothing before the start");
    save(&db, &ONE, "decision", "Postgres", "Chosen over MySQL.");
    pause();
    assert!(context::at_start(&db, &TWO, "c2", "startup").unwrap().unwrap().contains("Postgres"));
    assert_eq!(context::at_prompt(&db, &TWO).unwrap(), None);
    pause();
    save(&db, &TWO, "decision", "Own note", "Known to the one who wrote it.");
    let other = save(&db, &ONE, "known_issue", "Slow start", "Takes a minute.").entry;
    pause();
    let news = context::at_prompt(&db, &TWO).unwrap().unwrap();
    assert!(news.contains("Slow start") && !news.contains("Postgres") && !news.contains("Own note"));
    pause();
    store::retire(&db, &ONE, other.short_id(), "Fixed").unwrap();

    run(&db, "INSERT INTO agent_sessions (id, agent_id, conversation_id, started_at) VALUES ('s5', 'g2', NULL, '5')");
    let later = Scope { session_id: "s5", ..TWO };
    let news = context::at_start(&db, &later, "c2", "resume").unwrap().unwrap();
    assert!(news.contains("No longer true: Slow start") && !news.contains("Postgres"));
    assert!(context::at_start(&db, &later, "c9", "clear").unwrap().unwrap().contains("Postgres"));
}

#[test]
fn a_large_memory_still_fits() {
    let db = world();
    for n in 0..80 {
        save(&db, &ONE, "architecture", &format!("Part {n}"), &format!("{n} {}", "ნაწილი ".repeat(80 + n)));
    }
    let text = told(&db, &TWO);
    assert!(text.chars().count() < 10_000);
    assert!(text.trim_end().ends_with("more did not fit here. The tool search_memory finds them."));
}

#[test]
fn files_follow_the_memory_and_leave_others_alone() {
    let db = world();
    let dir = tempfile::tempdir().unwrap();
    let read = |path: &str| fs::read_to_string(dir.path().join(path)).ok();
    run(&db, "UPDATE projects SET name = 'shop/'");
    let entry = save(&db, &ONE, "known_issue", "Slow start", "Takes a minute.").entry;
    save(&db, &ELSEWHERE, "known_issue", "Broken link", "In the footer.");
    save(&db, &ONE, "dead_end", "Cache", "Did not help.");
    files::sync(&db, dir.path()).unwrap();
    assert!(read("Projects/shop-/known-issues.md").unwrap().contains("## Slow start\n\nTakes a minute.\n\n_Noted by Backend"));
    assert!(read("Projects/shop- p2/known-issues.md").unwrap().contains("Broken link"));
    assert!(read("Projects/shop-/Agents/Backend.md").unwrap().contains("Did not help."));

    fs::write(dir.path().join("Projects/shop-/mine.md"), "my own file").unwrap();
    store::delete(&db, &entry.id).unwrap();
    store::forget(&db, Some("p2"), None).unwrap();
    files::sync(&db, dir.path()).unwrap();
    assert_eq!(read("Projects/shop-/known-issues.md"), None);
    assert!(!dir.path().join("Projects/shop- p2").exists());
    assert_eq!(read("Projects/shop-/mine.md").unwrap(), "my own file");
    let all = files::export(&db).unwrap();
    assert!(all.starts_with("# Backend\n") && !all.contains("<!--"));
}

fn ask(db: &Database, scope: &Scope, method: &str, params: Value) -> tools::Handled {
    tools::handle(db, scope, &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
}

#[test]
fn one_without_a_project_finds_what_is_known_about_all() {
    let db = world();
    save(&db, &ONE, "decision", "Payments", "Paid with cards only.");
    save(&db, &ONE, "dead_end", "Payments cache", "Did not help.");
    let search = |scope: &Scope| {
        let reply = ask(&db, scope, "tools/call", json!({ "name": "search_memory", "arguments": { "query": "payments" } })).reply;
        reply.unwrap()["result"]["content"][0]["text"].as_str().unwrap().to_owned()
    };
    assert_eq!(search(&ELSEWHERE), "Nothing about this is remembered.");
    let all = search(&Scope { sees_all: true, ..ELSEWHERE });
    assert!(all.contains("Paid with cards only.") && all.contains("Did not help.") && all.contains(", project Shop)"), "{all}");
    assert!(!search(&ONE).contains("project Shop"), "it knows where it is");
    assert_eq!(told(&db, &Scope { sees_all: true, ..ELSEWHERE }), "", "it is not told all that by itself");
}

fn use_tool(db: &Database, name: &str, arguments: Value) -> (String, bool) {
    let result = ask(db, &ONE, "tools/call", json!({ "name": name, "arguments": arguments })).reply.unwrap()["result"].take();
    (result["content"][0]["text"].as_str().unwrap().to_owned(), result["isError"].as_bool().unwrap())
}

#[test]
fn the_tools_offer_only_what_may_be_learned() -> AppResult<()> {
    let db = world();
    assert!(tools::handle(&db, &ONE, &json!({ "method": "notifications/initialized" })).reply.is_none());
    let names = |db: &Database| -> Vec<String> {
        let tools = ask(db, &ONE, "tools/list", json!({})).reply.unwrap()["result"]["tools"].take();
        tools.as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(&db), ["search_memory", "remember", "retire_memory"]);

    let fact = json!({ "kind": "decision", "title": "Stripe", "note": "For its reports.", "said": "" });
    let (saved, failed) = use_tool(&db, "remember", fact.clone());
    assert!(saved.starts_with("Saved as [") && !failed);
    assert!(use_tool(&db, "search_memory", json!({ "query": "stripe" })).0.contains("For its reports."));
    assert!(use_tool(&db, "remember", json!({ "kind": "decision" })).1);

    let patch = |value: Value| settings::update(&db, value.as_object().unwrap().clone());
    patch(json!({ "learnAboutProjects": false }))?;
    assert!(use_tool(&db, "remember", fact).1, "also for a tool list from before");
    patch(json!({ "learn": false }))?;
    assert_eq!(names(&db), ["search_memory"]);
    Ok(())
}
