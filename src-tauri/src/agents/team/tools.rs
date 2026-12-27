//! The tools that agents bring in helpers with, write to each other and ask the person. They are
//! offered beside those for the memory, by the same server.

use serde_json::{json, Value};

use super::roles::{self, Role, DESIGNER, OTHER, ROLES};

const BRING_IN: &str = "create_helper";
const WRITE: &str = "message_agent";
const ASK: &str = "ask_person";

/// Goes before the roles, which are listed with what calls for each. Claude Code cuts a description
/// after 2048 characters.
const WHAT: &str = "\
Brings in another agent for one part of your task. You stay the lead: it works in the same folder, reports to you, and \
you answer for the whole. The person sees it and what you write each other. They see nothing of your own subagents and of \
skills that review or design, so use this instead.

Who a task needs follows from what it asks for, in whatever words or language:";

const WHEN: &str = "\
- other: a large part for someone else, or one that can be done at the same time in other files than yours.
A task can need several of them, or nobody. Work alone on a question, a fix, a change in a few files, or what you finish \
in about the time it takes to explain it: a helper costs the person about as much as a task of its own, and for small \
changes Crewisle refuses it. To search or read something, use your own means.

Take a short look at the project, then bring in at once whoever can begin, before your own part. A designer can: if the \
data for the pages is yours to build, write down its shape for them. A reviewer or security comes when there is something to look at.

Its report arrives here as a message. Go on with your own part meanwhile, or end your turn if there is none. Never wait, \
sleep or look for the report: you are woken when it comes.";

/// Goes to an agent along with what the person tells it. The description of a tool alone is easily
/// passed over once there is work to do.
pub const CHOOSE: &str = "\
Before you change anything, decide who this needs besides you, by what it asks for and not by its words. What \
create_helper says about each role holds, and what the person says about it goes first. A part that is for a designer, a \
reviewer or another role is theirs and nothing to do yourself on the side. Then tell the person in one line, in their \
language, who you bring in for what, or that you work alone and why. Bring in whoever can begin right then, before you \
start on your own part: until then the person sees nobody coming. A review or an audit they ask for is \
always for someone else, however little there is to look at. For a question, a small change or a word in between, leave that line out and work \
alone.";

fn when() -> String {
    let roles: String = ROLES.iter().map(|role| format!("\n- {}: {}.", role.id, role.when)).collect();
    format!("{WHAT}{roles}\n{WHEN}")
}

const TALK: &str = "\
Writes to an agent of your team, which gets it as its next message, also while it works. Use it when the other one needs \
to know something or you need something from it to go on. Leave out thanks, status updates and what was said already. If \
you two don't agree or don't get further after a few messages, stop: a helper asks the lead to decide, and the lead \
decides or asks the person.";

const PERSON: &str = "\
Asks the person you work for. Use it when something is theirs to decide, or when neither the task, the project nor your \
team tells you and a wrong guess would cost something. Use it also when you have tried the same thing a few times and it \
still fails, or the team goes round in circles: say what you tried and what you need to know. Don't use it for what you \
can find out yourself. They see it in Crewisle, and their answer arrives as a message. Go on with what doesn't depend on \
it, or end your turn. Never wait or sleep for it.";

/// The part of a task that a helper gets, ready to begin with. What the lead leaves out, the helper
/// would have to find out again.
#[derive(Debug, Default)]
pub struct Part {
    /// Whose work it is, if that is one of those that Crewisle knows about.
    pub role: Option<&'static Role>,
    pub task: String,
    pub files: Vec<String>,
    pub decided: String,
    pub check: String,
    pub done: String,
    /// However small it is: a mistake in it costs money, data or safety, or the person wants
    /// someone else for it. Or it is a look, whose work does not show in the size of its files.
    pub may_be_small: bool,
}

