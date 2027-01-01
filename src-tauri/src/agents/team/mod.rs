//! Agents that work on one task together. The one that has the task brings in others by itself, if
//! the task calls for it. What they write each other passes through here and is typed into the
//! prompt of whom it is for, so each of them stays a real session that can be looked at and typed
//! into. That nobody goes round in circles is not left to them: see the limits in `store.rs`.

mod roles;
mod store;
mod tools;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
    thread,
    time::Duration,
};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;
use uuid::Uuid;

pub use store::Message;

use super::{
    command::Task,
    overview,
    repeats::Outcome,
    runtime::{keep, lock, Question, Runtime, Session},
    store::{self as agents, Agent, NewAgent, Status},
};
use crate::{
    accounts::limits::{self, Limit},
    changes::{self, Change},
    cli::Provider,
    database::{Database, Db},
    error::{AppError, AppResult},
    events::{AGENTS_CHANGED, PROJECTS_CHANGED, TEAM_CHANGED},
    hooks::describe::{self, short},
    settings, validate,
};
use store::{Kind, New, Party, Talk};
use tools::Part;

/// As many as the person wants for one task at most. What they cost is limited further below.
const MAX_HELPERS: u32 = 15;
/// In percent of an account's shortest limit. A helper that is brought in after that could run
/// out of it before it is done.
const TOO_MUCH_USED: f64 = 85.0;
/// Work that touches no more files than this, and no more lines, is too small for a second agent,
/// unless a mistake in it would be costly or the person wants one.
const SMALL_FILES: usize = 3;
const SMALL_LINES: u64 = 60;
/// The rest of a longer list is told by its number.
const MAX_LISTED: usize = 40;
/// A session that is restarted is back by then. After that long, a letter that no tool has
/// reported does not come any more either.
const LOST_AFTER: Duration = Duration::from_secs(20);
const FIRST_PAUSE: Duration = Duration::from_millis(50);
const LONGEST_PAUSE: Duration = Duration::from_secs(2);
/// The answers that Crewisle offers when it asks whether a team should go on.
const GO_ON: &str = "Go on";
const STOP: &str = "Stop them";
/// Those when a task has used a lot already and the lead wants someone else for it.
const MAY: [&str; 2] = ["Bring it in", "Go on without"];
/// Names that would be mistaken for someone else.
const TAKEN: [&str; 6] = ["lead", "you", "person", "everyone", "team", "crewisle"];

/// What follows from an agent's turn being over.
pub(super) enum Over {
    /// Another turn begins by itself, with what was typed for it meanwhile.
    Reads,
    /// Its work goes on once someone else has done something.
    Waits(String),
    /// Its work is done. If `quiet`, that matters to its lead and not to the person.
    Done { quiet: bool },
}

/// What the window shows of a team.
#[derive(Debug, Serialize)]
pub struct Team {
    messages: Vec<Message>,
    /// Which agent changed a file last, by the file's path.
    files: HashMap<String, String>,
}

fn no<T>(why: impl Into<String>) -> AppResult<T> {
    Err(AppError::Invalid(why.into()))
}

/// The agents of a team, its lead first. Those from another conversation of the lead are none of it.
pub(super) fn members(db: &Database, lead_id: &str) -> AppResult<Vec<Agent>> {
    let all = agents::list(db)?;
    let (mut lead, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|agent| agent.id == lead_id);
    lead.extend(others.into_iter().filter(|agent| agent.lead_id.as_deref() == Some(lead_id)));
    Ok(lead)
}

/// What a team has written, oldest first.
pub(super) fn talk(db: &Database, lead_id: &str) -> AppResult<Vec<Message>> {
    store::list(db, lead_id)
}

fn name_in_team(agent: &Agent) -> &str {
    if agent.lead_id.is_none() { "Lead" } else { &agent.name }
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// What a helper is told as it starts. It knows nothing of the conversation that led to it, so all
/// that is known already is in here, and it can begin at once.
fn brief(name: &str, why: &str, part: &Part, changed: &[Change], others: &[String]) -> String {
    let mut so_far: String = changed.iter().take(MAX_LISTED).map(|change| format!("\n- {change}")).collect();
    if changed.len() > MAX_LISTED {
        so_far += &format!("\n- and {} more", changed.len() - MAX_LISTED);
    }
    if !so_far.is_empty() {
        so_far = format!("**Changed in this task so far**, as Crewisle counts it:{so_far}\n\n");
    }
    let how = part.role.map(|role| format!("# How a {} works\n\n{}\n\n", role.id, role.how)).unwrap_or_default();
    format!(
        "You are {name}. The lead of a task has brought you in for one part of it: {why}\n\n# Your part\n\n{}\n\n{so_far}{how}\
         # Working together\n\n\
         - Begin with the work at once. The lead has looked at the project for you: what you need is above, and in the memory \
         that you were given. Open the files that are named, and others only where those lead you there. Don't look through \
         the project first. If something is missing, ask the lead instead of searching for long.\n\
         - The lead waits for you, so give each command that could take long a limit of a minute or two.\n\
         - You share this folder with {}. Change only what belongs to your part. A file that another agent is changing is \
         closed to you until its turn is over.\n\
         - If you need something from one of them to go on, or they have to know something, use message_agent. Leave out \
         thanks and status updates.\n\
         - What neither the project nor they can tell you, ask the person with ask_person. Don't guess where a wrong guess \
         would cost something, and don't try the same thing over and over.\n\
         - When your part is done, end your turn. What you say last goes to the lead as your report, so don't send it as a \
         message too. In a few sentences: what you did, how you checked it, and what is still open. If there is nothing \
         for you to do, say so and end your turn at once.",
        part.text(),
        listed(others)
    )
}

/// Whether work is too small for a second agent, by what has changed so far and the files `named`
/// for it. Without Git nobody knows.
fn is_small<'a>(changed: Option<&'a (Vec<Change>, u64)>, named: impl IntoIterator<Item = &'a str>) -> bool {
    changed.is_some_and(|(files, lines)| {
        let touched: HashSet<_> = files.iter().map(Change::path).chain(named).collect();
        touched.len() <= SMALL_FILES && *lines <= SMALL_LINES
    })
}

