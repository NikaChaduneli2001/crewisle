//! What the rules make of a team, with a tool that does nothing by itself: each test says what
//! the agents do. The real tools are in `live_tests.rs` and `codex_tests.rs`.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::Instant};

use super::*;
use crate::{agents::Reply, database::Database, projects::git};

struct World {
    db: Db,
    runtime: Runtime,
    _dir: tempfile::TempDir,
}

impl Drop for World {
    fn drop(&mut self) {
        self.runtime.stop_all();
    }
}

const LEAD: &str = "lead";

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let (project, tool) = (dir.path().join("project"), dir.path().join("tool"));
    fs::create_dir(&project).unwrap();
    // Stands for both, draws a prompt that keeps still, and takes in whatever is typed.
    fs::write(&tool, "#!/bin/sh\nstty -echo -icanon\nexec cat > /dev/null\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let db = Db::new(Database::in_memory());
    db.lock()
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO accounts (id, name, provider, config_dir, auth_status, created_at, updated_at) VALUES
                 ('a', 'Work', 'claude', '{0}/a', 'signed_in', '', ''), ('b', 'Other', 'codex', '{0}/b', 'signed_in', '', '');
             INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '{0}/project', '', '');
             INSERT INTO project_accounts VALUES ('p', 'a', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at) VALUES
                 ('{LEAD}', 'Backend', 'p', 'a', 'shared', '', '');",
            dir.path().display()
        ))
        .unwrap();
    settings::update(&db, json!({ "claudePath": tool, "codexPath": tool }).as_object().unwrap().clone()).unwrap();
    let runtime = Runtime::new(db.clone(), dir.path().join("attachments"), dir.path().join("snapshots"), |_| {});
    runtime.listen().unwrap();
    let w = World { db, runtime, _dir: dir };
    super::super::start(&w.db, &w.runtime, LEAD, true, None).unwrap();
    w.report(LEAD, "SessionStart", json!({}));
    w.says(LEAD, "Change the sign-in");
    w
}

/// What a lead says about a part, with what is different about this one.
fn part(name: &str, more: Value) -> Value {
    let mut part = json!({
        "role": "tester", "name": name, "why": "The behavior changes", "task": format!("Part of {name}"), "files": ["./src/signin.js: signIn()"],
        "decided": "Five attempts", "check": "npm test", "done": "All tests pass", "stakes": "high",
    });
    part.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    part
}

impl World {
    fn report(&self, id: &str, event: &str, more: Value) -> Reply {
        let mut payload = json!({ "hook_event_name": event, "session_id": format!("c-{id}") });
        payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.runtime.report(&self.runtime.session(id).unwrap(), &payload)
    }

    /// The person writes to an agent in its terminal.
    fn says(&self, id: &str, words: &str) {
        self.report(id, "UserPromptSubmit", json!({ "prompt": words }));
    }

    fn uses(&self, id: &str, tool: &str, input: Value) -> Reply {
        self.report(id, "PreToolUse", json!({ "tool_name": tool, "tool_input": input }))
    }

    fn used(&self, id: &str, tool: &str, input: Value) -> Reply {
        self.report(id, "PostToolUse", json!({ "tool_name": tool, "tool_input": input, "tool_response": "" }))
    }

    /// Reads a file, as an agent does before anything else.
    fn looks(&self, id: &str) {
        self.uses(id, "Read", json!({ "file_path": "a.txt" }));
        self.used(id, "Read", json!({ "file_path": "a.txt" }));
    }

    /// Calls a tool of Crewisle, and returns what it says and whether that is an error.
    fn calls(&self, id: &str, tool: &str, arguments: Value) -> (String, bool) {
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } });
        let result = self.runtime.use_tools(&self.runtime.session(id).unwrap(), &call).unwrap()["result"].take();
        (result["content"][0]["text"].as_str().unwrap().into(), result["isError"] == true)
    }

    fn brings_in(&self, name: &str) -> (String, bool) {
        self.calls(LEAD, "create_helper", part(name, json!({})))
    }

    /// Brings in a helper that has begun with its part, and returns its id.
    fn helper(&self, name: &str) -> String {
        self.looks(LEAD);
        let (text, failed) = self.brings_in(name);
        assert!(!failed, "{text}");
        let id = members(&self.db, LEAD).unwrap().into_iter().find(|it| it.name == name).unwrap().id;
        self.report(&id, "SessionStart", json!({}));
        self.report(&id, "UserPromptSubmit", json!({ "prompt": format!("Message through Crewisle from Lead, who has work for you:\n\n{name}") }));
        id
    }

    fn writes(&self, id: &str, to: &str, text: &str, needs_answer: bool) -> (String, bool) {
        self.calls(id, "message_agent", json!({ "to": to, "text": text, "needs_answer": needs_answer }))
    }

    /// Ends a turn, and returns the agent's status after it.
    fn ends(&self, id: &str, said: &str) -> (Status, String) {
        self.report(id, "Stop", json!({ "last_assistant_message": said }));
        self.state(id)
    }

    fn state(&self, id: &str) -> (Status, String) {
        let agent = agents::get(&self.db, id).unwrap();
        (agent.status, agent.activity.unwrap_or_default())
    }

    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < end, "timed out waiting until {what}: {:#?}", self.messages());
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits until something was typed for an agent, which it has not read.
    fn is_told(&self, id: &str) {
        self.until("something was typed for it", || {
            let unread = lock(&self.runtime.session(id).unwrap().live).unread;
            unread.is_some_and(|id| store::get(&self.db, id).unwrap().unwrap().is_delivered)
        });
    }

    /// Has an agent read what was typed for it, until nothing is left.
    fn reads(&self, id: &str) {
        loop {
            self.is_told(id);
            self.report(id, "UserPromptSubmit", json!({ "prompt": "Message through Crewisle from Someone:\n\nIt" }));
            self.used(id, "Read", json!({}));
            if store::mail(&self.db, LEAD, id).unwrap().is_empty() {
                return;
            }
        }
    }

    fn messages(&self) -> Vec<Message> {
        store::list(&self.db, LEAD).unwrap()
    }

    /// The messages as `sender > recipient kind first line`.
    fn talk(&self) -> Vec<String> {
        let name = |party: &str, name: &Option<String>| if party == "agent" { name.clone().unwrap() } else { party.to_owned() };
        let line = |it: Message| {
            let (from, to) = (name(&it.sender, &it.sender_name), name(&it.recipient, &it.recipient_name));
            format!("{from} > {to} {} {}", it.kind.as_str(), it.text.lines().next().unwrap())
        };
        self.messages().into_iter().map(line).collect()
    }

    fn question(&self, id: &str) -> Option<String> {
        self.runtime.waiting().remove(id)?.question
    }

    fn events(&self, id: &str) -> Vec<String> {
        let connection = self.db.lock().unwrap();
        let mut statement = connection.prepare("SELECT kind FROM agent_events WHERE agent_id = ?1 ORDER BY id").unwrap();
        let events = statement.query_map([id], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
        events
    }
}

