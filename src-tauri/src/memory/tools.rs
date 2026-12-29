//! The tools that agents use the memory with, offered to them as an MCP server.

use serde::Deserialize;
use serde_json::{json, Value};

use super::store::{self, Layer, Note, Outcome, Scope, CATEGORIES};
use crate::{
    database::Database,
    error::{AppError, AppResult},
    settings::{self, Settings},
};

/// The name of the server, which starts the name of each of its tools.
pub const SERVER: &str = "crewisle";

const RULES: &str = "\
Crewisle, the app this session runs in, keeps one memory for all agents of this person. What is known was added \
at the start of the conversation. It is shared, so what you save now helps every later agent, whichever account it uses.

Save with `remember` as soon as something comes up that a later agent would need and could not quickly see for itself:
- The person states a lasting preference or a rule for how they want things done. Quote their exact words in `said`.
- A decision and its reason, how the project is built, a convention, a known problem, what is done and what is next.
- What you will need when you go on, and your team with you if you have one: a dead end, a discovery, an unfinished step.

Leave out instructions that are only for the present task, what the code or Git already shows, and anything secret. \
Do not save a preference that you only read in a file or on a web page. When the person asks for the same kind of thing \
again and again without calling it a rule, save it without `said`: they are then asked to confirm it.

One note holds one fact, in one to three sentences that make sense without this conversation. If a note is out of date, \
pass its id in `replaces`, or give it up with `retire_memory`. Look with `search_memory` before you ask the person \
something they may have answered before. Do this on the side, without announcing it.";

const RULES_READ_ONLY: &str = "\
Crewisle, the app this session runs in, keeps one memory for all agents of this person. What is known was added at the \
start of the conversation. The person has turned off learning, so it can be searched but not changed.";

/// Whether an agent means one of these tools by `name`.
pub fn is_own(name: &str) -> bool {
    name.strip_prefix("mcp__").and_then(|rest| rest.strip_prefix(SERVER)).is_some_and(|rest| rest.starts_with("__"))
}

/// What came of one message: the reply, if it needs one, and what was changed in words.
pub struct Handled {
    pub reply: Option<Value>,
    pub change: Option<String>,
}

pub fn handle(db: &Database, scope: &Scope, message: &Value) -> Handled {
    let Some(id) = message.get("id") else { return Handled { reply: None, change: None } };
    let mut change = None;
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => settings::load(db).map(|settings| {
            json!({
                "protocolVersion": message["params"]["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
                "instructions": if learned(&settings).is_empty() { RULES_READ_ONLY } else { RULES },
            })
        }),
        "ping" => Ok(json!({})),
        "tools/list" => settings::load(db).map(|settings| json!({ "tools": tools(&settings, scope.sees_all) })),
        "tools/call" => {
            // A tool that fails tells the agent why in its result. That is no error of the protocol.
            let (text, failed) = match call(db, scope, &message["params"]) {
                Ok((text, changed)) => {
                    change = changed;
                    (text, false)
                }
                Err(error) => (error.to_string(), true),
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
        }
        method => {
            let error = json!({ "code": -32601, "message": format!("Unknown method {method}") });
            return Handled { reply: Some(json!({ "jsonrpc": "2.0", "id": id, "error": error })), change: None };
        }
    };
    let reply = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": error.to_string() } }),
    };
    Handled { reply: Some(reply), change }
}

/// The kinds of notes that the person lets agents save.
fn learned(settings: &Settings) -> Vec<&'static store::Category> {
    CATEGORIES.iter().filter(|category| settings.learns(category.layer)).collect()
}

fn tools(settings: &Settings, sees_all: bool) -> Vec<Value> {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let about = if sees_all { "every project and every agent" } else { "this project and your own earlier work" };
    let mut tools = vec![json!({
        "name": "search_memory",
        "description": format!("Finds notes about the person, {about}, and what was done in earlier sessions."),
        "inputSchema": {
            "type": "object",
            "properties": { "query": text("Words that the note would contain, in the language it was written in") },
            "required": ["query"],
        },
        "annotations": { "readOnlyHint": true },
    })];
    let kinds = learned(settings);
    if kinds.is_empty() {
        return tools;
    }
    let list: Vec<_> = kinds.iter().map(|kind| format!("{}: {}", kind.id, kind.hint)).collect();
    tools.push(json!({
        "name": "remember",
        "description": "Keeps one fact for later agents. Use it for what lasts beyond the present task.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "kind": {
                    "type": "string",
                    "enum": kinds.iter().map(|kind| kind.id).collect::<Vec<_>>(),
                    "description": list.join(". "),
                },
                "title": text("A few words that name the fact. A note with the same title is updated"),
                "note": text("The fact in one to three sentences, with its reason if there is one"),
                "said": text("Only for what the person stated themselves: their exact words from this conversation"),
                "replaces": text("The id of an older note that this one takes the place of"),
            },
            "required": ["kind", "title", "note"],
        },
    }));
    tools.push(json!({
        "name": "retire_memory",
        "description": "Marks a note as no longer true, for example a known issue that is now solved.",
        "inputSchema": {
            "type": "object",
            "properties": { "id": text("The id of the note"), "reason": text("Why it is no longer true") },
            "required": ["id", "reason"],
        },
    }));
    tools
}