impl Part {
    fn read(arguments: &Value) -> Self {
        let text = |key: &str| arguments[key].as_str().unwrap_or_default().trim().to_owned();
        let files = arguments["files"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let role = roles::find(&text("role").to_lowercase());
        let is_look = role.is_some_and(|role| role.id == DESIGNER);
        Self {
            role,
            task: text("task"),
            files: files.map(|file| file.trim().to_owned()).filter(|file| !file.is_empty()).collect(),
            decided: text("decided"),
            check: text("check"),
            done: text("done"),
            may_be_small: is_look || ["high", "asked_for"].contains(&text("stakes").as_str()),
        }
    }

    /// What the lead has not said.
    pub fn missing(&self) -> Vec<&'static str> {
        let said = [
            ("task", !self.task.is_empty()),
            ("files", !self.files.is_empty()),
            ("decided", !self.decided.is_empty()),
            ("check", !self.check.is_empty()),
            ("done", !self.done.is_empty()),
        ];
        said.into_iter().filter(|(_, is_said)| !is_said).map(|(what, _)| what).collect()
    }

    /// The files that are named, without what is said about them.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter_map(|file| file.trim_start_matches("./").split([':', ' ', ',']).next())
    }

    /// As the helper and the person read it. The task comes first, since it stands for all of it
    /// where there is only one line.
    pub fn text(&self) -> String {
        let files: String = self.files.iter().map(|file| format!("\n- {file}")).collect();
        format!(
            "{}\n\n**Begin with**{files}\n\n**Decided already:** {}\n\n**How to check it:** {}\n\n**Done when:** {}",
            self.task, self.decided, self.check, self.done
        )
    }
}

pub enum Call {
    BringIn { name: String, why: String, part: Part, tool: Option<String> },
    /// `is_worth_it` is said of new work for an agent that has finished.
    Write { to: String, text: String, needs_answer: bool, is_worth_it: bool },
    Ask { question: String, options: Vec<String> },
}