#[test]
fn a_lead_is_done_once_its_helper_has_reported() {
    let w = world();
    let tester = w.helper("Tester");
    assert_eq!(w.ends(LEAD, "Tester is at it"), (Status::Running, "Waits for Tester".into()));
    assert!(!w.events(LEAD).contains(&"agent.completed".into()), "nobody is told that it is done");

    w.looks(&tester);
    assert_eq!(w.ends(&tester, "All 12 pass"), (Status::Completed, "All 12 pass".into()));
    assert_eq!(w.events(&tester).last().unwrap(), "agent.reported", "that is for the lead");
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "The sign-in is changed and tested"), (Status::Completed, "The sign-in is changed and tested".into()));
    assert_eq!(w.events(LEAD).last().unwrap(), "agent.completed");
    assert_eq!(
        w.talk(),
        [
            "person > Lead note Change the sign-in",
            "Lead > Tester created The behavior changes",
            "Lead > Tester task Part of Tester",
            "Lead > person note Tester is at it",
            "Tester > Lead report All 12 pass",
            "Lead > person report The sign-in is changed and tested",
        ]
    );
    w.until("the helper's process is gone", || !w.runtime.is_connected(&tester));
    assert_eq!(w.state(&tester).0, Status::Completed);

    // It goes on where it was when something is left for it.
    w.says(LEAD, "Also test signing out");
    w.looks(LEAD);
    assert!(w.brings_in("tester").0.contains("in your team already"));
    let (told, failed) = w.writes(LEAD, "@tester", "Test signing out too", false);
    assert!(!failed, "{told}");
    w.until("it is back", || w.runtime.is_connected(&tester));
    assert_eq!(w.ends(LEAD, "Tester is at it"), (Status::Running, "Waits for Tester".into()));
}

/// Claude Code shortens a long conversation by itself too, minutes after the work is over, and says
/// then that a session has started.
#[test]
fn shortening_a_conversation_leaves_an_agent_as_it_is() {
    let w = world();
    let tester = w.helper("Tester");
    let shortens = |id: &str| {
        w.report(id, "SessionStart", json!({ "source": "compact" }));
        w.state(id)
    };
    w.looks(&tester);
    assert_eq!(shortens(&tester).0, Status::Running, "in the middle of its work");
    let done = w.ends(&tester, "All pass");
    assert_eq!(done, (Status::Completed, "All pass".into()));
    assert_eq!(shortens(&tester), done, "it has finished and waits for nobody");

    w.reads(LEAD);
    let done = w.ends(LEAD, "Done");
    assert_eq!(shortens(LEAD), done);
    w.until("the helper's process is gone", || !w.runtime.is_connected(&tester));
}

#[test]
fn a_helper_that_only_waits_ends_with_the_work_unless_the_person_writes_there() {
    let w = world();
    let (tester, designer) = (w.helper("Tester"), w.helper("Designer"));
    for id in [&tester, &designer] {
        w.ends(id, "Done");
        w.report(id, "SessionStart", json!({ "source": "clear" }));
        assert_eq!(w.state(id), (Status::WaitingInput, "Ready for instructions".into()));
    }
    w.runtime.type_keys(&designer, "And").unwrap();
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "All done").0, Status::Completed);
    w.until("the one that is not needed has ended", || !w.runtime.is_connected(&tester));
    thread::sleep(Duration::from_millis(200));
    assert!(w.runtime.is_connected(&designer), "the person is writing to it");
}

#[test]
fn nobody_is_brought_in_without_need() {
    let w = world();
    let refused = |name: &str, why: &str| {
        let (text, failed) = w.brings_in(name);
        assert!(failed && text.contains(why), "{text}");
        assert!(!w.messages().iter().any(|it| it.recipient_name.as_deref() == Some(name)));
    };
    refused("Tester", "Look at the project first");
    w.looks(LEAD);
    refused("Everyone", "means someone else");
    refused("backend", "means someone else");
    let turned = |on: bool| settings::update(&w.db, json!({ "helpers": on }).as_object().unwrap().clone()).unwrap();
    turned(false);
    refused("Tester", "turned this off");
    turned(true);
    let used = |percent: f64, until: i64| {
        let limits = limits::of_claude(&json!({ "five_hour": { "used_percentage": percent, "resets_at": until } }));
        limits::record(&w.db, "a", &limits, true).unwrap();
    };
    used(90.0, 4_102_444_800);
    refused("Tester", "90% of this account's limit");
    used(20.0, 4_102_462_800);

    let tester = w.helper("Tester");
    let (text, failed) = w.calls(&tester, "create_helper", part("Other", json!({})));
    assert!(failed && text.contains("Only the lead"));
    for number in 2..=MAX_HELPERS {
        assert!(!w.brings_in(&format!("Helper {number}")).1);
    }
    refused("Another", "15 is the most");

    // As the person gives it something new, it has to look again whether that needs anyone.
    w.ends(LEAD, "They are at it");
    let others = members(&w.db, LEAD).unwrap();
    others[1..].iter().for_each(|it| w.runtime.stop(&it.id).unwrap());
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "Stopped").0, Status::Completed);
    w.says(LEAD, "Something else");
    refused("Another", "Look at the project first");
}

