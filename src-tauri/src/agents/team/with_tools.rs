//! Teams of the real Claude Code and Codex, whose models are replaced by local ones that take the
//! steps that a test tells them. See `agents/live_tests.rs`, where the stand-ins are.

use std::fs;

use super::*;
use crate::{
    agents::{
        codex_tests as with_codex,
        live_tests::{self as with_claude, script, Step, World},
        store::Status,
        Agent,
    },
    settings::ExecutionMode,
};
use Step::{Crew, Edit, Run, Say, Think};

fn looks() -> Step {
    Run("cat a.txt".into())
}

fn brings_in(name: &str, task: &str) -> Step {
    let part = json!({
        "role": "other", "name": name, "why": format!("It needs {name}"), "task": task, "files": ["a.txt: all of it"], "decided": "Nothing yet",
        "check": "cat a.txt", "done": "It holds", "stakes": "high",
    });
    Crew("create_helper", part)
}

fn writes(to: &str, text: &str, needs_answer: bool) -> Step {
    Crew("message_agent", json!({ "to": to, "text": text, "needs_answer": needs_answer, "worth": "large" }))
}

fn may_do_all(w: &World) {
    settings::update(&w.db, json!({ "permissions": "destructive" }).as_object().unwrap().clone()).unwrap();
}

fn lead(w: &World, steps: Vec<Step>) -> String {
    may_do_all(w);
    let id = w.agent("a1", ExecutionMode::Shared);
    w.assign(&id, &format!("Change it\n{}", script(steps)));
    id
}

fn helper(w: &World, lead: &str, name: &str) -> Agent {
    let find = || members(&w.db, lead).unwrap().into_iter().find(|agent| agent.name == name && agent.lead_id.is_some());
    w.until(lead, &format!("{name} is there"), || find().is_some());
    w.get(&find().unwrap().id)
}

/// The messages as `sender > recipient kind first line`.
fn talk(w: &World, lead: &str) -> Vec<String> {
    let name = |party: &str, name: &Option<String>| if party == "agent" { name.clone().unwrap() } else { party.to_owned() };
    let messages = store::list(&w.db, lead).unwrap().into_iter().map(|it| {
        let (from, to) = (name(&it.sender, &it.sender_name), name(&it.recipient, &it.recipient_name));
        format!("{from} > {to} {} {}", it.kind.as_str(), it.text.lines().next().unwrap())
    });
    messages.collect()
}

fn count(w: &World, event: &str) -> usize {
    w.events().iter().filter(|it| it.starts_with(event)).count()
}

/// What was sent to the model for a request that holds these words.
fn sent(w: &World, words: &str) -> String {
    let sent = w.sent.lock().unwrap();
    sent.iter().rev().map(Value::to_string).find(|body| body.contains(words)).unwrap_or_default()
}

// A script that is over ends every later turn with its last words again.

/// The lead brings in a tester, ends its turn, and is woken by the report.
fn works_as_a_team(w: World) {
    let part = script(vec![Run("cat a.txt && echo tested > tested.txt".into()), Say("It holds, 3 checks")]);
    let id = lead(&w, vec![looks(), brings_in("Tester", &format!("Test it\n{part}")), Say("Tester is at it")]);
    let tester = helper(&w, &id, "Tester");
    w.until(&id, "the team is done", || w.get(&id).status == Status::Completed);
    assert!(w.project.join("tested.txt").exists());
    assert_eq!(
        talk(&w, &id),
        [
            "person > Lead note Change it",
            "Lead > Tester created It needs Tester",
            "Lead > Tester task Test it",
            "Lead > person note Tester is at it",
            "Tester > Lead report It holds, 3 checks",
            "Lead > person report Tester is at it",
        ]
    );
    assert_eq!((count(&w, "agent.completed"), count(&w, "agent.reported")), (1, 1), "{:#?}", w.events());
    assert!(sent(&w, "You are Tester. The lead of a task").contains("# Your part"));
    assert!(sent(&w, "Message through Crewisle from Tester, who is done with").contains("It holds, 3 checks"));
    w.until(&id, "its process is gone", || !w.get(&tester.id).connected);
    assert_eq!(w.get(&tester.id).status, Status::Completed);
    assert!(w.runtime.approvals().is_empty() && w.inferred().is_empty());

    // Later it goes on with the conversation it had.
    let more = script(vec![looks(), writes("Tester", &format!("Once more\n{}", script(vec![Say("It still holds")])), false)]);
    w.assign(&id, &more);
    w.until(&id, "it has reported again", || talk(&w, &id).iter().any(|it| it.ends_with("report It still holds")));
    w.until_status(&id, Status::Completed);
    let again = sent(&w, "Once more");
    assert!(again.contains("Your team from before") || again.contains("You are Tester"), "{again}");
    assert!(sent(&w, "Your team from before").contains("- Tester: It needs Tester. It has finished"));
}

