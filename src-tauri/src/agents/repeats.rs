//! Notices when an agent does the same thing again and again without getting any further, and
//! first tells it so, then keeps it from going on like that.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use serde_json::Value;

/// How often a call may end the same way before the agent is told to stop and think, and before
/// it is not carried out any more until someone has written to the agent.
struct Limits {
    hint: u32,
    stop: u32,
}
const FAILING: Limits = Limits { hint: 5, stop: 10 };
/// What works may be worth doing again, such as looking whether something has finished.
const WORKING: Limits = Limits { hint: 15, stop: 40 };
/// Something that fails in another way each time may be on its way. After as many times, it is
/// worth a thought whether it is.
const MANY: u32 = 20;

pub enum Outcome<'a> {
    Worked(&'a str),
    Failed(&'a str),
    /// Codex does not say how a command ended, only what it printed.
    Printed(&'a str),
}

#[derive(Default)]
pub struct Repeats(HashMap<u64, Repeat>);

#[derive(Default)]
struct Repeat {
    /// How often in a row it ended the way it did last, and what that was.
    count: u32,
    outcome: u64,
    failed: bool,
    failures: u32,
}

impl Repeat {
    fn limits(&self) -> &'static Limits {
        if self.failed { &FAILING } else { &WORKING }
    }
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Two calls are the same if they do the same, whatever the agent says about them. A helper that
/// the tool itself has given the agent counts by itself.
fn key(by: Option<&str>, tool: &str, input: &Value) -> u64 {
    let what = input["command"].as_str().map_or_else(|| input.to_string(), |command| command.trim().to_owned());
    hash((by, tool, what))
}

/// Leaves out times, which change although nothing else does. Other numbers count: one test less
/// that fails is a step.
fn without_times(text: &str) -> String {
    const UNITS: [&str; 9] = ["ms", "s", "sec", "secs", "second", "seconds", "m", "min", "µs"];
    let words: Vec<&str> = text.split_whitespace().map(|word| word.trim_matches(|c: char| "()[],;\"'".contains(c))).collect();
    let is_time = |index: usize| {
        let word = words[index];
        let unit = word.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ':' | '-' | 'T'));
        let next = words.get(index + 1).copied().unwrap_or_default();
        unit.len() < word.len() && word.starts_with(|c: char| c.is_ascii_digit())
            && (UNITS.contains(&unit) || (unit.is_empty() && (word.contains([':', '.']) || UNITS.contains(&next))) || unit == "Z")
    };
    (0..words.len()).filter(|index| !is_time(*index)).map(|index| words[index]).collect::<Vec<_>>().join(" ")
}

/// Whether what a command printed reads as if it had failed.
fn sounds_failed(text: &str) -> bool {
    let text = text.to_lowercase();
    let text = ["0 failed", "0 errors", "0 error", "no errors", "0 failures"].iter().fold(text, |text, fine| text.replace(fine, ""));
    ["error", "fail", "not found", "no such file", "denied", "panicked", "exception", "refused"].iter().any(|word| text.contains(word))
}

impl Repeats {
    /// Takes note of how a call ended, and returns what to tell the agent, if anything.
    pub fn note(&mut self, by: Option<&str>, tool: &str, input: &Value, outcome: Outcome) -> Option<String> {
        let (text, failed) = match outcome {
            Outcome::Worked(text) => (text, false),
            Outcome::Failed(text) => (text, true),
            Outcome::Printed(text) => (text, sounds_failed(text)),
        };
        let outcome = hash(without_times(text));
        let repeat = self.0.entry(key(by, tool, input)).or_default();
        if (repeat.outcome, repeat.failed) != (outcome, failed) {
            (repeat.count, repeat.outcome, repeat.failed) = (0, outcome, failed);
        }
        repeat.count += 1;
        repeat.failures = if failed { repeat.failures + 1 } else { 0 };
        let Limits { hint, stop } = repeat.limits();
        if repeat.count == *hint {
            return Some(format!(
                "Crewisle: this has now ended in exactly the same way {hint} times. Don't do it again as it is. Find out why, or \
                 go about it differently. If you can't find out, or wait for something that takes long, tell the person with \
                 ask_person what you tried and what you need. After {stop} times it is not carried out any more."
            ));
        }
        (failed && repeat.failures % MANY == 0).then(|| {
            format!(
                "Crewisle: this has now failed {} times in this task. If each time brought you closer, go on. If not, stop here \
                 and ask with ask_person: say what you tried and what you need to know.",
                repeat.failures
            )
        })
    }