#[test]
fn a_larger_team_may_write_more() {
    let w = world();
    let write = |helper: &str, count: i64| {
        for number in 0..count {
            let text = format!("{number}");
            store::add(&w.db, LEAD, &New::new(Kind::Note, Party::Agent(helper), Party::Agent(LEAD), &text)).unwrap();
        }
    };
    let ids = |count: usize| -> Vec<String> {
        let known = members(&w.db, LEAD).unwrap().len() - 1;
        (known..count).for_each(|number| drop(w.helper(&format!("Helper {number}"))));
        members(&w.db, LEAD).unwrap().into_iter().skip(1).map(|it| it.id).collect()
    };
    // Each got its part before, which is one message.
    let few = ids(4);
    few.iter().for_each(|id| write(id, 8));
    assert_eq!(store::talk(&w.db, LEAD, LEAD, &few[0]).unwrap(), Talk::Fine);
    write(&few[0], 4);
    assert_eq!(store::talk(&w.db, LEAD, LEAD, &few[1]).unwrap(), Talk::Endless(40));
    let more = ids(6);
    assert_eq!(store::talk(&w.db, LEAD, LEAD, &more[5]).unwrap(), Talk::Fine);
    write(&more[4], 9);
    write(&more[5], 9);
    assert_eq!(store::talk(&w.db, LEAD, LEAD, &more[1]).unwrap(), Talk::Endless(60));
}

#[test]
fn only_one_without_a_project_sees_all_the_others() {
    let w = world();
    let folder = w._dir.path().join("Plan");
    fs::create_dir(&folder).unwrap();
    w.db.lock()
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO projects (id, name, path, for_task, created_at, updated_at) VALUES ('own', 'Plan', '{}', 1, '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, created_at, updated_at) VALUES
                 ('alone', 'Plan', 'own', 'a', 'shared', '', '');",
            folder.display()
        ))
        .unwrap();
    super::super::start(&w.db, &w.runtime, "alone", true, None).unwrap();
    let Reply::Context(told) = w.report("alone", "SessionStart", json!({})) else { panic!("it is told about its folder") };
    assert!(told.contains("see_all_work"));
    let tools = |id: &str| {
        let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        w.runtime.use_tools(&w.runtime.session(id).unwrap(), &list).unwrap().to_string()
    };
    assert!(tools("alone").contains("see_all_work") && tools("alone").contains("every project and every agent"));

    let tester = w.helper("Tester");
    for id in [LEAD, &tester] {
        assert!(!tools(id).contains("see_all_work"));
        let (text, failed) = w.calls(id, "see_all_work", json!({}));
        assert!(failed && text.contains("There is no tool"), "{text}");
    }
    w.calls(&tester, "ask_person", json!({ "question": "Which port?" }));
    let (all, failed) = w.calls("alone", "see_all_work", json!({}));
    assert!(!failed && all.contains("# Waits for the person: 1\n- **Tester**") && all.contains("Asks: Which port?"), "{all}");
    assert!(all.contains("# At work: 1\n- **Backend**") && all.contains("less than a minute ago: Change the sign-in"), "{all}");
    assert!(!all.contains("**Plan**"), "it knows about itself: {all}");
    let (one, failed) = w.calls("alone", "look_at_agent", json!({ "agent": "tester" }));
    assert!(!failed && one.contains("helper of Backend") && one.contains("Lead to Tester: Part of Tester"), "{one}");
    assert!(w.calls("alone", "look_at_agent", json!({ "agent": "Plan" })).0.contains("That is you"));

    // What it brings in works for it, and is told what it needs.
    w.looks("alone");
    assert!(!w.calls("alone", "create_helper", part("Reader", json!({}))).1);
    let reader = members(&w.db, "alone").unwrap()[1].id.clone();
    let Reply::Context(told) = w.report(&reader, "SessionStart", json!({})) else { panic!("it is told about the folder") };
    assert!(!told.contains("see_all_work") && !tools(&reader).contains("see_all_work"));
}

/// Puts the project under Git, so that changes are counted from the lead's next task on.
fn has_git(w: &World) -> PathBuf {
    let project = w._dir.path().join("project");
    fs::write(project.join("a.txt"), "1\n").unwrap();
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    for arguments in [&["init", "-b", "main"][..], &["add", "."], &[&identity[..], &["commit", "-m", "first"]].concat()] {
        git::run(&project, arguments).unwrap();
    }
    project
}

#[test]
fn the_size_of_a_page_says_nothing_about_the_work_on_its_look() {
    let w = world();
    has_git(&w);
    w.ends(LEAD, "Done");
    w.says(LEAD, "Make the page beautiful");
    w.looks(LEAD);
    let page = |name: &str, role: &str| {
        let more = json!({ "role": role, "stakes": "ordinary", "files": ["a.txt: the whole page"] });
        w.calls(LEAD, "create_helper", part(name, more))
    };
    let (text, failed) = page("Tester", "tester");
    assert!(failed && text.contains("too small"), "{text}");
    let (text, failed) = page("Designer", "designer");
    assert!(!failed, "{text}");
}

#[test]
fn a_small_change_is_no_reason_for_a_second_agent() {
    let w = world();
    let project = has_git(&w);
    w.ends(LEAD, "Done");
    w.says(LEAD, "Fix the typo");
    w.looks(LEAD);
    fs::write(project.join("a.txt"), "2\n").unwrap();
    let ordinary = |name: &str, more: Value| {
        let mut part = part(name, json!({ "stakes": "ordinary" }));
        part.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        w.calls(LEAD, "create_helper", part)
    };
    for files in [json!([]), json!(["a.txt"]), json!(["a.txt: here", "./a.txt, there", "b.txt", "c.txt"])] {
        let (text, failed) = ordinary("Tester", json!({ "files": files }));
        assert!(failed && text.contains("too small"), "{text}");
    }
    let (text, failed) = ordinary("Tester", json!({ "stakes": "whatever" }));
    assert!(failed && text.contains("too small"), "{text}");

    // A part that is work by itself, a mistake that would be costly, what the person wants, and
    // work that has grown.
    let (text, failed) = ordinary("Writer", json!({ "files": ["b.txt", "c.txt", "d.txt"] }));
    assert!(!failed, "{text}");
    for (name, stakes) in [("Reviewer", "high"), ("DevOps", "asked_for")] {
        let (text, failed) = ordinary(name, json!({ "stakes": stakes }));
        assert!(!failed, "{text}");
    }
    fs::write(project.join("a.txt"), "2\n".repeat(80)).unwrap();
    let (text, failed) = ordinary("Tester", json!({}));
    assert!(!failed, "{text}");
}