/// Two helpers settle something between them while the lead goes on working.
fn asks_each_other(w: World) {
    let port = "Which port is it?";
    let tests = script(vec![writes("DevOps", port, true), Say("I wait for DevOps")]);
    let pipeline = script(vec![Run("sleep 2".into()), Say("Port 8080")]);
    let id = lead(
        &w,
        vec![
            looks(),
            brings_in("DevOps", &format!("Change the pipeline\n{pipeline}")),
            brings_in("Tester", &format!("Test it\n{tests}")),
            Run("sleep 1".into()),
        ],
    );
    let (tester, devops) = (helper(&w, &id, "Tester"), helper(&w, &id, "DevOps"));
    w.until(&id, "the team is done", || w.get(&id).status == Status::Completed);
    let talk = talk(&w, &id);
    let at = |line: &str| talk.iter().position(|it| it == line).unwrap_or_else(|| panic!("no {line} in {talk:#?}"));
    assert!(at("Tester > DevOps question Which port is it?") < at("DevOps > Tester answer Port 8080"));
    assert!(at("DevOps > Tester answer Port 8080") < at("Tester > Lead report I wait for DevOps"), "it has waited for the answer");
    at("DevOps > Lead report Port 8080");
    assert_eq!(count(&w, "agent.completed"), 1, "{:#?}", w.events());
    assert_eq!([&tester, &devops].map(|it| w.get(&it.id).status), [Status::Completed; 2]);
}

/// A question reaches the person, and the answer the agent.
fn asks_the_person(w: World) {
    let ask = Crew("ask_person", json!({ "question": "Which color?", "options": ["Red", "Blue"] }));
    let id = lead(&w, vec![looks(), ask, Say("I need to know the color")]);
    w.until(&id, "its turn is over", || talk(&w, &id).len() == 1 && w.get(&id).status == Status::WaitingInput);
    assert_eq!(w.get(&id).question.as_deref(), Some("Which color?"));
    thread::sleep(Duration::from_secs(1));
    assert_eq!((count(&w, "agent.completed"), count(&w, "agent.question")), (0, 1));
    let question = store::list(&w.db, &id).unwrap().remove(0);
    w.runtime.answer(question.id, "Blue, please").unwrap();
    w.until_status(&id, Status::Completed);
    assert!(sent(&w, "Message through Crewisle from the person, in answer to").contains("Blue, please"));
    assert_eq!(w.get(&id).question, None);
    assert_eq!(w.get(&id).task.as_deref().and_then(|task| task.lines().next()), Some("Change it"), "it is the same task");
}

/// A file that one agent changes is closed to the other, and what always fails is stopped.
fn is_held_back(w: World) {
    let file = |w: &World| w.project.join("shared.txt").display().to_string();
    let part = script(vec![Edit(file(&w), "tester"), Say("I could not")]);
    let fails: Vec<_> = (0..12).map(|_| Run("cat missing.txt".into())).collect();
    let steps = [vec![Edit(file(&w), "lead"), brings_in("Tester", &format!("Test it\n{part}"))], fails, vec![Say("I got nowhere")]];
    let id = lead(&w, steps.concat());
    let tester = helper(&w, &id, "Tester");
    w.until(&id, "the team is done", || w.get(&id).question.is_some());
    assert_eq!(fs::read_to_string(w.project.join("shared.txt")).unwrap().trim(), "lead");
    assert!(sent(&w, "is changing shared.txt right now").contains("Lead is changing shared.txt"));
    assert_eq!(store::files(&w.db, &id).unwrap(), HashMap::new(), "nobody was there when the lead changed it");
    assert!(sent(&w, "ended in exactly the same way 5 times").contains("ask_person"));
    assert!(sent(&w, "Crewisle did not carry this out").contains("10 times"));
    assert_eq!(count(&w, "tool.blocked Not done. Command: cat missing.txt"), 2);
    assert!(w.get(&id).question.unwrap().contains("cat missing.txt"));
    assert_eq!(w.get(&tester.id).status, Status::Completed);
}

/// Agents that would write each other forever are stopped, and the person has the last word.
fn does_not_go_round_in_circles(w: World) {
    // Each word of the lead has the helper answer, and each answer has the lead write again.
    let part = |round: u32| format!("Again {round}\n{}", script(vec![Say("No")]));
    let steps = (0..14).map(|round| writes("Tester", &part(round), false));
    let first = brings_in("Tester", &format!("Test it\n{}", script(vec![Say("No")])));
    let id = lead(&w, [looks(), first].into_iter().chain(steps).collect());
    w.until(&id, "the person is asked", || w.get(&id).question.is_some());
    let question = w.get(&id).question.unwrap();
    assert!(question.starts_with("Lead and Tester have written each other 1"), "{question}");
    let asked = store::list(&w.db, &id).unwrap().into_iter().find(|it| it.sender == "crewisle").unwrap();
    assert_eq!(asked.options, ["Go on", "Stop them"]);
    w.runtime.answer(asked.id, "Stop them").unwrap();
    w.until(&id, "all are gone", || members(&w.db, &id).unwrap().iter().all(|agent| !w.get(&agent.id).connected));
}

/// Words that the person sends as an agent gives its last answer are not lost, and not "done".
fn reads_what_comes_late(w: World) {
    let id = lead(&w, vec![looks(), Think(Duration::from_secs(3))]);
    w.until(&id, "it thinks", || count(&w, "tool.finished") == 1);
    thread::sleep(Duration::from_millis(700));
    w.assign(&id, "And this too");
    w.until_status(&id, Status::Completed);
    assert!(sent(&w, "And this too").contains("SCRIPT<"), "it was read before it was done");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(count(&w, "agent.completed"), 1, "{:#?}", w.events());
}

macro_rules! for_both {
    ($($test:ident)*) => {
        mod live_tests {
            $(#[test]
            #[ignore = "runs the real Claude Code"]
            fn $test() {
                super::$test(super::with_claude::world(true));
            })*
        }
        mod codex_tests {
            $(#[test]
            #[ignore = "runs the real Codex"]
            fn $test() {
                super::$test(super::with_codex::world(true));
            })*
        }
    };
}
for_both!(works_as_a_team asks_each_other asks_the_person is_held_back does_not_go_round_in_circles reads_what_comes_late);
