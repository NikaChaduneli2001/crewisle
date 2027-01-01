//! The same for the real, interactive Codex. Its models call tools from a script that they
//! write, so the local server does that too.
//!
//! `npm run test:codex`, with `codex` installed, or `CREWISLE_TEST_CODEX` naming another one.

use std::{env, fs, path::Path, thread, time::Duration};

use axum::{
    extract::State,
    http::{header::CONTENT_TYPE, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};

use super::{
    live_tests::{answers_without_an_agent, begins_anew_and_goes_back, decision, has_tools, next_step, runtime_refuses_text, sees_what_others_did, starts_a_server, stays_in_its_own_folder, tells_how_far_it_is, Sent, Step, World},
    *,
};
use crate::environment;

/// Answers the newest instruction. `RUN<command>` runs one, and `OUT<command>` outside of the
/// sandbox. `PATCH<file>` changes a file, `ASK<question>` asks in passing, and `SLOW<>` thinks
/// for a long time. `NOTE<kind|title|note|said>` remembers something. `DROP<n>` is answered only
/// after it failed n times, and `LIMIT<>` never. What `script` returns is carried out step by step.
/// Anything else, and every result, gets "All done.".
async fn responses(State(sent): State<Sent>, Json(body): Json<Value>) -> Response {
    let text = body["input"].to_string();
    let drops = text.split("DROP<").nth(1).and_then(|rest| rest.split('>').next()?.parse().ok());
    let before = {
        let mut sent = sent.lock().unwrap();
        sent.push(body.clone());
        sent.iter().filter(|body| has_tools(body) && body["input"].to_string().contains("DROP<")).count()
    };
    if has_tools(&body) && drops.is_some_and(|drops| before <= drops) {
        return (StatusCode::INTERNAL_SERVER_ERROR, "{}").into_response();
    }
    if has_tools(&body) && text.contains("LIMIT<") {
        let error = json!({ "error": { "type": "usage_limit_reached", "message": "Used up", "plan_type": "plus", "resets_in_seconds": 3600 } });
        return (StatusCode::TOO_MANY_REQUESTS, Json(error)).into_response();
    }

    let message = |text: &str| {
        json!({ "type": "message", "id": "m", "role": "assistant", "content": [{ "type": "output_text", "text": text }] })
    };
    let newest = ["RUN<", "OUT<", "PATCH<", "ASK<", "SLOW<", "NOTE<", "SAY<"].iter().filter_map(|word| Some((text.rfind(word)?, *word))).max();
    let newest = newest.filter(|(at, _)| has_tools(&body) && !text[*at..].contains("_call_output"));
    let told = body["input"].as_array().into_iter().flatten().filter_map(|item| {
        let is_result = item["type"].as_str().is_some_and(|kind| kind.ends_with("_call_output"));
        let words = item["content"].as_array().filter(|_| item["role"] == "user").into_iter().flatten();
        let words = words.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n");
        if is_result { Some(None) } else { Some(Some(words)).filter(|words| words != &Some(String::new())) }
    });
    let step = next_step(told.collect()).filter(|_| has_tools(&body));
    let item = if body["text"]["format"]["schema"].to_string().contains("outcome") {
        // Codex's reviewer judges what goes beyond the sandbox.
        message(&json!({ "risk_level": "low", "user_authorization": "high", "outcome": "allow", "rationale": "Fine." }).to_string())
    } else if let Some(step) = step {
        let script = match &step {
            Step::Run(command) => format!("await tools.exec_command({})", json!({ "cmd": command })),
            Step::Edit(path, text) => {
                let patch = format!("*** Begin Patch\n*** Add File: {path}\n+{text}\n*** End Patch");
                format!("await tools.apply_patch({})", json!(patch))
            }
            Step::Agent(..) => unreachable!("only Claude Code is told to do that"),
            Step::Tool(tool, input) => format!("await tools.{tool}({input})"),
            Step::Crew(tool, input) => format!("await tools.mcp__crewisle__{tool}({input})"),
            Step::Think(time) => {
                let time = *time;
                let _ = tauri::async_runtime::spawn_blocking(move || thread::sleep(time)).await;
                String::new()
            }
            Step::Say(_) => String::new(),
        };
        let id = Uuid::new_v4().simple().to_string();
        match (script.is_empty(), step) {
            (true, Step::Say(text)) => message(text),
            (true, _) => message("All done."),
            _ => json!({ "type": "custom_tool_call", "id": format!("c_{id}"), "call_id": id, "name": "exec", "input": format!("text({script});") }),
        }
    } else if let Some((at, word)) = newest.filter(|(_, word)| *word != "SAY<") {
        let argument = text[at + word.len()..].split('>').next().unwrap_or_default();
        let mut direct = None;
        let script = match word {
            "RUN<" => format!("await tools.exec_command({})", json!({ "cmd": argument })),
            "OUT<" => {
                let outside = json!({ "cmd": argument, "sandbox_permissions": "require_escalated", "justification": "Needs more" });
                format!("await tools.exec_command({outside})")
            }
            "PATCH<" => {
                let patch = format!("*** Begin Patch\n*** Update File: {argument}\n@@\n-original\n+changed\n*** End Patch");
                format!("await tools.apply_patch({})", json!(patch))
            }
            "ASK<" => {
                let questions = json!({ "questions": [{ "title": argument, "options": ["Red", "Blue"] }] });
                direct = Some(json!({ "name": "request_user_input_async", "namespace": "functions", "arguments": questions.to_string() }));
                String::new()
            }
            "NOTE<" => {
                let parts: Vec<_> = argument.split('|').collect();
                let note = json!({ "kind": parts[0], "title": parts[1], "note": parts[2], "said": parts[3] });
                format!("await tools.mcp__crewisle__remember({note})")
            }
            _ => {
                let _ = tauri::async_runtime::spawn_blocking(|| thread::sleep(Duration::from_secs(15))).await;
                String::new()
            }
        };
        let id = Uuid::new_v4().simple().to_string();
        let mut call = direct.unwrap_or_else(|| json!({ "name": "exec", "input": format!("text({script});") }));
        call["type"] = json!(if call["input"].is_string() { "custom_tool_call" } else { "function_call" });
        call["id"] = json!(format!("c_{id}"));
        call["call_id"] = json!(id);
        call
    } else {
        message("All done.")
    };

    let id = Uuid::new_v4().to_string();
    let usage = json!({ "input_tokens": 10, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens": 5,
                        "output_tokens_details": { "reasoning_tokens": 0 }, "total_tokens": 15 });
    let events = [
        json!({ "type": "response.created", "response": { "id": id } }),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": item }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": item }),
        json!({ "type": "response.completed", "response": { "id": id, "usage": usage } }),
    ];
    let stream: String =
        events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect();
    let limits = [
        ("x-codex-primary-used-percent", "42"),
        ("x-codex-primary-window-minutes", "300"),
        ("x-codex-primary-reset-at", "4102444800"),
        ("x-codex-secondary-used-percent", "7"),
        ("x-codex-secondary-window-minutes", "10080"),
        ("x-codex-secondary-reset-at", "4102444800"),
    ];
    (limits, [(CONTENT_TYPE, "text/event-stream")], stream).into_response()
}