#[test]
fn one_that_has_finished_is_not_woken_for_a_small_change() {
    let w = world();
    has_git(&w);
    let tester = w.helper("Tester");
    w.ends(LEAD, "Tester is at it");
    w.looks(&tester);
    w.ends(&tester, "All pass");
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "Done").0, Status::Completed);
    w.until("the helper's process is gone", || !w.runtime.is_connected(&tester));

    w.says(LEAD, "Fix another typo");
    w.looks(LEAD);
    let (text, failed) = w.writes(LEAD, "Tester", "Test that too", false);
    assert!(failed && text.contains("Tester has finished"), "{text}");
    let wanted = json!({ "to": "Tester", "text": "Test that too", "needs_answer": false, "worth": "asked_for" });
    let (text, failed) = w.calls(LEAD, "message_agent", wanted);
    assert!(!failed, "{text}");
    w.until("it is back", || w.runtime.is_connected(&tester));
    assert!(!w.writes(LEAD, "Tester", "And this", false).1, "it is here now");
}

#[test]
fn a_helper_gets_all_that_is_known_already() {
    let w = world();
    w.looks(LEAD);
    let (text, failed) = w.calls(LEAD, "create_helper", part("Tester", json!({ "files": [" "], "done": "" })));
    assert!(failed && text.ends_with("Add what is missing: files and done."), "{text}");
    w.helper("Tester");
    let told = w.messages().into_iter().find(|it| it.kind == Kind::Task).unwrap().text;
    assert_eq!(
        told,
        "Part of Tester\n\n**Begin with**\n- ./src/signin.js: signIn()\n\n**Decided already:** Five attempts\n\n\
         **How to check it:** npm test\n\n**Done when:** All tests pass"
    );
    let changed: Vec<Change> = (0..42).map(|at| Change::new(&format!("{at}.txt"), 3, 1)).collect();
    let part = Part { task: "Test it".into(), ..Part::default() };
    let whole = brief("Tester", "It changes", &part, &changed, &["Lead".into()]);
    assert!(whole.contains("as Crewisle counts it:\n- 0.txt (changed, +3 -1)\n"), "{whole}");
    assert!(whole.contains("- 39.txt (changed, +3 -1)\n- and 2 more\n\n# Working together"), "{whole}");
    assert!(!brief("Tester", "It changes", &part, &[], &["Lead".into()]).contains("so far"));
}

#[test]
fn helpers_run_on_a_model_of_their_own() {
    let w = world();
    let set = |patch: Value| settings::update(&w.db, patch.as_object().unwrap().clone()).unwrap();
    w.db.lock().unwrap().execute("UPDATE agents SET model = 'opus', effort = 'high'", []).unwrap();
    let runs_on = |name: &str| {
        let agent = agents::get(&w.db, &w.helper(name)).unwrap();
        (agent.model, agent.effort.map(|effort| effort.as_str()))
    };
    assert_eq!(runs_on("Tester"), (Some("sonnet".into()), Some("high")));
    set(json!({ "helperModel": null }));
    assert_eq!(runs_on("Reviewer"), (Some("opus".into()), Some("high")), "the same as the lead");
}

#[test]
fn demanding_work_has_the_model_of_the_lead_until_another_is_chosen() {
    let w = world();
    w.db.lock().unwrap().execute("UPDATE agents SET model = 'opus' WHERE id = ?1", [LEAD]).unwrap();
    w.looks(LEAD);
    let model = |name: &str, role: &str| {
        let (text, failed) = w.calls(LEAD, "create_helper", part(name, json!({ "role": role })));
        assert!(!failed, "{text}");
        members(&w.db, LEAD).unwrap().into_iter().find(|it| it.name == name).unwrap().model
    };
    assert_eq!(model("Tester", "tester").as_deref(), Some("sonnet"));
    assert_eq!(model("Designer", "designer").as_deref(), Some("opus"));
    settings::update(&w.db, json!({ "demandingHelperModel": "haiku" }).as_object().unwrap().clone()).unwrap();
    assert_eq!(model("Security", "security").as_deref(), Some("haiku"));
}

#[test]
fn helpers_have_english_names_whatever_language_the_task_is_in() {
    let w = world();
    w.looks(LEAD);
    let bring = |name: &str, role: &str| w.calls(LEAD, "create_helper", part(name, json!({ "role": role })));
    let (text, failed) = bring("დიზაინერი", "designer");
    assert!(!failed && text.starts_with("Designer is at work"), "{text}");
    let (text, failed) = bring("მეორე დიზაინერი", "designer");
    assert!(failed && text.starts_with("Designer is in your team already"), "{text}");
    let (text, failed) = bring("თარჯიმანი", "other");
    assert!(failed && text.contains("English name"), "{text}");
    assert!(!bring("Translator", "other").1);
}

#[test]
fn whoever_is_brought_in_is_told_how_its_work_is_done() {
    let told = |role: &str| {
        let part = tools::call(&json!({ "name": "create_helper", "arguments": part("Someone", json!({ "role": role })) }));
        let Some(tools::Call::BringIn { part, .. }) = part else { panic!("this brings someone in") };
        brief("Someone", "It is needed", &part, &[], &["Lead".into()])
    };
    for role in &roles::ROLES {
        let told = told(role.id);
        assert!(told.contains(role.how) && told.contains(&format!("# How a {} works", role.id)), "{told}");
    }
    assert!(!told(roles::OTHER).contains("# How a"));
}

#[test]
fn a_new_task_comes_with_the_question_who_it_is_for() {
    let w = world();
    let is_asked = |id: &str, words: &str| {
        let reply = w.report(id, "UserPromptSubmit", json!({ "prompt": words }));
        matches!(reply, Reply::Context(text) if text.contains(tools::CHOOSE))
    };
    assert!(is_asked(LEAD, "დახვეწე დიზაინი"), "in whatever language");
    assert!(is_asked(LEAD, "And review it"), "also in the middle of the work");
    assert!(!is_asked(LEAD, "/code-review high"), "the person has said how");
    assert!(!is_asked(LEAD, "Message through Crewisle from Tester:\n\nDone"), "only the person gives tasks");

    let tester = w.helper("Tester");
    assert!(!is_asked(&tester, "Test this too"), "it can't bring anyone in");
    w.calls(LEAD, "ask_person", json!({ "question": "Which color?" }));
    assert!(!is_asked(LEAD, "Blue"), "that is an answer");
    settings::update(&w.db, json!({ "helpers": false }).as_object().unwrap().clone()).unwrap();
    assert!(!is_asked(LEAD, "Improve the look"));
}