/// Reads the call of one of these tools. Nothing for any other.
pub fn call(params: &Value) -> Option<Call> {
    let arguments = &params["arguments"];
    let text = |key: &str| arguments[key].as_str().unwrap_or_default().trim().to_owned();
    match params["name"].as_str()? {
        BRING_IN => {
            let tool = Some(text("tool")).filter(|tool| !tool.is_empty());
            Some(Call::BringIn { name: text("name"), why: text("why"), part: Part::read(arguments), tool })
        }
        WRITE => {
            let needs_answer = arguments["needs_answer"].as_bool().unwrap_or(false);
            let is_worth_it = ["large", "high", "asked_for"].contains(&text("worth").as_str());
            Some(Call::Write { to: text("to"), text: text("text"), needs_answer, is_worth_it })
        }
        ASK => {
            let options = arguments["options"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let options = options.map(|option| option.trim().to_owned()).filter(|option| !option.is_empty());
            Some(Call::Ask { question: text("question"), options: options.collect() })
        }
        _ => None,
    }
}

/// What an agent is offered. `tools` are those of its project's accounts that a helper can run,
/// its own first, and nothing for an agent that can't bring one in.
pub fn offered(tools: Option<&[&str]>) -> Vec<Value> {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let mut offered = Vec::new();
    if let Some(tools) = tools {
        let mut properties = json!({
            "role": {
                "type": "string",
                "enum": ROLES.iter().map(|role| role.id).chain([OTHER]).collect::<Vec<_>>(),
                "description": "Whose work this is. Crewisle tells each but other how such work is done well, so you need not",
            },
            "name": text("What to call it, in one or two English words whatever language you speak with the person, such as Designer"),
            "why": text("What in this task calls for it, in one sentence. The person reads it"),
            "task": text(
                "What it has to do, so that it can begin at once. It has not seen your conversation, and what you leave out it \
                 has to find out again at the person's cost. The first line says it in short"
            ),
            "files": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Where it begins: each file it has to open or write, with the place in it and what is there, such as \
                                \"src/signin.js: signIn(), lines 6-14, checks the password\". What has changed in this task so far \
                                is added for you",
            },
            "decided": text(
                "What is settled, what you have found out that it needs, and which files are not its own to change. To a \
                 reviewer give what was asked for and not your opinion of the work, since it has to judge that for itself"
            ),
            "check": text("How it checks its work: the command, and how things run in this project"),
            "done": text("When it can stop"),
            "stakes": {
                "type": "string",
                "enum": ["ordinary", "high", "asked_for"],
                "description": "high only if a mistake in this part costs money, loses or leaks data, or lets someone in who must \
                                not be. asked_for only if the person said that someone else should do it, or asked for a \
                                review or an audit. Everything else is ordinary",
            },
        });
        if tools.len() > 1 {
            properties["tool"] = json!({
                "type": "string",
                "enum": tools,
                "description": "What it runs on. Without it, the same as you. A reviewer sees more on another one than the author's",
            });
        }
        offered.push(json!({
            "name": BRING_IN,
            "description": when(),
            "inputSchema": { "type": "object", "properties": properties, "required": ["role", "name", "why", "task", "files", "decided", "check", "done", "stakes"] },
        }));
    }
    offered.push(json!({
        "name": WRITE,
        "description": TALK,
        "inputSchema": {
            "type": "object",
            "properties": {
                "to": text("The name of the agent, or Lead"),
                "text": text("What it has to know, short and complete"),
                "needs_answer": {
                    "type": "boolean",
                    "description": "Whether you can't finish without its answer, which then arrives as a message",
                },
                "worth": {
                    "type": "string",
                    "enum": ["large", "high", "asked_for"],
                    "description": "Only for new work for an agent that has finished, since waking it costs about as much as a task \
                                    of its own. large: it is that much work. high: a mistake in it costs money, loses or leaks \
                                    data, or lets someone in who must not be. asked_for: the person said that \
                                    someone else should do it, or asked for a review. If none of these holds, do it yourself",
                },
            },
            "required": ["to", "text", "needs_answer"],
        },
    }));
    offered.push(json!({
        "name": ASK,
        "description": PERSON,
        "inputSchema": {
            "type": "object",
            "properties": {
                "question": text("One question that makes sense without having followed the work, in the person's language"),
                "options": {
                    "type": "array",
                    "items": { "type": "string" },
                    "maxItems": 4,
                    "description": "Short answers to choose from, the one you would take first. They can also write their own",
                },
            },
            "required": ["question"],
        },
    }));
    offered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_gets_every_word_of_the_descriptions() {
        for tool in offered(Some(&["claude", "codex"])) {
            let description = tool["description"].as_str().unwrap();
            assert!(!description.contains("  "), "{description}");
            let length = description.chars().count();
            assert!(length <= 2048, "{} is {length} long", tool["name"]);
        }
    }

    #[test]
    fn a_lead_reads_what_calls_for_each_role() {
        let tool = &offered(Some(&["claude"]))[0];
        let (description, roles) = (tool["description"].as_str().unwrap(), &tool["inputSchema"]["properties"]["role"]["enum"]);
        assert_eq!(roles, &json!(["designer", "reviewer", "security", "tester", "devops", "other"]));
        for role in roles.as_array().unwrap() {
            assert!(description.contains(&format!("\n- {}: ", role.as_str().unwrap())), "{description}");
        }
    }

    #[test]
    fn only_an_agent_that_can_lead_is_offered_helpers() {
        let names = |tools: Option<&[&str]>| -> Vec<String> {
            offered(tools).iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(names(None), [WRITE, ASK]);
        assert_eq!(names(Some(&["claude"])), [BRING_IN, WRITE, ASK]);
        let tool = |tools: &[&str]| offered(Some(tools))[0]["inputSchema"]["properties"]["tool"].clone();
        assert!(tool(&["claude"]).is_null(), "there is nothing to choose");
        assert_eq!(tool(&["codex", "claude"])["enum"], json!(["codex", "claude"]));
    }
}