pub(super) fn world(trusted: bool) -> World {
    let start = |_| {
        let chosen = env::var_os("CREWISLE_TEST_CODEX").map(PathBuf::from);
        format!("exec '{}' \"$@\"\n", chosen.or_else(|| environment::find("codex")).expect("Codex is installed").display())
    };
    let account = |home: &Path, projects: [&str; 2], port: u16| {
        Provider::Codex.prepare(home).unwrap();
        let mut config = fs::read_to_string(home.join("config.toml")).unwrap();
        config += &format!(
            "model_provider = \"local\"\n[model_providers.local]\nname = \"local\"\nbase_url = \"http://127.0.0.1:{port}/v1\"\n\
             wire_api = \"responses\"\nrequires_openai_auth = false\nrequest_max_retries = 0\nstream_max_retries = 0\n"
        );
        for project in projects.iter().filter(|_| trusted) {
            config += &format!("[projects.{}]\ntrust_level = \"trusted\"\n", json!(project));
        }
        fs::write(home.join("config.toml"), config).unwrap();
    };
    World::new(Provider::Codex, |sent| Router::new().route("/v1/responses", post(responses)).with_state(sent), start, account)
}

fn permissions(w: &World, chosen: &str) {
    settings::update(&w.db, json!({ "permissions": chosen }).as_object().unwrap().clone()).unwrap();
}