#[test]
fn a_task_is_not_done_while_an_agent_works_in_the_background() {
    let w = world();
    let ends = |id: &str, said: &str, tasks: Value| {
        w.report(id, "Stop", json!({ "last_assistant_message": said, "background_tasks": tasks }));
        w.state(id)
    };
    let server = json!({ "id": "1", "type": "shell", "status": "running", "description": "Dev server" });
    let review = json!({ "id": "2", "type": "subagent", "status": "running", "description": "/code-review high" });
    let waits = (Status::Running, "Waits for its background agent (/code-review high)".to_owned());
    assert_eq!(ends(LEAD, "The review goes on", json!([server, review])), waits);
    assert!(!w.events(LEAD).contains(&"agent.completed".into()), "nobody is told that it is done");
    assert_eq!(ends(LEAD, "It runs", json!([server])), (Status::Completed, "It runs".into()), "a server never ends");

    // The lead hears from a helper only what comes of it all, while a question is answered at once.
    w.says(LEAD, "Test it");
    let tester = w.helper("Tester");
    assert_eq!(ends(&tester, "Someone looks at it for me", json!([review])), waits);
    assert!(!w.talk().iter().any(|it| it.contains(" report ")), "{:#?}", w.talk());
    assert!(!w.writes(LEAD, "Tester", "Which port?", true).1);
    w.reads(&tester);
    assert_eq!(ends(&tester, "8080", json!([review])), waits);
    assert_eq!(w.talk().last().unwrap(), "Tester > Lead answer 8080");
    assert_eq!(w.ends(&tester, "All 12 pass").0, Status::Completed);
    assert_eq!(w.talk().last().unwrap(), "Tester > Lead report All 12 pass");
}

#[test]
fn the_person_is_asked_before_a_task_uses_much_more() {
    let w = world();
    let used = |id: &str, percent: f64| {
        let limits = json!({ "five_hour": { "used_percentage": percent, "resets_at": 4_102_444_800_i64 } });
        w.runtime.status(&w.runtime.session(id).unwrap(), &json!({ "rate_limits": limits }));
    };
    used(LEAD, 40.0);
    let tester = w.helper("Tester");
    used(&tester, 54.0);
    assert!(!w.brings_in("DevOps").1, "14% are fine");
    used(&tester, 56.0);
    let (text, failed) = w.brings_in("Reviewer");
    assert!(failed && text.starts_with("Not yet"), "{text}");
    assert!(!members(&w.db, LEAD).unwrap().iter().any(|agent| agent.name == "Reviewer"));
    let question = w.messages().pop().unwrap();
    assert!(question.text.starts_with("This has used 16% of the account's current limit"), "{}", question.text);
    assert_eq!((question.options.as_slice(), question.is_open), (MAY.map(String::from).as_slice(), true));
    assert!(w.brings_in("Reviewer").0.contains("not answered your last question"), "it is asked once");

    w.runtime.choose(question.id, 0).unwrap();
    used(LEAD, 57.0);
    assert!(!w.brings_in("Reviewer").1, "it counts from the answer");
    used(LEAD, 80.0);
    settings::update(&w.db, json!({ "teamBudget": null }).as_object().unwrap().clone()).unwrap();
    assert!(!w.brings_in("Writer").1, "nobody has to ask");
}

#[test]
fn what_agents_ask_each_other_finds_its_answer() {
    let w = world();
    let (tester, devops) = (w.helper("Tester"), w.helper("DevOps"));
    let (text, failed) = w.writes(&tester, "Nobody", "Hi", false);
    assert!(failed && text.contains("Lead and DevOps"), "{text}");
    w.writes(&tester, "DevOps", "Which port is it?", true);
    assert_eq!(w.ends(&tester, "I asked DevOps"), (Status::Running, "Waits for DevOps".into()));
    assert!(!w.talk().iter().any(|it| it.contains("report")), "it is not done, so the lead hears nothing");
    w.reads(&devops);
    w.ends(&devops, "Port 8080. The pipeline is ready");
    let talk = w.talk();
    assert_eq!(talk[talk.len() - 2..], ["DevOps > Lead report Port 8080. The pipeline is ready", "DevOps > Tester answer Port 8080. The pipeline is ready"]);
    w.reads(&tester);
    assert_eq!(w.ends(&tester, "Tested").0, Status::Completed);
    assert_eq!(w.talk().last().unwrap(), "Tester > Lead report Tested");
}

/// The answer is typed in as the one who asked ends its turn, so it can't have been in its last words.
#[test]
fn an_answer_that_is_not_read_yet_leaves_the_work_open() {
    let w = world();
    let (tester, devops) = (w.helper("Tester"), w.helper("DevOps"));
    w.writes(&tester, "DevOps", "Which port is it?", true);
    w.reads(&devops);
    w.writes(&devops, "Tester", "Port 8080", false);
    w.is_told(&tester);
    assert_eq!(w.ends(&tester, "I test it once I know the port"), (Status::Running, "Has a message to read".into()));
    w.calls(&devops, "ask_person", json!({ "question": "Deploy it?" }));
    w.runtime.answer(w.messages().last().unwrap().id, "Yes").unwrap();
    w.is_told(&devops);
    assert_eq!(w.ends(&devops, "I go on once I know that"), (Status::Running, "Has a message to read".into()));
    assert!(!w.talk().iter().any(|it| it.contains("report")), "{:#?}", w.talk());
    w.ends(LEAD, "They are at it");
    assert_eq!(w.state(LEAD), (Status::Running, "Waits for Tester and DevOps".into()));

    w.looks(&tester);
    assert_eq!(w.ends(&tester, "Tested").0, Status::Completed);
    w.looks(&devops);
    assert_eq!(w.ends(&devops, "Deployed").0, Status::Completed);
    let reports: Vec<_> = w.talk().into_iter().filter(|it| it.contains("report")).collect();
    assert_eq!(reports, ["Tester > Lead report Tested", "DevOps > Lead report Deployed"]);
    assert!(!w.talk().contains(&"DevOps > person note Deployed".into()), "an answer does not make it say everything twice");
}