/// The files that a call would change, by their paths in the agent's folder where they are in it.
fn edited(session: &Session, input: &Value) -> Vec<String> {
    let inside = |path| Path::new(path).strip_prefix(&session.cwd).ok().and_then(Path::to_str).unwrap_or(path);
    describe::files(input).into_iter().map(|path| inside(path).to_owned()).collect()
}

impl Runtime {
    /// Answers one message to the server that offers the tools for the memory and for a team.
    pub fn use_tools(&self, session: &Arc<Session>, message: &Value) -> Option<Value> {
        if message["method"] == "tools/call" {
            let params = &message["params"];
            let looks = || overview::call(params).filter(|_| session.sees_all());
            let done = match tools::call(params) {
                Some(call) => Some(self.carry_out(session, call)),
                None => looks().map(|look| overview::show(self.db(), self, &session.agent_id, &look)),
            };
            if let Some(done) = done {
                let (text, failed) = match done {
                    Ok(text) => (text, false),
                    Err(error) => {
                        let (name, text) = (params["name"].as_str().unwrap_or_default(), error.to_string());
                        let outcome = Outcome::Failed(&text);
                        let hint = lock(&session.live).repeats.note(None, name, &params["arguments"], outcome);
                        (hint.map_or(text.clone(), |hint| format!("{text} {hint}")), true)
                    }
                };
                let result = json!({ "content": [{ "type": "text", "text": text }], "isError": failed });
                return Some(json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }));
            }
        }
        let mut reply = self.use_memory(session, message);
        if message["method"] == "tools/list" {
            if let Some(offered) = reply.as_mut().and_then(|reply| reply["result"]["tools"].as_array_mut()) {
                let can_run = self.can_run(session);
                offered.extend(tools::offered(can_run.as_deref()));
                if session.sees_all() {
                    offered.extend(overview::offered());
                }
            }
        }
        reply
    }

    /// The tools that a helper of this agent can run, its own first. Nothing if it can't bring one in.
    fn can_run(&self, session: &Session) -> Option<Vec<&'static str>> {
        let db = self.db();
        if session.lead_id.is_some() || !settings::load(db).is_ok_and(|settings| settings.helpers) {
            return None;
        }
        let other = match session.provider {
            Provider::Claude => Provider::Codex,
            Provider::Codex => Provider::Claude,
        };
        let has_other = store::account(db, &session.project_id, &session.account_id, other.as_str()).is_ok_and(|it| it.is_some());
        Some([session.provider].into_iter().chain(has_other.then_some(other)).map(Provider::as_str).collect())
    }

    fn carry_out(&self, session: &Arc<Session>, call: tools::Call) -> AppResult<String> {
        // One after another: two agents that are brought in at once must not both be the last one allowed.
        let _turn = lock(&self.teams().turn);
        let done = match call {
            tools::Call::BringIn { name, why, part, tool } => self.bring_in(session, &name, &why, &part, tool.as_deref()),
            tools::Call::Write { to, text, needs_answer, is_worth_it } => self.write(session, &to, &text, needs_answer, is_worth_it),
            tools::Call::Ask { question, options } => self.ask_person(session, &question, &options),
        };
        self.changed(TEAM_CHANGED);
        done
    }

    fn bring_in(&self, session: &Arc<Session>, name: &str, why: &str, part: &Part, tool: Option<&str>) -> AppResult<String> {
        let db = self.db();
        let settings = settings::load(db)?;
        if session.lead_id.is_some() {
            return no("Only the lead brings in others. Tell it with message_agent what is missing.");
        }
        if !settings.helpers {
            return no("The person has turned this off, so do it yourself.");
        }
        if why.is_empty() {
            return no("Say what in the task calls for it.");
        }
        if lock(&session.live).steps == 0 {
            return no("Look at the project first. Only then you can tell whether this task needs anyone else. Most don't.");
        }
        // Like all of the app, and easy to type after an @. What they write each other is in the person's language.
        let name = match part.role {
            Some(role) if !name.is_ascii() => role.name,
            None if !name.is_ascii() => return no("Give it an English name, as everything in Crewisle has."),
            _ => validate::name(name)?,
        };
        let team = members(db, &session.agent_id)?;
        let Some((lead, helpers)) = team.split_first() else { return no("This agent no longer exists") };
        if TAKEN.contains(&name.to_lowercase().as_str()) || name.to_lowercase() == lead.name.to_lowercase() {
            return no(format!("{name} already means someone else. Name it after what it does."));
        }
        if helpers.iter().any(|helper| helper.name.to_lowercase() == name.to_lowercase()) {
            return no(format!("{name} is in your team already and knows what it did before. Write to it with message_agent."));
        }
        let at_once = helpers.iter().map(|helper| u32::from(self.is_connected(&helper.id))).sum::<u32>();
        if at_once.max(store::brought_in(db, &lead.id)?) >= MAX_HELPERS {
            return no(format!("{MAX_HELPERS} is the most for one task. Do the rest yourself or with those you have."));
        }
        let provider = match tool {
            Some(tool) if tool != "claude" && tool != "codex" => return no("A helper runs on claude or codex."),
            Some(tool) => Provider::parse(tool),
            None => lead.provider,
        };
        let Some(account_id) = store::account(db, &lead.project_id, &lead.account_id, provider.as_str())? else {
            return no(format!("No account for {} is signed in and assigned to this project.", provider.name()));
        };
        if let Some(limit) = self.limit(&account_id)?.map(|limit| limit.used).filter(|used| *used >= TOO_MUCH_USED) {
            return no(format!("{limit:.0}% of this account's limit is used, so a helper could run out of it halfway. Do it yourself."));
        }
        let changed = changes::since_task(self.snapshots(), lead, Path::new(&session.cwd));
        if !part.may_be_small && is_small(changed.as_ref(), part.paths()) {
            return no("This is too small for a second agent, which would cost more than the work itself. Do it yourself.");
        }
        let missing: Vec<_> = part.missing().into_iter().map(String::from).collect();
        if !missing.is_empty() {
            return no(format!("{name} would have to find out again what you know already. Add what is missing: {}.", listed(&missing)));
        }
        self.ask_for_more(session, name, why)?;

        let id = Uuid::new_v4().to_string();
        let (model, effort) = match provider {
            _ if provider == lead.provider => (lead.model.clone(), lead.effort),
            Provider::Claude => (settings.default_model.clone(), settings.default_effort),
            Provider::Codex => (settings.default_codex_model.clone(), settings.default_codex_effort),
        };
        let is_demanding = part.role.is_some_and(|role| role.is_demanding);
        let model = settings.helper_model(provider, is_demanding).map(String::from).or(model);
        let worktree = lead.worktree_path.as_ref().map(|path| path.to_string_lossy().into_owned());
        let new = NewAgent {
            id: &id,
            name,
            project_id: &lead.project_id,
            account_id: &account_id,
            execution_mode: &lead.execution_mode,
            model: model.as_deref(),
            effort,
            worktree: worktree.as_deref().zip(lead.branch.as_deref()),
            lead: Some((&lead.id, why)),
        };
        agents::insert(db, &new)?;
        let others: Vec<_> = team.iter().map(|agent| name_in_team(agent).to_owned()).collect();
        let changed = changed.map(|(files, _)| files).unwrap_or_default();
        let started = self.introduce(lead, &id, why, part, &brief(name, why, part, &changed, &others));
        if let Err(error) = started {
            store::take_back(db, &id)?;
            agents::delete(db, &id)?;
            self.forget(&id);
            return Err(error);
        }
        self.event(session, "team.created", &format!("Brought in {name}. {}", short(why)), false);
        for event in [AGENTS_CHANGED, PROJECTS_CHANGED] {
            self.changed(event);
        }
        Ok(format!(
            "{name} is at work. Its report arrives here as a message, so don't wait or look for it. Go on with your own part, \
             or end your turn if there is nothing left for you until then."
        ))
    }

    /// Refuses one more helper if the task has used more than the person allows without being asked,
    /// and asks them.
    fn ask_for_more(&self, session: &Arc<Session>, name: &str, why: &str) -> AppResult<()> {
        let most = settings::load(self.db())?.team_budget.map(f64::from);
        let Some(used) = most.and_then(|most| self.used_here(session.team()).filter(|used| *used >= most)) else { return Ok(()) };
        let question =
            format!("This has used {used:.0}% of the account's current limit since your last word. May I bring in {name} as well? {why}");
        self.ask_person(session, &question, &MAY.map(String::from))?;
        no(format!(
            "Not yet. This task has used a lot already, so the person was asked whether {name} may come in. Their answer arrives \
             as a message. Go on with what doesn't depend on it, or end your turn. Call this again only if they agree."
        ))
    }

    /// Writes down that a helper was brought in, and starts it with its part.
    fn introduce(&self, lead: &Agent, id: &str, why: &str, part: &Part, brief: &str) -> AppResult<()> {
        let db = self.db();
        store::begin(db, &lead.id)?;
        let (from, to) = (Party::Agent(&lead.id), Party::Agent(id));
        store::add(db, &lead.id, &New { delivered: true, ..New::new(Kind::Created, from, to, why) })?;
        let text = part.text();
        let told = store::add(db, &lead.id, &New { delivered: true, ..New::new(Kind::Task, from, to, &text) })?;
        let mut message = store::get(db, told)?.ok_or_else(|| AppError::Internal("A message was not kept".into()))?;
        message.text = brief.into();
        let letter = store::letter(db, &[message])?;
        super::start(db, self, id, true, Some(Task { instruction: &letter, files: &[] }))?;
        agents::set_part(db, id, &part.task)
    }

    /// The account's shortest limit, as far as it is known.
    fn limit(&self, account_id: &str) -> AppResult<Option<Limit>> {
        let limits = limits::all(self.db())?.remove(account_id).unwrap_or_default();
        let is_current = |until: &str| DateTime::parse_from_rfc3339(until).is_ok_and(|until| until.to_utc() > Utc::now());
        Ok(limits.into_iter().find(|limit| is_current(&limit.resets_at)))
    }

    /// An agent has got an answer. The first one since the person's last word tells how much of the
    /// limit was used before.
    pub(super) fn count_from_here(&self, session: &Session) {
        let key = (session.team().to_owned(), session.account_id.clone());
        if lock(&self.teams().used_before).contains_key(&key) {
            return;
        }
        match self.limit(&session.account_id) {
            Ok(Some(limit)) => drop(lock(&self.teams().used_before).entry(key).or_insert(limit)),
            Ok(None) => {}
            Err(error) => keep::<()>(Err(error)),
        }
    }

    /// How much of an account's limit a team has used since the person's last word, in percent, for
    /// the account where that is the most. What others use there meanwhile counts along.
    fn used_here(&self, team: &str) -> Option<f64> {
        let before: Vec<_> = lock(&self.teams().used_before)
            .iter()
            .filter(|((of, _), _)| of == team)
            .map(|((_, account_id), before)| (account_id.clone(), before.clone()))
            .collect();
        let used = before.into_iter().filter_map(|(account_id, before)| {
            let now = self.limit(&account_id).ok()??;
            let is_same = (&now.period, &now.resets_at) == (&before.period, &before.resets_at);
            Some(if is_same { now.used - before.used } else { now.used })
        });
        used.max_by(f64::total_cmp)
    }

    /// The person has said something, and what is used counts from there.
    fn count_anew(&self, team: &str) {
        lock(&self.teams().used_before).retain(|(of, _), _| of != team);
    }

    fn write(&self, session: &Arc<Session>, to: &str, text: &str, needs_answer: bool, is_worth_it: bool) -> AppResult<String> {
        let db = self.db();
        let (team, me) = (session.team(), session.agent_id.as_str());
        let members = members(db, team)?;
        let to = to.trim_start_matches('@').to_lowercase();
        if matches!(to.as_str(), "person" | "user" | "you" | "human") {
            return no("Ask the person with ask_person. They also read what you say at the end of your turn.");
        }
        let found = members.iter().find(|agent| name_in_team(agent).to_lowercase() == to || agent.name.to_lowercase() == to);
        let Some(recipient) = found.filter(|agent| agent.id != me) else {
            let names: Vec<_> = members.iter().filter(|agent| agent.id != me).map(|agent| name_in_team(agent).to_owned()).collect();
            return no(if names.is_empty() {
                "You work alone, so there is nobody to write to.".into()
            } else {
                format!("There is nobody of that name. Your team: {}.", listed(&names))
            });
        };
        if text.is_empty() {
            return no("Say what it has to know.");
        }
        let name = name_in_team(recipient);
        if store::repeats(db, team, me, &recipient.id, text)? {
            return no(format!("You have written {name} exactly this before. Don't repeat it: go on without it, or ask the person."));
        }
        let is_here = self.is_connected(&recipient.id);
        if !is_here && recipient.lead_id.is_none() {
            return no("The lead is not running.");
        }
        if !is_here && store::was_stopped(db, team, &recipient.id)? {
            return no(format!("The person has stopped {name}. Go on without it, or ask them."));
        }
        let at_work = members.iter().map(|agent| u32::from(agent.lead_id.is_some() && self.is_connected(&agent.id))).sum::<u32>();
        if !is_here && at_work >= MAX_HELPERS {
            return no(format!("{MAX_HELPERS} agents are at work besides the lead, which is the most. Wait for a report first."));
        }

        // To have it work again is as much as bringing it in.
        if !is_here && me == team {
            let changed = changes::since_task(self.snapshots(), &members[0], Path::new(&session.cwd));
            if !is_worth_it && is_small(changed.as_ref(), []) {
                return no(format!(
                    "{name} has finished, and waking it costs the person about as much as a task of its own. This is too small for \
                     that, so do it yourself."
                ));
            }
            self.ask_for_more(session, name, &short(text))?;
        }

        let talk = store::talk(db, team, me, &recipient.id)?;
        let with_lead = [me, &recipient.id].contains(&team);
        if let (Talk::Stuck(count), false) = (&talk, with_lead) {
            // Two helpers can't settle it, so what one of them was about to say goes to the lead.
            let text = format!(
                "{name} and I have written each other {count} messages and don't get further. Please decide, and tell us both. \
                 I was about to write: {text}"
            );
            store::add(db, team, &New::new(Kind::Question, Party::Agent(me), Party::Agent(team), &text))?;
            self.deliver(team);
            return Ok(format!(
                "This was not sent. You and {name} have written {count} messages without getting further, so the lead was asked to \
                 decide. Go on with what doesn't depend on it, or end your turn: the decision arrives as a message."
            ));
        }
        // Asking back is no answer yet.
        let answers = if needs_answer { None } else { store::answered(db, team, &recipient.id, me)? };
        let kind = match () {
            () if needs_answer => Kind::Question,
            () if answers.is_some() => Kind::Answer,
            // Whatever the lead asks for, it hears what came of it.
            () if me == team => Kind::Task,
            () => Kind::Note,
        };
        let new = New { reply_to: answers, ..New::new(kind, Party::Agent(me), Party::Agent(&recipient.id), text) };
        store::add(db, team, &new)?;
        let question = match talk {
            Talk::Fine => None,
            Talk::Stuck(count) => {
                let who = members.iter().find(|agent| agent.lead_id.is_some() && [me, &recipient.id].contains(&agent.id.as_str()));
                let who = who.map_or(name, name_in_team);
                Some(format!("Lead and {who} have written each other {count} messages and don't get further. The last one: {text}"))
            }
            Talk::Endless(count) => {
                Some(format!("Your agents have written each other {count} messages since your last word. The last one: {text}"))
            }
        };
        if let Some(question) = question {
            self.hold(team, &question)?;
        }
        if store::is_held(db, team)? {
            return Ok("The person was asked whether your team should go on like this. Your message waits until they answer. \
                       End your turn."
                .into());
        }
        self.deliver(&recipient.id);
        Ok(if needs_answer {
            format!("Sent. The answer of {name} arrives as a message. Go on with what doesn't depend on it, or end your turn.")
        } else {
            "Sent.".into()
        })
    }

    /// Lets nobody of a team read what the others write until the person has said how to go on.
    fn hold(&self, team: &str, question: &str) -> AppResult<()> {
        let db = self.db();
        if store::is_held(db, team)? {
            return Ok(());
        }
        let options = [GO_ON.to_owned(), STOP.to_owned()];
        store::add(db, team, &New { options: &options, ..New::new(Kind::Question, Party::Crewisle, Party::Person, question) })?;
        if let Some(lead) = self.running(team) {
            self.ask_next(&lead);
            self.event(&lead, "agent.question", &short(question), false);
        }
        Ok(())
    }

    fn ask_person(&self, session: &Arc<Session>, question: &str, options: &[String]) -> AppResult<String> {
        let (db, team) = (self.db(), session.team());
        if question.is_empty() {
            return no("Say what you want to know.");
        }
        if store::asks_person(db, team, &session.agent_id)?.iter().any(|open| open.sender == "agent") {
            return no("The person has not answered your last question yet. End your turn: their answer arrives as a message.");
        }
        let options = &options[..options.len().min(4)];
        let new = New { options, ..New::new(Kind::Question, Party::Agent(&session.agent_id), Party::Person, question) };
        store::add(db, team, &new)?;
        lock(&session.live).asked = None;
        self.ask_next(session);
        self.event(session, "agent.question", &short(question), false);
        Ok("The person sees it now. Their answer arrives as a message. Go on with what doesn't depend on it, or end your turn. \
            Don't wait for it."
            .into())
    }

    /// Shows the first question that an agent has for the person and that is not answered. One in
    /// its terminal goes first, since the agent can't go on beside it.
    pub(super) fn ask_next(&self, session: &Session) {
        let asked = store::asks_person(self.db(), session.team(), &session.agent_id).unwrap_or_default();
        let is_taken = lock(&session.live).question.as_ref().is_some_and(|open| open.message.is_none());
        if let Some(first) = asked.first().filter(|_| !is_taken) {
            self.ask(session, Question::of_message(first.id, &short(&first.text), &first.created_at));
        }
    }

    /// What agents wait for the person to answer here, by agent. A question in a terminal is none of it.
    pub fn questions(&self) -> AppResult<HashMap<String, Message>> {
        let mut questions = HashMap::new();
        for (agent_id, id) in self.asked_here() {
            if let Some(question) = store::get(self.db(), id)?.filter(|question| question.is_open) {
                questions.insert(agent_id, question);
            }
        }
        Ok(questions)
    }

    /// Answers with one of the choices that came with the question.
    pub fn choose(&self, id: i64, option: usize) -> AppResult<()> {
        let question = store::get(self.db(), id)?;
        match question.as_ref().and_then(|question| question.options.get(option)) {
            Some(answer) => self.answer(id, answer),
            None => no("This is none of the answers"),
        }
    }

    /// Takes in what the person answered to a question. The agent reads it as its next message.
    fn answer(&self, id: i64, answer: &str) -> AppResult<()> {
        let db = self.db();
        let answer = answer.trim();
        let question = store::get(db, id)?.filter(|message| message.is_open && message.recipient == "person");
        let Some(question) = question else { return no("This question was already answered") };
        if answer.is_empty() {
            return no("Write an answer first");
        }
        let team = self.team_of_message(id)?;
        let asker = question.sender_id.as_deref().unwrap_or(&team);
        let from_crewisle = question.sender == "crewisle";
        let is_choice = from_crewisle && [GO_ON, STOP].contains(&answer);
        let to = if is_choice { Party::Team } else { Party::Agent(asker) };
        let new = New { reply_to: Some(id), ..New::new(Kind::Answer, Party::Person, to, answer) };
        store::add(db, &team, &new)?;
        store::close(db, id)?;
        self.count_anew(&team);
        self.changed(TEAM_CHANGED);
        if is_choice && answer == STOP {
            return self.stop(&team);
        }
        if let Some(session) = self.running(asker) {
            {
                let mut live = lock(&session.live);
                live.repeats.forget();
                live.question.take_if(|open| open.message == Some(id));
            }
            self.update(&session, Status::Running, Some("Has your answer"));
            self.ask_next(&session);
            self.event(&session, "agent.answered", &short(&format!("Answered: {}", question.text)), false);
        }
        if from_crewisle {
            self.deliver_all(&team);
        } else {
            self.deliver(asker);
        }
        Ok(())
    }

    fn team_of_message(&self, id: i64) -> AppResult<String> {
        let sql = "SELECT lead_id FROM team_messages WHERE id = ?1";
        Ok(self.db().lock()?.query_row(sql, [id], |row| row.get(0))?)
    }

    /// The person has written to an agent by themselves, here or in its terminal. That answers what
    /// it asked them, and lets a team that was held go on.
    pub(super) fn heard(&self, session: &Session, words: &str) {
        let (db, team, agent_id) = (self.db(), session.team(), session.agent_id.as_str());
        self.count_anew(team);
        let hear = || -> AppResult<bool> {
            let asked = store::asks_person(db, team, agent_id)?;
            for question in &asked {
                store::close(db, question.id)?;
            }
            if asked.is_empty() && !store::has_helpers(db, team)? {
                return Ok(false);
            }
            if !store::was_told(db, team, words)? {
                let reply_to = asked.last().map(|question| question.id);
                let kind = if reply_to.is_some() { Kind::Answer } else { Kind::Note };
                let (from, to) = (Party::Person, Party::Agent(agent_id));
                store::add(db, team, &New { reply_to, delivered: true, ..New::new(kind, from, to, words) })?;
            }
            self.changed(TEAM_CHANGED);
            Ok(asked.iter().any(|question| question.sender == "crewisle"))
        };
        match hear() {
            Ok(true) => self.deliver_all(team),
            Ok(false) => {}
            Err(error) => keep::<()>(Err(error)),
        }
    }

    /// Reminds a lead of the team it has, along with the person's next words. An agent without one
    /// is told nothing.
    pub(super) fn roster(&self, session: &Session) -> Option<String> {
        if session.lead_id.is_some() {
            return None;
        }
        let team = members(self.db(), &session.agent_id).ok()?;
        let helpers: Vec<_> = team.iter().skip(1).map(|helper| {
            let state = if self.is_connected(&helper.id) { "is here" } else { "has finished, and goes on when you write to it" };
            format!("- {}: {}. It {state}.", helper.name, helper.purpose.as_deref().unwrap_or_default().trim_end_matches('.'))
        }).collect();
        (!helpers.is_empty()).then(|| {
            format!(
                "Your team from before. Each knows what it did, so write to one with message_agent if this needs it, and to none \
                 if it doesn't.\n{}",
                helpers.join("\n")
            )
        })
    }

    /// What an agent is told along with the person's words, for it to think of those who could help.
    pub(super) fn choice(&self, session: &Session) -> Option<String> {
        self.can_run(session).map(|_| tools::CHOOSE.into())
    }

    /// Takes in that an agent's turn is over, and passes on what it said at the end. What it has begun
    /// itself can go on `aside`, and its part is not done before that.
    pub(super) fn turn_over(&self, session: &Session, said: &str, aside: Option<&str>) -> Over {
        let (db, team, me) = (self.db(), session.team(), session.agent_id.as_str());
        if aside.is_none() {
            self.release(me);
        }
        let unread = {
            let mut live = lock(&session.live);
            live.working = live.unread.is_some();
            // Claude Code reads it now and says nothing about that. Codex does.
            if session.provider == Provider::Claude { live.unread.take() } else { live.unread }
        };
        let look = || -> AppResult<Over> {
            let mut end = store::end_turn(db, team, me, said, unread, aside.is_some())?;
            for agent in &end.told {
                self.deliver(agent);
            }
            if unread.is_some() {
                return Ok(Over::Reads);
            }
            if !store::mail(db, team, me)?.is_empty() {
                return Ok(Over::Waits("Has a message to read".into()));
            }
            // What Crewisle asks about a team is the lead's to wait for.
            if !end.waits_for.iter().any(|name| name == "you") && !store::asks_person(db, team, me)?.is_empty() {
                end.waits_for.push("you".into());
            }
            end.waits_for.extend(aside.map(String::from));
            let is_done = end.waits_for.is_empty();
            let leads = session.lead_id.is_none() && store::has_helpers(db, team)?;
            let is_team = leads || session.lead_id.is_some();
            let was_told = is_team && store::tell_person(db, team, me, said, leads && is_done, !end.told.is_empty())?;
            Ok(if is_done {
                Over::Done { quiet: session.lead_id.is_some() && !was_told }
            } else {
                Over::Waits(format!("Waits for {}", listed(&end.waits_for)))
            })
        };
        let over = look().unwrap_or_else(|error| {
            keep::<()>(Err(error));
            Over::Done { quiet: false }
        });
        self.changed(TEAM_CHANGED);
        over
    }

    /// Whether an agent is at its prompt with nothing to do there, and the person has nothing written in it.
    fn is_free(&self, agent: &Agent) -> bool {
        let Some(session) = self.session(&agent.id).filter(|_| self.is_connected(&agent.id)) else { return false };
        let live = lock(&session.live);
        let is_idle = agent.status == Status::WaitingInput && live.question.is_none() && !live.draft;
        agent.status == Status::Completed || is_idle
    }

    /// Ends the sessions of helpers that have nothing to do once the whole work is done. Each goes on
    /// with its conversation when someone writes to it.
    pub(super) fn dismiss(&self, team: &str) {
        let (runtime, team) = (self.clone(), team.to_owned());
        thread::spawn(move || {
            let helpers = members(runtime.db(), &team).unwrap_or_default().into_iter().skip(1);
            for helper in helpers.filter(|helper| runtime.is_free(helper)) {
                // Nobody writes to it meanwhile.
                let _turn = lock(&runtime.teams().turn);
                if store::mail(runtime.db(), &team, &helper.id).is_ok_and(|mail| mail.is_empty()) {
                    keep(runtime.stop(&helper.id));
                }
            }
        });
    }

    /// An agent can't go on with what it was asked for. Whoever waits for it is told.
    pub(super) fn is_out(&self, session: &Session, why: &str) {
        self.release(&session.agent_id);
        let name = agents::get(self.db(), &session.agent_id).map_or_else(|_| "An agent".into(), |agent| agent.name);
        let why = format!(
            "{name} {why}. Nothing more comes from it by itself. Go on without it, have it try again with message_agent if \
             that makes sense, or ask the person."
        );
        match store::give_up(self.db(), session.team(), &session.agent_id, &why) {
            Ok(told) => told.iter().for_each(|agent| self.deliver(agent)),
            Err(error) => keep::<()>(Err(error)),
        }
        self.changed(TEAM_CHANGED);
    }

    /// Once the lead has ended, nobody is left to report to.
    pub(super) fn lead_ended(&self, team: &str) {
        keep(store::disband(self.db(), Some(team)));
        self.changed(TEAM_CHANGED);
        for helper in members(self.db(), team).unwrap_or_default().into_iter().skip(1) {
            let runtime = self.clone();
            thread::spawn(move || keep(runtime.stop(&helper.id)));
        }
    }

    /// Ends what a team is at, and waits for that.
    pub fn stop_helpers(&self, team: &str) -> AppResult<()> {
        let helpers: Vec<_> = members(self.db(), team)?.into_iter().skip(1).collect();
        store::disband(self.db(), Some(team))?;
        thread::scope(|scope| {
            let stops: Vec<_> = helpers.iter().map(|helper| scope.spawn(|| self.stop(&helper.id))).collect();
            stops.into_iter().try_for_each(|stop| stop.join().unwrap_or(Ok(())))
        })?;
        // What one of them has said meanwhile is for nobody any more.
        store::disband(self.db(), Some(team))
    }

    /// Has a lead begin without a team. The one it has stays with the conversation it leaves.
    pub fn leave_team(&self, lead: &str, conversation: Option<&str>) -> AppResult<()> {
        let earlier = lock(&self.teams().stayed).remove(lead);
        self.switch(lead, earlier.as_deref().or(conversation), None)
    }

    fn switch(&self, lead: &str, from: Option<&str>, to: Option<&str>) -> AppResult<()> {
        store::switch(self.db(), lead, from, to)?;
        for event in [TEAM_CHANGED, AGENTS_CHANGED, PROJECTS_CHANGED] {
            self.changed(event);
        }
        Ok(())
    }

    /// The person may have cleared the conversation of a lead in its terminal, or gone back to
    /// another. Its team stays with the one it was in. While someone is still at work, that would
    /// end it, so it is looked at again with the person's next words.
    pub(super) fn take_along(&self, lead: &str, from: Option<&str>) -> AppResult<()> {
        let (db, stayed) = (self.db(), &self.teams().stayed);
        let _turn = lock(&self.teams().turn);
        let from = lock(stayed).remove(lead).or(from.map(String::from));
        let to = agents::get(db, lead)?.conversation;
        if to == from {
            return Ok(());
        }
        let helpers: Vec<_> = members(db, lead)?.into_iter().skip(1).collect();
        if !helpers.is_empty() {
            // Without a conversation to go back to, the team would be out of reach.
            let Some(from) = &from else { return Ok(()) };
            if helpers.iter().any(|helper| self.is_connected(&helper.id) && helper.status != Status::Completed) {
                lock(stayed).insert(lead.to_owned(), from.clone());
                return Ok(());
            }
        }
        store::disband(db, Some(lead))?;
        self.switch(lead, from.as_deref(), to.as_deref())?;
        for helper in helpers.into_iter().filter(|helper| self.is_connected(&helper.id)) {
            let runtime = self.clone();
            thread::spawn(move || keep(runtime.stop(&helper.id)));
        }
        Ok(())
    }

    pub(super) fn disband_all(&self) -> AppResult<()> {
        store::disband(self.db(), None)
    }

    fn deliver_all(&self, team: &str) {
        for member in members(self.db(), team).unwrap_or_default() {
            self.deliver(&member.id);
        }
    }

    /// Types what was written to an agent into its prompt, as soon as nothing else has the keyboard.
    fn deliver(&self, agent_id: &str) {
        if self.is_closing() || !lock(&self.teams().delivering).insert(agent_id.to_owned()) {
            return; // It is looked after already.
        }
        let (runtime, agent_id) = (self.clone(), agent_id.to_owned());
        thread::spawn(move || {
            let mut pause = FIRST_PAUSE;
            loop {
                let is_done = runtime.is_closing() || runtime.deliver_now(&agent_id).unwrap_or_else(|error| {
                    keep::<()>(Err(error));
                    true
                });
                if is_done {
                    // What was written since then counts too: it is stored before this is asked for.
                    let mut delivering = lock(&runtime.teams().delivering);
                    if runtime.is_closing() || runtime.has_no_mail(&agent_id) {
                        delivering.remove(&agent_id);
                        return;
                    }
                }
                thread::sleep(pause);
                pause = (pause * 2).min(LONGEST_PAUSE);
            }
        });
    }

    fn has_no_mail(&self, agent_id: &str) -> bool {
        let Ok(agent) = agents::get(self.db(), agent_id) else { return true };
        store::mail(self.db(), agent.lead_id.as_deref().unwrap_or(agent_id), agent_id).map_or(true, |mail| mail.is_empty())
    }

    /// Returns whether there is nothing left to type.
    fn deliver_now(&self, agent_id: &str) -> AppResult<bool> {
        let db = self.db();
        let Ok(agent) = agents::get(db, agent_id) else { return Ok(true) };
        let team = agent.lead_id.as_deref().unwrap_or(agent_id);
        let mail = store::mail(db, team, agent_id)?;
        let (Some(first), Some(last)) = (mail.first(), mail.last()) else { return Ok(true) };
        let letter = store::letter(db, &mail)?;
        if let Some(session) = self.running(agent_id) {
            {
                let mut live = lock(&session.live);
                let is_lost = !live.working && live.last_report.elapsed() > LOST_AFTER;
                // What the person has begun to type would be sent along.
                if live.draft || live.status == Status::Starting || (live.unread.is_some() && !is_lost) {
                    return Ok(false);
                }
                live.unread = Some(first.id);
            }
            if self.instruct(agent_id, &letter, &[]).is_err() {
                lock(&session.live).unread = None;
                return Ok(false);
            }
            store::delivered(db, &mail)?;
        } else {
            let last_session = self.session(agent_id);
            if last_session.is_some_and(|it| it.is_paused() && lock(&it.live).last_report.elapsed() < LOST_AFTER) {
                return Ok(false); // It is back in a moment.
            }
            store::delivered(db, &mail)?;
            if first.sender == "crewisle" && mail.len() == 1 {
                return Ok(true); // That alone is no reason to start it again.
            }
            if let Err(error) = super::start(db, self, agent_id, false, Some(Task { instruction: &letter, files: &[] })) {
                let why = format!("{} could not be started: {error}", agent.name);
                for asker in store::give_up(db, team, agent_id, &why)? {
                    self.deliver(&asker);
                }
                self.changed(TEAM_CHANGED);
                return Ok(true);
            }
        }
        if agent.lead_id.is_some() && last.kind == Kind::Task {
            agents::set_part(db, agent_id, &last.text)?;
        }
        self.changed(AGENTS_CHANGED);
        self.changed(TEAM_CHANGED);
        Ok(true)
    }

    /// Closes the files of a call to the rest of the team, until the agent's turn is over. Returns
    /// why it can't, if another agent is at one of them.
    pub(super) fn claim(&self, session: &Session, tool: &str, input: &Value) -> Option<String> {
        if !describe::edits_files(tool) {
            return None;
        }
        let paths = edited(session, input);
        let mut claims = lock(&self.teams().claims);
        let key = |path: &String| (session.team().to_owned(), path.clone());
        let taken = paths.iter().find_map(|path| {
            let owner = claims.get(&key(path)).filter(|owner| **owner != session.agent_id)?;
            Some((path, owner.clone()))
        });
        if let Some((path, owner)) = taken {
            drop(claims);
            let owner = agents::get(self.db(), &owner);
            let owner = owner.map_or_else(|_| "Another agent".into(), |agent| name_in_team(&agent).to_owned());
            return Some(format!(
                "{owner} is changing {path} right now, and only one agent changes a file at a time. Go on elsewhere, or tell \
                 {owner} with message_agent what should change there. It is free again when the turn of {owner} is over."
            ));
        }
        claims.extend(paths.iter().map(|path| (key(path), session.agent_id.clone())));
        None
    }

    fn release(&self, agent_id: &str) {
        lock(&self.teams().claims).retain(|_, owner| owner != agent_id);
    }

    /// Remembers who changed a file, for the list of changes. Without a team there is no question.
    pub(super) fn note_edit(&self, session: &Session, input: &Value) {
        let (db, team) = (self.db(), session.team());
        if session.lead_id.is_some() || store::has_helpers(db, team).unwrap_or_default() {
            for path in edited(session, input) {
                keep(store::note_file(db, team, &path, &session.agent_id));
            }
            self.changed(TEAM_CHANGED);
        }
    }

    /// The person has given the lead something new, and only what is changed from now on counts.
    pub(super) fn forget_edits(&self, session: &Session) {
        if session.lead_id.is_none() {
            keep(store::forget_files(self.db(), &session.agent_id));
        }
    }
}