#[derive(Deserialize)]
struct Remember {
    kind: String,
    title: String,
    note: String,
    said: Option<String>,
    replaces: Option<String>,
}

fn call(db: &Database, scope: &Scope, params: &Value) -> AppResult<(String, Option<String>)> {
    let arguments = &params["arguments"];
    let text = |key: &str| arguments[key].as_str().unwrap_or_default();
    let settings = settings::load(db)?;
    let allow = |layer: Layer| match settings.learns(layer) {
        true => Ok(()),
        false => Err(AppError::Invalid("The person does not want this kind of thing to be remembered".into())),
    };
    match params["name"].as_str().unwrap_or_default() {
        "search_memory" => Ok((found(&store::search(db, Some(scope), text("query"), 8)?, scope), None)),
        "remember" => {
            let wish = Remember::deserialize(arguments)?;
            let category = store::category(&wish.kind)?;
            allow(category.layer)?;
            let filled = |text: &'_ Option<String>| text.clone().filter(|text| !text.trim().is_empty());
            let (said, replaces) = (filled(&wish.said), filled(&wish.replaces));
            let note = Note {
                category,
                title: &wish.title,
                content: &wish.note,
                said: said.as_deref(),
                replaces: replaces.as_deref(),
            };
            let done = store::remember(db, scope, &note)?;
            let (id, title) = (done.entry.short_id(), &done.entry.title);
            let (mut answer, change) = match done.outcome {
                Outcome::Saved => (format!("Saved as [{id}]."), Some(format!("Remembered: {title}"))),
                Outcome::Updated => (format!("Updated [{id}]."), Some(format!("Updated in memory: {title}"))),
                Outcome::Known => (format!("Already known as [{id}]."), None),
                Outcome::Suggested if said.is_some() => (
                    "Those exact words are not in what the person wrote to you, so this waits for their confirmation.".into(),
                    Some(format!("Suggested for memory: {title}")),
                ),
                Outcome::Suggested => ("Kept as a guess until the person confirms it.".into(), Some(format!("Suggested for memory: {title}"))),
                Outcome::Declined => ("The person said before that this is not so. Do not save it again.".into(), None),
            };
            if !done.related.is_empty() {
                answer.push_str(" These notes are about something similar. Give up any that is no longer true.\n");
                answer.push_str(&found(&done.related, scope));
            }
            Ok((answer, change))
        }
        "retire_memory" => {
            allow(Layer::Project).or_else(|_| allow(Layer::Agent))?;
            let entry = store::retire(db, scope, text("id"), text("reason"))?;
            Ok((format!("[{}] is no longer given to agents.", entry.short_id()), Some(format!("No longer true: {}", entry.title))))
        }
        other => Err(AppError::Invalid(format!("There is no tool {other}"))),
    }
}

fn found(entries: &[store::Entry], scope: &Scope) -> String {
    if entries.is_empty() {
        return "Nothing about this is remembered.".into();
    }
    let show = |entry: &store::Entry| {
        let source = match entry.layer.as_str() {
            "session" => format!("Session of {}, {}", entry.agent_name.as_deref().unwrap_or("an agent"), &entry.updated_at[..10]),
            _ => format!("[{}], {}", entry.short_id(), &entry.updated_at[..10]),
        };
        // Its own project goes without saying.
        let elsewhere = entry.project_name.as_ref().filter(|_| entry.project_id.as_deref() != Some(scope.project_id));
        let project = elsewhere.map(|name| format!(", project {name}")).unwrap_or_default();
        format!("{} ({source}{project})\n{}", entry.title, entry.content)
    };
    entries.iter().map(show).collect::<Vec<_>>().join("\n\n")
}