#[test]
fn the_talk_begins_with_the_task_whatever_was_asked_before() {
    let w = world();
    // Here both would happen in the same millisecond.
    w.db.lock().unwrap().execute("UPDATE tasks SET created_at = '2026-01-01T10:00:00.000Z'", []).unwrap();
    w.calls(LEAD, "ask_person", json!({ "question": "Which font?" }));
    w.runtime.answer(w.messages()[0].id, "Any").unwrap();
    w.reads(LEAD);
    w.helper("Tester");
    assert_eq!(w.talk()[..3], ["person > Lead note Change the sign-in", "Lead > person question Which font?", "person > Lead answer Any"]);
}

#[test]
fn a_helper_that_asks_the_lead_is_not_done_either() {
    let w = world();
    let tester = w.helper("Tester");
    w.ends(LEAD, "Tester is at it");
    w.writes(&tester, "Lead", "Is that intended?", true);
    assert_eq!(w.ends(&tester, "I wait for the lead"), (Status::Running, "Waits for Lead".into()));
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "No, it is fixed now"), (Status::Running, "Waits for Tester".into()));
    w.reads(&tester);
    assert_eq!(w.ends(&tester, "Then it holds").0, Status::Completed);
    let talk = w.talk();
    assert_eq!(talk[talk.len() - 2..], ["Lead > Tester answer No, it is fixed now", "Tester > Lead report Then it holds"]);
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "Done").0, Status::Completed);
}

#[test]
fn two_that_wait_for_each_other_do_not_wait_forever() {
    let w = world();
    let (tester, devops) = (w.helper("Tester"), w.helper("DevOps"));
    w.writes(&tester, "DevOps", "Is it up?", true);
    w.writes(&devops, "Tester", "Is it tested?", true);
    w.reads(&devops);
    w.reads(&tester);
    w.ends(&tester, "Not yet");
    w.reads(&devops);
    w.ends(&devops, "It is up");
    w.reads(&tester);
    assert_eq!(w.ends(&tester, "Tested").0, Status::Completed);
    assert_eq!(w.state(&devops).0, Status::Completed);
    assert_eq!(w.talk().iter().filter(|it| it.contains("> Lead report")).count(), 2);
}

#[test]
fn helpers_that_get_nowhere_ask_the_lead_and_then_the_person() {
    let w = world();
    let (tester, devops) = (w.helper("Tester"), w.helper("DevOps"));
    for round in 0..3 {
        assert!(!w.writes(&tester, "DevOps", &format!("No, {round}"), false).1);
        assert!(!w.writes(&devops, "Tester", &format!("Yes, {round}"), false).1);
    }
    let (text, failed) = w.writes(&tester, "DevOps", "No, 1", false);
    assert!(failed && text.contains("exactly this before"));
    let (text, failed) = w.writes(&tester, "DevOps", "No again", false);
    assert!(!failed && text.contains("the lead was asked to decide"), "{text}");
    assert!(w.talk().last().unwrap().starts_with("Tester > Lead question DevOps and I have written each other 6 messages"));
    w.writes(LEAD, "Tester", "DevOps is right", false);
    assert!(w.talk().last().unwrap().starts_with("Lead > Tester answer"));
    assert!(w.writes(&tester, "DevOps", "Fine", false).0.starts_with("Sent"), "the lead has decided");

    // The lead can't go on like that either.
    let mut round = 0;
    while !store::is_held(&w.db, LEAD).unwrap() {
        round += 1;
        assert!(round < 20, "someone has to stop them");
        w.writes(LEAD, "DevOps", &format!("Do it, {round}"), false);
        w.writes(&devops, "Lead", &format!("I can't, {round}"), false);
    }
    assert!(w.question(LEAD).unwrap().starts_with("Lead and DevOps have written each other 12 messages"));
    assert_eq!(w.messages().iter().find(|it| it.sender == "crewisle").unwrap().options, [GO_ON, STOP]);
    let sent = w.messages().len();
    assert!(w.writes(&tester, "Lead", "By the way", false).0.contains("The person was asked"));
    assert_eq!(w.messages().len(), sent + 1, "it is kept");
    thread::sleep(Duration::from_millis(300));
    assert!(!w.messages().last().unwrap().is_delivered, "and read only once the person has answered");
    assert_eq!(w.ends(LEAD, "I wait"), (Status::WaitingInput, w.question(LEAD).unwrap()));

    let id = w.messages().iter().find(|it| it.sender == "crewisle").unwrap().id;
    w.runtime.answer(id, GO_ON).unwrap();
    assert!(w.runtime.answer(id, GO_ON).is_err(), "it is answered once");
    assert!(w.question(LEAD).is_none());
    w.reads(LEAD);
    assert!(w.writes(LEAD, "DevOps", "Then leave it", false).0.starts_with("Sent"), "it is counted anew");
}

#[test]
fn a_team_is_stopped_with_its_lead() {
    let w = world();
    let tester = w.helper("Tester");
    store::add(&w.db, LEAD, &New::new(Kind::Question, Party::Crewisle, Party::Person, "Go on?")).unwrap();
    w.runtime.answer(w.messages().last().unwrap().id, STOP).unwrap();
    w.until("all are gone", || !w.runtime.is_connected(LEAD) && !w.runtime.is_connected(&tester));
    assert!(w.messages().iter().all(|it| !it.is_open && it.is_delivered), "nobody waits any more");
    thread::sleep(Duration::from_millis(300));
    assert!(!w.runtime.is_connected(LEAD), "and nothing starts it again");
    let (text, failed) = {
        super::super::start(&w.db, &w.runtime, LEAD, false, None).unwrap();
        w.report(LEAD, "SessionStart", json!({}));
        w.writes(LEAD, "Tester", "Go on", false)
    };
    assert!(failed && text.contains("The person has stopped Tester"), "{text}");
}

impl World {
    fn names(&self) -> Vec<String> {
        members(&self.db, LEAD).unwrap().into_iter().map(|agent| agent.name).collect()
    }