/// Whom a prompt is from that Crewisle has typed for someone else.
pub(super) use store::letter_from;
pub(super) use store::aside;

/// Gives all running agents of a team the same words, along with files.
fn tell(db: &Db, runtime: &Runtime, team: &str, words: &str, files: &[String]) -> AppResult<()> {
    let words = words.trim();
    if words.is_empty() {
        return no("A task can't be empty");
    }
    // Before any of them reports that it arrived.
    let message = store::add(db, team, &New::new(Kind::Note, Party::Person, Party::Team, words))?;
    let (mut problem, mut is_told) = (None, false);
    for member in members(db, team)?.into_iter().filter(|member| runtime.is_connected(&member.id)) {
        let given = super::runtime::folder(&member).and_then(|folder| runtime.attachments().give(files, &member.id, &folder));
        match given.and_then(|given| runtime.instruct(&member.id, words, &given)) {
            Ok(()) => is_told = true,
            Err(error) => problem = Some(AppError::Invalid(format!("{} was not told. {error}", name_in_team(&member)))),
        }
    }
    if is_told {
        runtime.attachments().release(files);
    } else {
        store::remove(db, message)?;
        problem.get_or_insert_with(|| AppError::Invalid("No agent of this team is running".into()));
    }
    runtime.changed(TEAM_CHANGED);
    problem.map_or(Ok(()), Err)
}

#[tauri::command(async)]
pub fn get_team(db: State<'_, Db>, id: String) -> AppResult<Team> {
    Ok(Team { messages: store::list(&db, &id)?, files: store::files(&db, &id)? })
}

#[tauri::command(async)]
pub fn tell_team(db: State<'_, Db>, runtime: State<'_, Runtime>, id: String, words: String, files: Vec<String>) -> AppResult<()> {
    tell(&db, &runtime, &id, &words, &files)
}

#[tauri::command(async)]
pub fn answer_question(runtime: State<'_, Runtime>, id: i64, answer: String) -> AppResult<()> {
    runtime.answer(id, &answer)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod with_tools;