fn told(w: &World, id: &str, task: &str) {
    w.assign(id, task);
    w.until(id, "it is told", || w.get(id).task.as_deref() == Some(task) && w.get(id).status != Status::Completed);
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_requests_are_decided_from_the_app() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<touch quiet.txt>");
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("quiet.txt").exists(), "the sandbox lets it change nothing unasked");

    told(&w, &id, "Please OUT<touch approved.txt>");
    let request = w.request(&id);
    assert_eq!((request.title.as_str(), request.detail.as_str()), ("Run a command", "touch approved.txt"));
    assert_eq!(request.reason.as_deref(), Some("Needs more"));
    assert!(runtime_refuses_text(&w, &id));
    assert!(!w.project.join("approved.txt").exists());
    w.runtime.decide(&request.id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("approved.txt").exists());

    told(&w, &id, "Now OUT<touch rejected.txt>\nas a second line");
    let request = w.request(&id);
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("rejected.txt").exists());

    told(&w, &id, "PATCH<a.txt>");
    let request = w.request(&id);
    assert_eq!(request.title, "Edit a.txt");
    assert!(request.detail.contains("-original\n+changed"));
    w.runtime.decide(&request.id, true, Via::Island).unwrap();
    w.until_status(&id, Status::Completed);
    assert_eq!(fs::read_to_string(w.project.join("a.txt")).unwrap(), "changed\n");
    assert_eq!(w.decisions(), [decision("approved", "approvals"), decision("rejected", "approvals"), decision("approved", "island")]);
    assert!(w.events().contains(&"file.edited Edit: a.txt".into()), "{:#?}", w.events());
    assert!(w.inferred().is_empty());
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_asks_only_before_destructive_commands_by_default() {
    let w = world(true);
    permissions(&w, "destructive");
    fs::create_dir(w.project.join("keep")).unwrap();
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<touch made.txt>");
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("made.txt").exists());
    let outside = w.project.parent().unwrap().join("outside.txt");
    told(&w, &id, &format!("OUT<touch '{}'>", outside.display()));
    w.until_status(&id, Status::Completed);
    assert!(outside.exists() && w.decisions().is_empty(), "Codex's own reviewer judged it: {:#?}", w.events());

    told(&w, &id, "RUN<cd . && rm -r keep>");
    let request = w.request(&id);
    assert_eq!((request.title.as_str(), request.detail.as_str()), ("Delete a folder", "cd . && rm -r keep"));
    assert!(w.project.join("keep").exists());
    w.runtime.decide(&request.id, false, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(w.project.join("keep").exists());

    let reviews = || w.sent.lock().unwrap().iter().filter(|body| body["text"]["format"].is_object()).count();
    let before = reviews();
    told(&w, &id, "OUT<rm -r keep>");
    w.runtime.decide(&w.request(&id).id, true, Via::App).unwrap();
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("keep").exists());
    assert_eq!(reviews(), before, "what the person allowed is not judged again");

    fs::create_dir_all(w.project.join("node_modules/a")).unwrap();
    told(&w, &id, "RUN<rm -rf node_modules>");
    w.until_status(&id, Status::Completed);
    assert!(!w.project.join("node_modules").exists());
    assert_eq!(w.decisions(), [decision("rejected", "approvals"), decision("approved", "approvals")]);
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_without_a_project_begins_at_once_and_stays_in_its_folder() {
    stays_in_its_own_folder(&world(false), |_| "Plan.md".into());
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_without_a_project_sees_what_others_did() {
    sees_what_others_did(&world(true));
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_is_interrupted_in_the_terminal() {
    let w = world(true);
    permissions(&w, "destructive");
    fs::create_dir(w.project.join("keep")).unwrap();
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "RUN<rm -r keep>");
    w.request(&id);
    w.press(&id, "\r");
    thread::sleep(Duration::from_secs(1));
    assert_eq!(w.runtime.approvals().len(), 1, "Return in the terminal says nothing about it");
    w.press(&id, "\x1b");
    w.until_status(&id, Status::WaitingInput);
    w.until(&id, "the request is gone", || w.runtime.approvals().is_empty());
    assert!(w.project.join("keep").exists());
    assert_eq!(w.decisions(), [decision("rejected", "terminal")]);

    told(&w, &id, "SLOW<>");
    w.press(&id, "\x1b");
    w.until(&id, "it is interrupted", || w.get(&id).activity.as_deref() == Some("Interrupted"));
    assert!(w.inferred().is_empty(), "Codex says so itself");
    told(&w, &id, "Go on SAY<>");
    w.until_status(&id, Status::Completed);
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_agents_run_side_by_side_and_resume() {
    let w = world(true);
    permissions(&w, "destructive");
    let (one, two) = (w.agent("a1", ExecutionMode::Worktree), w.agent("a2", ExecutionMode::Worktree));
    for id in [&one, &two] {
        w.assign(id, "RUN<echo $CODEX_HOME | tee account.txt>");
    }
    for id in [&one, &two] {
        w.until(id, "it asks or is done", || w.screen(id).contains("rust") || w.get(id).status == Status::Completed);
        if w.get(id).status != Status::Completed {
            assert!(runtime_refuses_text(&w, id), "text must not answer the trust question");
            w.press(id, "\r");
        }
        w.until_status(id, Status::Completed);
        assert!(w.scrolls_here(id));
    }
    let written = |id: &str| fs::read_to_string(w.get(id).worktree_path.unwrap().join("account.txt")).unwrap();
    assert!(written(&one).trim_end().ends_with("/a1"));
    assert!(written(&two).trim_end().ends_with("/a2"));
    assert!(!w.project.join("account.txt").exists());

    let conversation = w.get(&one).conversation.unwrap();
    w.runtime.stop(&one).unwrap();
    assert!(!w.get(&one).connected && w.get(&two).connected, "stopping one leaves the other");
    fs::remove_file(w.get(&one).worktree_path.unwrap().join("account.txt")).unwrap();
    start(&w.db, &w.runtime, &one, false, None).unwrap();
    w.until(&one, "it is ready", || w.get(&one).activity.as_deref() == Some("Ready for instructions"));
    thread::sleep(Duration::from_secs(1));
    assert!(!w.get(&one).worktree_path.unwrap().join("account.txt").exists(), "resuming repeats nothing");
    let sent = w.sent_for(&one, "Say hello");
    assert!(sent.contains("account.txt"), "the conversation goes on");
    assert_eq!(w.get(&one).conversation.unwrap(), conversation);
}

#[test]
#[ignore = "runs the real Codex"]
fn a_new_conversation_of_codex_leaves_the_old_one_to_go_back_to() {
    let w = world(true);
    begins_anew_and_goes_back(&w, &w.agent("a1", ExecutionMode::Shared));
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_tells_its_model_and_limits() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    let in_use = |model: &str, effort: Option<&str>| {
        w.until(&id, "what it runs on is known", || {
            let agent = w.get(&id);
            agent.model_in_use.as_deref() == Some(model) && agent.effort_in_use.as_deref() == effort
        });
    };
    store::set_model(&w.db, &id, Some("gpt-5.6-terra")).unwrap();
    store::set_effort(&w.db, &id, Some(Effort::Xhigh)).unwrap();
    let sent = w.sent_for(&id, "SAY<>");
    assert!(sent.contains("\"model\":\"gpt-5.6-terra\"") && sent.contains("\"effort\":\"xhigh\""), "{sent}");
    in_use("GPT-5.6 Terra", Some("xhigh"));
    let limits = || accounts::limits::all(&w.db).unwrap().remove("a1").unwrap_or_default();
    w.until(&id, "its limits are known", || limits().len() == 2);
    let used: Vec<_> = limits().into_iter().map(|limit| (limit.period, limit.used)).collect();
    assert_eq!(used, [("five_hour".into(), 42.0), ("seven_day".into(), 7.0)]);
    assert!(!accounts::limits::all(&w.db).unwrap().contains_key("a2"));

    store::set_model(&w.db, &id, Some("gpt-5.6-sol")).unwrap();
    assert!(w.get(&id).choice_waits, "it keeps its model until it is restarted");
    w.runtime.stop(&id).unwrap();
    assert!(w.sent_for(&id, "Again SAY<>").contains("\"model\":\"gpt-5.6-sol\""));
    in_use("GPT-5.6 Sol", Some("xhigh"));

    // Back to the account's default, its own setting first.
    let account = w.get(&id).config_dir.join("config.toml");
    let config = fs::read_to_string(&account).unwrap();
    fs::write(&account, format!("model = \"gpt-5.6-luna\"\n{config}")).unwrap();
    store::set_model(&w.db, &id, None).unwrap();
    store::set_effort(&w.db, &id, None).unwrap();
    w.runtime.stop(&id).unwrap();
    assert!(w.sent_for(&id, "And again SAY<>").contains("\"model\":\"gpt-5.6-luna\""));
    in_use("GPT-5.6 Luna", Some("medium"));
}

#[test]
#[ignore = "runs the real Codex"]
fn attached_files_reach_codex() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    let desk = w.project.parent().unwrap().join("Desk top");
    fs::create_dir(&desk).unwrap();
    attachments::tests::picture(&desk.join("Shot 1.png"), 60, 40);
    fs::write(desk.join("notes.txt"), "SECRETWORD").unwrap();
    let files = [desk.join("Shot 1.png"), desk.join("notes.txt")].map(|path| w.hold(&path));
    assign(&w.db, &w.runtime, &id, "What is this? SAY<>", &files).unwrap();
    w.until_status(&id, Status::Completed);
    let main = || w.sent.lock().unwrap().iter().rfind(|body| has_tools(body)).unwrap().to_string();
    assert_eq!(main().matches("data:image/png").count(), 1);
    assert!(main().contains("notes.txt") && main().contains("copies that are deleted when this session ends"));
    assert_eq!(w.get(&id).task.unwrap(), "What is this? SAY<>", "the files are no part of the task");

    // The same while it runs, and with a file it may read without asking.
    attachments::tests::picture(&w.project.join("b.png"), 60, 40);
    let more = [w.project.join("b.png"), desk.join("notes.txt")].map(|path| w.hold(&path));
    let copy = w.runtime.attachments().folder(&id).join("notes.txt");
    let again = format!("{}\nRUN<cat '{}'>", "A long task.\n".repeat(30), copy.display());
    assign(&w.db, &w.runtime, &id, &again, &more).unwrap();
    w.until(&id, "it is told", || w.get(&id).task.as_deref() == Some(again.trim()));
    w.until_status(&id, Status::Completed);
    assert_eq!(main().matches("data:image/png").count(), 2);
    assert!(main().contains("SECRETWORD") && w.decisions().is_empty());

    // Into its prompt, for the person to write on.
    let typed = [w.project.join("b.png"), w.project.join("a.txt")].map(|path| w.hold(&path));
    let given = w.runtime.attachments().give(&typed, &id, &w.project).unwrap();
    w.runtime.type_files(&id, &given).unwrap();
    w.press(&id, "and this SAY<>");
    w.press(&id, "\r");
    w.until(&id, "it is told", || w.get(&id).task.is_some_and(|task| task.contains("and this SAY<>")));
    w.until_status(&id, Status::Completed);
    assert_eq!(main().matches("data:image/png").count(), 3);
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_goes_on_after_a_lost_connection_but_not_past_its_limit() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, "DROP<2>");
    w.until_status(&id, Status::Completed);
    let events = w.events();
    let count = |kind: &str| events.iter().filter(|event| event.starts_with(kind)).count();
    assert_eq!((count("agent.retrying"), count("agent.retried"), count("agent.error")), (2, 2, 0), "{events:#?}");
    assert_eq!(w.get(&id).task.unwrap(), "DROP<2>");

    let id = w.agent("a2", ExecutionMode::Shared);
    w.assign(&id, "LIMIT<>");
    w.until_status(&id, Status::Failed);
    let activity = w.get(&id).activity.unwrap();
    assert!(activity.contains("usage limit"), "{activity}");
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(w.get(&id).status, Status::Failed);
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_uses_the_same_memory() {
    let w = world(true);
    let one = w.agent("a1", ExecutionMode::Shared);
    let first = w.sent_for(&one, "Always answer in Georgian! NOTE<communication|Georgian|Wants answers in Georgian.|always answer in georgian>");
    assert!(!first.contains("# Memory\\n"), "nothing is remembered yet");
    assert!(w.runtime.approvals().is_empty() && w.decisions().is_empty(), "remembering needs no permission");
    assert!(w.events().iter().any(|event| event.starts_with("memory.changed")), "{:#?}", w.events());

    let two = w.agent("a2", ExecutionMode::Shared);
    let told = w.sent_for(&two, "SAY<>");
    assert!(told.contains("Georgian: Wants answers in Georgian."), "{told}");
    w.sent_for(&two, "NOTE<known_issue|Slow start|Takes a minute.|>");
    let told = w.sent_for(&one, "SAY<>");
    assert!(told.contains("has changed") && told.contains("Takes a minute."));
}

#[test]
#[ignore = "runs the real Codex"]
fn a_question_of_codex_in_passing_waits_for_the_person() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    start(&w.db, &w.runtime, &id, false, None).unwrap();
    w.until(&id, "it is ready", || w.get(&id).activity.as_deref() == Some("Ready for instructions"));
    assert!(!w.get(&id).can_resume, "nothing was said yet");
    let first = w.sent_for(&id, "SAY<>");
    if !first.contains("request_user_input_async") {
        return eprintln!("This version of Codex does not ask in passing");
    }
    told(&w, &id, "ASK<Which color?>");
    w.until_status(&id, Status::WaitingInput);
    assert_eq!(w.get(&id).activity.as_deref(), Some("Question: Which color?"));
    assert_eq!(w.get(&id).question, w.get(&id).activity);
    told(&w, &id, "Blue SAY<>");
    w.until_status(&id, Status::Completed);
    assert!(w.get(&id).question.is_none() && w.get(&id).waiting_since.is_none());
}

#[test]
#[ignore = "runs the real Codex"]
fn a_server_that_codex_started_is_known_as_its_own() {
    let w = world(true);
    let id = w.agent("a1", ExecutionMode::Shared);
    // Its sandbox lets nothing listen, and it ends what a command leaves behind.
    starts_a_server(&w, &id, |command| format!("OUT<{command}>"), false);
}

#[test]
#[ignore = "runs the real Codex"]
fn the_plan_of_codex_and_the_place_of_writing_are_known() {
    tells_how_far_it_is(&world(true), |_| {
        let plan = |one: &str, two: &str| json!({ "plan": [{ "step": "Read it", "status": one }, { "step": "Change it", "status": two }] });
        vec![
            Step::Tool("update_plan", plan("in_progress", "pending")),
            Step::Tool("apply_patch", json!("*** Begin Patch\n*** Update File: a.txt\n@@\n four\n-five\n+FIVE\n six\n*** End Patch")),
            Step::Tool("update_plan", plan("completed", "completed")),
        ]
    });
}

#[test]
#[ignore = "runs the real Codex"]
fn codex_answers_a_question_without_an_agent() {
    answers_without_an_agent(&world(true), Provider::Codex);
}