    /// The lead goes on in another conversation, as the person has chosen in its terminal.
    fn turns(&self, source: &str, conversation: &str) {
        self.report(LEAD, "SessionStart", json!({ "source": source, "session_id": conversation }));
    }

    /// The person writes to the lead there, and it is told this along with that.
    fn says_in(&self, conversation: &str, words: &str) -> String {
        match self.report(LEAD, "UserPromptSubmit", json!({ "prompt": words, "session_id": conversation })) {
            Reply::Context(told) => told,
            _ => String::new(),
        }
    }
}

#[test]
fn a_new_conversation_of_the_lead_begins_without_the_team_of_the_one_before() {
    let w = world();
    let tester = w.helper("Tester");
    w.writes(&tester, "Lead", "Which one?", true);
    let before = w.talk();
    super::super::start_anew(&w.db, &w.runtime, LEAD).unwrap();
    assert!(w.runtime.is_connected(LEAD) && !w.runtime.is_connected(&tester));
    assert_eq!((w.names(), w.talk()), (vec!["Backend".into()], vec![]));
    w.turns("startup", "second");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(lock(&w.runtime.session(LEAD).unwrap().live).unread, None, "nothing from before is typed for the lead");
    let told = w.says_in("second", "Now the sign-up");
    assert!(!told.contains("Your team from before") && w.talk().is_empty(), "it works alone: {told}");
    assert!(w.writes(LEAD, "Tester", "Test that too", true).0.contains("You work alone"));

    // Another one of the same name is someone else.
    let another = w.helper("Tester");
    assert_ne!(another, tester);
    assert_eq!(w.talk()[..2], ["person > Lead note Now the sign-up", "Lead > Tester created The behavior changes"]);

    // Nobody loses their work because the person looks at an earlier conversation.
    let second = w.talk();
    w.turns("resume", "c-lead");
    assert!(w.runtime.is_connected(&another) && w.talk() == second);
    w.ends(&another, "All pass");
    let second = w.talk();
    w.says_in("c-lead", "/usage");
    assert_eq!((w.names(), &members(&w.db, LEAD).unwrap()[1].id), (vec!["Backend".into(), "Tester".into()], &tester));
    assert_eq!(w.talk()[..before.len()], before);
    let before = w.talk();
    assert!(w.messages().iter().all(|it| !it.is_open && it.is_delivered), "nobody waits for anything from before");
    w.until("the others have ended", || !w.runtime.is_connected(&another));
    let told = w.says_in("c-lead", "Test that too");
    assert!(told.contains("Your team from before") && told.contains("Tester"), "{told}");
    assert!(w.writes(LEAD, "Tester", "Please test that", true).0.starts_with("Sent"));
    w.until("it goes on when it is needed", || w.runtime.is_connected(&tester));

    w.runtime.stop(&tester).unwrap();
    assert!(w.talk().len() > before.len());
    w.turns("resume", "second");
    assert_eq!((members(&w.db, LEAD).unwrap()[1].id.clone(), w.talk()), (another.clone(), second));
    super::super::remove(&w.db, &w.runtime, LEAD, false).unwrap();
    for id in [LEAD, &tester, &another] {
        assert!(agents::get(&w.db, id).is_err() && w.runtime.session(id).is_none(), "nobody is left behind");
    }
}

#[test]
fn clearing_the_terminal_of_the_lead_is_a_new_conversation_too() {
    let w = world();
    let tester = w.helper("Tester");
    w.ends(LEAD, "It is at it");
    w.turns("clear", "second");
    assert_eq!(w.names(), ["Backend", "Tester"], "it is still at work");
    w.says_in("second", "Now the sign-up");
    w.report(LEAD, "Stop", json!({ "session_id": "second", "last_assistant_message": "What about it?" }));
    assert_eq!(w.names(), ["Backend", "Tester"]);
    w.turns("resume", "c-lead");
    w.turns("compact", "c-lead");
    assert_eq!(w.names(), ["Backend", "Tester"], "it is the same conversation");
    w.ends(&tester, "All pass");
    w.reads(LEAD);
    w.ends(LEAD, "Done");
    w.turns("clear", "third");
    assert_eq!((w.names(), w.talk()), (vec!["Backend".into()], vec![]));
    w.says_in("third", "Now the sign-up");
    // It tells of the conversation only with the next words, as Codex can.
    w.says_in("c-lead", "Back to the sign-in");
    assert_eq!(w.names(), ["Backend", "Tester"]);
}

#[test]
fn a_new_conversation_can_bring_in_as_many_as_the_first() {
    let w = world();
    for number in 0..MAX_HELPERS {
        w.helper(&format!("Tester {number}"));
    }
    assert!(w.brings_in("One more").0.contains("is the most for one task"));
    super::super::start_anew(&w.db, &w.runtime, LEAD).unwrap();
    w.turns("startup", "second");
    w.says_in("second", "Now the sign-up");
    w.helper("Tester 0");
}

#[test]
fn a_helper_that_fails_or_is_stopped_leaves_nobody_waiting() {
    let w = world();
    let (tester, devops) = (w.helper("Tester"), w.helper("DevOps"));
    assert_eq!(w.ends(LEAD, "They are at it").1, "Waits for Tester and DevOps");
    w.report(&tester, "StopFailure", json!({ "error": "rate_limit", "last_assistant_message": "Limit reached" }));
    assert!(w.talk().last().unwrap().starts_with("crewisle > Lead note Tester has stopped with an error: Limit reached."));
    w.reads(LEAD);
    assert_eq!(w.ends(LEAD, "Then without it").1, "Waits for DevOps");
    w.runtime.stop(&devops).unwrap();
    w.reads(LEAD);
    assert!(w.talk().last().unwrap().starts_with("crewisle > Lead note DevOps was stopped."));
    assert_eq!(w.ends(LEAD, "Done alone").0, Status::Completed);
}