    /// Why a call is not carried out, if it has ended in the same way too often.
    pub fn refusal(&self, by: Option<&str>, tool: &str, input: &Value) -> Option<String> {
        let repeat = self.0.get(&key(by, tool, input)).filter(|repeat| repeat.count >= repeat.limits().stop)?;
        Some(format!(
            "Crewisle did not carry this out: it ended in exactly the same way {} times in this task. Stop trying it. Say what \
             you tried and what you need to know, to the person with ask_person or to an agent of your team that may know, and \
             end your turn.",
            repeat.count
        ))
    }

    /// The agent has changed a file, so what worked before can end differently now.
    pub fn changed(&mut self) {
        self.0.retain(|_, repeat| repeat.failed);
    }

    /// The person has said something new to the agent, so it begins anew.
    pub fn forget(&mut self) {
        self.0.clear();
    }

    /// Another agent has. That can have changed something, and is worth one more try.
    pub fn allow_one(&mut self) {
        for repeat in self.0.values_mut() {
            repeat.count = repeat.count.min(repeat.limits().stop - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn stops_after(outcome: impl Fn(u32) -> String, as_outcome: impl Fn(&str) -> Outcome<'_>) -> Option<u32> {
        let mut repeats = Repeats::default();
        let input = |about: u32| json!({ "command": "npm test", "description": format!("Try {about}") });
        (0..100).find(|count| {
            let stopped = repeats.refusal(None, "Bash", &input(*count)).is_some();
            repeats.note(None, "Bash", &input(*count), as_outcome(&outcome(*count)));
            stopped
        })
    }

    #[test]
    fn what_never_works_is_stopped() {
        let same = |count: u32| format!("Error: 3 failed in {count}.5 s at 10:00:{count}");
        assert_eq!(stops_after(same, |text| Outcome::Failed(text)), Some(FAILING.stop));
        assert_eq!(stops_after(same, |text| Outcome::Printed(text)), Some(FAILING.stop), "Codex");
        assert_eq!(stops_after(|count| format!("{} failed", 200 - count), |text| Outcome::Failed(text)), None, "it gets better");
        let pending = |_| "pending".to_owned();
        assert_eq!(stops_after(pending, |text| Outcome::Worked(text)), Some(WORKING.stop));
        assert_eq!(stops_after(|_| "ok. 12 passed; 0 failed".into(), |text| Outcome::Printed(text)), Some(WORKING.stop));
    }

    #[test]
    fn it_is_told_before_and_can_try_again_after_a_word() {
        let mut repeats = Repeats::default();
        let test = json!({ "command": "npm test" });
        for count in 1..=FAILING.stop {
            let told = repeats.note(None, "Bash", &test, Outcome::Failed("no"));
            assert_eq!(told.is_some(), count == FAILING.hint, "it is told once");
        }
        assert!(repeats.refusal(None, "Bash", &test).is_some());
        assert!(repeats.refusal(Some("a helper"), "Bash", &test).is_none());
        assert!(repeats.refusal(None, "Bash", &json!({ "command": "npm run lint" })).is_none());
        repeats.changed();
        assert!(repeats.refusal(None, "Bash", &test).is_some(), "it fails in the same way whatever is changed");
        repeats.allow_one();
        assert!(repeats.refusal(None, "Bash", &test).is_none());
        repeats.note(None, "Bash", &test, Outcome::Failed("no"));
        assert!(repeats.refusal(None, "Bash", &test).is_some(), "one more try, and not all of them again");
        repeats.forget();
        assert!(repeats.refusal(None, "Bash", &test).is_none());
    }

    #[test]
    fn looking_again_after_a_change_is_no_repetition() {
        let mut repeats = Repeats::default();
        let status = json!({ "command": "git status" });
        for _ in 0..WORKING.stop * 2 {
            assert!(repeats.note(None, "Bash", &status, Outcome::Worked("M a.rs")).is_none());
            repeats.changed();
        }
        assert!(repeats.refusal(None, "Bash", &status).is_none());
    }

    #[test]
    fn what_fails_differently_each_time_is_worth_a_thought_now_and_then() {
        let mut repeats = Repeats::default();
        let test = json!({ "command": "npm test" });
        let told: Vec<_> = (1..=MANY * 2)
            .filter(|count| repeats.note(None, "Bash", &test, Outcome::Failed(&format!("line {count}"))).is_some())
            .collect();
        assert_eq!(told, [MANY, MANY * 2]);
    }
}