#[test]
fn the_person_is_asked_and_the_answer_goes_on_with_the_task() {
    let w = world();
    let asks = |question: &str| w.calls(LEAD, "ask_person", json!({ "question": question, "options": ["Red", " ", "Blue"] }));
    assert!(!asks("Which color?").1);
    assert_eq!(w.state(LEAD), (Status::WaitingInput, "Which color?".into()));
    assert!(asks("And which size?").1, "one after another");
    w.looks(LEAD);
    assert_eq!(w.question(LEAD).as_deref(), Some("Which color?"), "it goes on beside the question");
    assert_eq!(w.ends(LEAD, "I need the color"), (Status::WaitingInput, "Which color?".into()));
    assert!(!w.events(LEAD).contains(&"agent.completed".into()));

    let base = w.runtime.snapshots().base(LEAD);
    let question = w.messages().pop().unwrap();
    assert_eq!(question.options, ["Red", "Blue"]);
    assert!(w.runtime.answer(question.id, " ").is_err());
    assert_eq!(w.runtime.questions().unwrap()[LEAD].id, question.id);
    assert!(w.runtime.choose(question.id, 2).is_err());
    w.runtime.choose(question.id, 1).unwrap();
    assert!(w.question(LEAD).is_none() && w.runtime.questions().unwrap().is_empty());
    assert!(w.talk().contains(&"person > Lead answer Blue".into()));
    w.reads(LEAD);
    assert_eq!(w.runtime.snapshots().base(LEAD), base, "it is the same task");
    assert_eq!(w.ends(LEAD, "It is blue").0, Status::Completed);

    // The person can also just write to it.
    w.says(LEAD, "Another thing");
    asks("Which font?");
    w.ends(LEAD, "I need the font");
    w.says(LEAD, "Any");
    assert!(w.question(LEAD).is_none() && store::asks_person(&w.db, LEAD, LEAD).unwrap().is_empty());
    assert_eq!(w.talk()[2..], ["Lead > person question Which font?", "person > Lead answer Any"]);
    assert_eq!(w.ends(LEAD, "Done").0, Status::Completed);
}

#[test]
fn what_the_person_writes_to_everyone_is_kept_once() {
    let w = world();
    let tester = w.helper("Tester");
    tell(&w.db, &w.runtime, LEAD, "Use tabs", &[]).unwrap();
    w.says(LEAD, "Use tabs");
    w.says(&tester, "Use tabs");
    assert_eq!(w.talk().iter().filter(|it| it.ends_with("Use tabs")).collect::<Vec<_>>(), ["person > team note Use tabs"]);
    w.says(&tester, "Only you");
    assert_eq!(w.talk().last().unwrap(), "person > Tester note Only you");
    w.used(&tester, "Read", json!({}));
    w.ends(&tester, "I will");
    assert_eq!(w.talk().last().unwrap(), "Tester > person note I will");
    w.runtime.stop(LEAD).unwrap();
    w.until("all are gone", || !w.runtime.is_connected(&tester));
    let before = w.messages().len();
    assert!(tell(&w.db, &w.runtime, LEAD, "Anyone?", &[]).is_err());
    assert_eq!(w.messages().len(), before);
}

#[test]
fn only_one_agent_changes_a_file_at_a_time() {
    let w = world();
    let tester = w.helper("Tester");
    let folder = w.runtime.session(LEAD).unwrap().cwd.clone();
    let file = json!({ "file_path": format!("{folder}/src/a.rs") });
    assert!(matches!(w.uses(LEAD, "Edit", file.clone()), Reply::Received));
    w.used(LEAD, "Edit", file.clone());
    let Reply::Deny(why) = w.uses(&tester, "Write", file.clone()) else { panic!("both would change it") };
    assert!(why.starts_with("Lead is changing src/a.rs right now"), "{why}");
    assert!(matches!(w.uses(&tester, "Read", file.clone()), Reply::Received));
    assert_eq!(store::files(&w.db, LEAD).unwrap(), HashMap::from([("src/a.rs".into(), LEAD.into())]));

    w.ends(LEAD, "Done with it");
    assert!(matches!(w.uses(&tester, "Write", file.clone()), Reply::Received));
    w.used(&tester, "Write", file.clone());
    assert_eq!(store::files(&w.db, LEAD).unwrap(), HashMap::from([("src/a.rs".into(), tester.clone())]));
    assert!(matches!(w.uses(LEAD, "Edit", file), Reply::Deny(_)));
}

#[test]
fn what_never_works_ends_with_a_question() {
    let w = world();
    let test = json!({ "command": "npm test" });
    let fails = |id: &str| {
        let refused = w.uses(id, "Bash", test.clone());
        w.report(id, "PostToolUseFailure", json!({ "tool_name": "Bash", "tool_input": test, "error": "Exit code 1" }));
        matches!(refused, Reply::Deny(_))
    };
    assert_eq!((0..11).filter(|_| fails(LEAD)).count(), 1);
    assert_eq!(w.ends(LEAD, "I tried it ten times"), (Status::WaitingInput, w.question(LEAD).unwrap()));
    assert_eq!(w.question(LEAD).unwrap(), "Could not get any further. This never worked: Command: npm test");
    w.says(LEAD, "Install it first");
    assert!(!fails(LEAD), "another try can make sense now");
    assert_eq!(w.ends(LEAD, "It works").0, Status::Completed);
}

#[test]
fn words_that_arrive_at_the_end_of_a_turn_begin_another() {
    let w = world();
    w.says(LEAD, "And another thing");
    assert_eq!(w.ends(LEAD, "The first is done"), (Status::Running, "Has a message to read".into()));
    assert_eq!(w.ends(LEAD, "Both are done"), (Status::Completed, "Both are done".into()));

    // If it had read them in time after all, no other turn comes.
    w.says(LEAD, "Go on");
    w.says(LEAD, "And that");
    assert_eq!(w.ends(LEAD, "All of it").0, Status::Running);
    w.until("it is taken as the end", || w.state(LEAD) == (Status::Completed, "All of it".into()));
}

#[test]
fn removing_a_lead_removes_its_helpers() {
    let w = world();
    let tester = w.helper("Tester");
    super::super::remove(&w.db, &w.runtime, &tester, false).unwrap();
    assert!(w.talk().iter().any(|it| it.starts_with("Lead > Tester task")), "what was said stays");
    w.helper("Reviewer");
    super::super::remove(&w.db, &w.runtime, LEAD, false).unwrap();
    assert!(agents::list(&w.db).unwrap().is_empty() && w.messages().is_empty());
}
