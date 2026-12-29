//! What the members of a team wrote each other, and the rules that follow from it alone. Nothing
//! here runs an agent. A team goes by the id of its lead.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::{
    database::{now, Database},
    error::AppResult,
    hooks::describe::short,
    memory::clip,
    redact::redact,
};

/// How many messages two agents may write each other without getting further, before someone else
/// has a say: the lead between two helpers, and otherwise the person.
const HELPERS_TALK: i64 = 6;
const LEAD_TALK: i64 = 12;
/// The same for all agents of a team together, since the person's last word. A larger team has more
/// to say, so there it is this many for each helper.
const TEAM_TALK: i64 = 40;
const EACH_TALKS: i64 = 10;
const MAX_TEXT: usize = 12_000;
/// As many of the latest as someone reads.
const SHOWN: u32 = 500;
/// Starts every prompt that Crewisle writes for someone else.
const LETTER: &str = "Message through Crewisle from ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// No message: the sender brought the recipient in.
    Created,
    Task,
    Question,
    Answer,
    Report,
    Note,
}

impl Kind {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Created, "created"),
        (Self::Task, "task"),
        (Self::Question, "question"),
        (Self::Answer, "answer"),
        (Self::Report, "report"),
        (Self::Note, "note"),
    ];

    pub fn as_str(self) -> &'static str {
        Self::ALL.iter().find(|(kind, _)| *kind == self).map_or("note", |(_, text)| text)
    }

    fn parse(text: &str) -> Self {
        Self::ALL.iter().find(|(_, known)| *known == text).map_or(Self::Note, |(kind, _)| *kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Party<'a> {
    Person,
    Crewisle,
    Agent(&'a str),
    /// Everyone in it at once.
    Team,
}

impl<'a> Party<'a> {
    fn columns(self) -> (&'static str, Option<&'a str>) {
        match self {
            Self::Person => ("person", None),
            Self::Crewisle => ("crewisle", None),
            Self::Agent(id) => ("agent", Some(id)),
            Self::Team => ("team", None),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: i64,
    pub kind: Kind,
    /// `person`, `agent`, or `crewisle` itself.
    pub sender: String,
    pub sender_id: Option<String>,
    pub sender_name: Option<String>,
    /// `person`, `agent`, or the whole `team`.
    pub recipient: String,
    pub recipient_id: Option<String>,
    pub recipient_name: Option<String>,
    pub reply_to: Option<i64>,
    pub text: String,
    pub options: Vec<String>,
    /// Someone still waits for what comes of it.
    pub is_open: bool,
    pub is_delivered: bool,
    pub created_at: String,
}

pub struct New<'a> {
    pub kind: Kind,
    pub from: Party<'a>,
    pub to: Party<'a>,
    pub text: &'a str,
    pub options: &'a [String],
    pub reply_to: Option<i64>,
    /// It has been read, or is about to be, and does not have to be typed for anyone.
    pub delivered: bool,
}

impl<'a> New<'a> {
    pub fn new(kind: Kind, from: Party<'a>, to: Party<'a>, text: &'a str) -> Self {
        Self { kind, from, to, text, options: &[], reply_to: None, delivered: false }
    }
}

const SELECT: &str = "SELECT m.id, m.kind, m.sender, m.sender_id,
           iif(m.sender_id = m.lead_id, 'Lead', ifnull(s.name, m.sender_name)), m.recipient, m.recipient_id,
           iif(m.recipient_id = m.lead_id, 'Lead', ifnull(r.name, m.recipient_name)), m.reply_to, m.text, m.options,
           m.settled_at IS NULL AND m.kind IN ('task', 'question'), m.delivered_at IS NOT NULL, m.created_at
    FROM team_talk m LEFT JOIN agents s ON s.id = m.sender_id LEFT JOIN agents r ON r.id = m.recipient_id";

fn from_row(row: &Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: row.get(0)?,
        kind: Kind::parse(&row.get::<_, String>(1)?),
        sender: row.get(2)?,
        sender_id: row.get(3)?,
        sender_name: row.get(4)?,
        recipient: row.get(5)?,
        recipient_id: row.get(6)?,
        recipient_name: row.get(7)?,
        reply_to: row.get(8)?,
        text: row.get(9)?,
        options: row.get::<_, Option<String>>(10)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
        is_open: row.get(11)?,
        is_delivered: row.get(12)?,
        created_at: row.get(13)?,
    })
}

fn query(connection: &Connection, rest: &str, values: impl rusqlite::Params) -> AppResult<Vec<Message>> {
    let mut statement = connection.prepare(&format!("{SELECT} {rest}"))?;
    let messages = statement.query_map(values, from_row)?;
    Ok(messages.collect::<Result<_, _>>()?)
}

fn insert(connection: &Connection, lead_id: &str, new: &New) -> AppResult<i64> {
    let ((sender, sender_id), (recipient, recipient_id)) = (new.from.columns(), new.to.columns());
    let options = if new.options.is_empty() { None } else { Some(serde_json::to_string(new.options)?) };
    // Nobody types what is for the person.
    let delivered = (new.delivered || !matches!(new.to, Party::Agent(_))).then(now);
    connection.execute(
        "INSERT INTO team_messages (lead_id, kind, sender, sender_id, sender_name, recipient, recipient_id, recipient_name,
                                    reply_to, text, options, created_at, delivered_at)
         VALUES (?1, ?2, ?3, ?4, (SELECT name FROM agents WHERE id = ?4), ?5, ?6, (SELECT name FROM agents WHERE id = ?6),
                 ?7, ?8, ?9, ?10, ?11)",
        params![
            lead_id,
            new.kind.as_str(),
            sender,
            sender_id,
            recipient,
            recipient_id,
            new.reply_to,
            redact(&clip(new.text.trim(), MAX_TEXT)),
            options,
            now(),
            delivered
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

fn settle(connection: &Connection, id: i64) -> AppResult<()> {
    connection.execute("UPDATE team_messages SET settled_at = ?2 WHERE id = ?1 AND settled_at IS NULL", params![id, now()])?;
    Ok(())
}

pub fn add(db: &Database, lead_id: &str, new: &New) -> AppResult<i64> {
    insert(&*db.lock()?, lead_id, new)
}

/// The latest messages of a team, oldest first. The task that a team was made for is older than what
/// its lead had asked before that.
pub fn list(db: &Database, lead_id: &str) -> AppResult<Vec<Message>> {
    let connection = db.lock()?;
    let latest = "WHERE m.lead_id = ?1 AND m.id > ifnull(
                      (SELECT id FROM team_talk WHERE lead_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2), 0)
                  ORDER BY m.created_at, m.id";
    query(&connection, latest, params![lead_id, SHOWN])
}

pub fn get(db: &Database, id: i64) -> AppResult<Option<Message>> {
    let connection = db.lock()?;
    Ok(query(&connection, "WHERE m.id = ?1", [id])?.pop())
}

/// Forgets what was written to and by an agent that could not be brought in after all.
pub fn take_back(db: &Database, agent_id: &str) -> AppResult<()> {
    db.lock()?.execute("DELETE FROM team_messages WHERE recipient_id = ?1 OR sender_id = ?1", [agent_id])?;
    Ok(())
}

pub fn remove(db: &Database, id: i64) -> AppResult<()> {
    db.lock()?.execute("DELETE FROM team_messages WHERE id = ?1", [id])?;
    Ok(())
}

/// Whether the agent leads others. One that was brought in has a lead instead.
pub fn has_helpers(db: &Database, agent_id: &str) -> AppResult<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM agents WHERE lead_id = ?1 AND aside IS NULL)";
    Ok(db.lock()?.query_row(sql, [agent_id], |row| row.get(0))?)
}

/// Adds what the person has asked of the lead, if it had no team then.
pub fn begin(db: &Database, lead_id: &str) -> AppResult<()> {
    db.lock()?.execute(
        "INSERT INTO team_messages (lead_id, kind, sender, recipient, recipient_id, recipient_name, text, created_at, delivered_at)
         SELECT a.id, 'note', 'person', 'agent', a.id, a.name, t.title, t.created_at, t.created_at
         FROM agents a JOIN tasks t ON t.agent_id = a.id
         WHERE a.id = ?1 AND NOT EXISTS (
             SELECT 1 FROM team_talk m WHERE m.lead_id = ?1 AND m.sender = 'person' AND m.created_at >= t.created_at
                                                 AND (m.kind = 'note' OR m.text = t.title))
         ORDER BY t.created_at DESC, t.rowid DESC LIMIT 1",
        [lead_id],
    )?;
    Ok(())
}

/// What came last from the person. Everything that is counted here starts again after it.
fn last_word(connection: &Connection, lead_id: &str) -> AppResult<i64> {
    let sql = "SELECT ifnull(max(id), 0) FROM team_talk WHERE lead_id = ?1 AND sender = 'person'";
    Ok(connection.query_row(sql, [lead_id], |row| row.get(0))?)
}

/// Whether these are the words that the person has just told the whole team.
pub fn was_told(db: &Database, lead_id: &str, words: &str) -> AppResult<bool> {
    let sql = "SELECT recipient = 'team' AND text = ?2 FROM team_talk WHERE lead_id = ?1 AND sender = 'person'
               ORDER BY id DESC LIMIT 1";
    let text = redact(&clip(words.trim(), MAX_TEXT));
    Ok(db.lock()?.query_row(sql, [lead_id, &text], |row| row.get(0)).optional()?.unwrap_or(false))
}

/// How many agents were brought in since then.
pub fn brought_in(db: &Database, lead_id: &str) -> AppResult<u32> {
    let connection = db.lock()?;
    let sql = "SELECT count(*) FROM team_talk WHERE lead_id = ?1 AND kind = 'created' AND id > ?2";
    Ok(connection.query_row(sql, params![lead_id, last_word(&connection, lead_id)?], |row| row.get(0))?)
}

/// Whether the person stopped this agent and has said nothing since.
pub fn was_stopped(db: &Database, lead_id: &str, agent_id: &str) -> AppResult<bool> {
    let sql = "SELECT EXISTS (
                   SELECT 1 FROM agents a JOIN agent_sessions s ON s.agent_id = a.id
                   WHERE a.id = ?2 AND a.status = 'stopped' AND s.end_reason = 'stopped'
                         AND s.ended_at >= ifnull((SELECT max(created_at) FROM team_talk
                                                  WHERE lead_id = ?1 AND sender = 'person'), ''))";
    Ok(db.lock()?.query_row(sql, [lead_id, agent_id], |row| row.get(0))?)
}

/// How a talk goes, before one more message in it.
#[derive(Debug, PartialEq)]
pub enum Talk {
    Fine,
    /// The two have written each other this often and don't get further.
    Stuck(i64),
    /// The whole team has.
    Endless(i64),
}

pub fn talk(db: &Database, lead_id: &str, one: &str, two: &str) -> AppResult<Talk> {
    let connection = db.lock()?;
    let start = last_word(&connection, lead_id)?;
    let between = "FROM team_talk
                   WHERE lead_id = ?1 AND id > ?2 AND sender = 'agent' AND recipient = 'agent' AND kind != 'created'";
    let written = format!("SELECT count(*) {between}");
    let in_team = format!("SELECT count(*), count(DISTINCT iif(sender_id = ?1, recipient_id, sender_id)) {between}");
    let (all, helpers): (i64, i64) =
        connection.query_row(&in_team, params![lead_id, start], |row| Ok((row.get(0)?, row.get(1)?)))?;
    if all >= TEAM_TALK.max(helpers * EACH_TALKS) {
        return Ok(Talk::Endless(all));
    }
    let with_lead = [one, two].contains(&lead_id);
    // Two helpers go on with what the lead has decided for them.
    let decided = "SELECT ifnull(max(id), 0) FROM team_talk WHERE lead_id = ?1 AND sender_id = ?1 AND recipient_id IN (?2, ?3)";
    let start = if with_lead { start } else { start.max(connection.query_row(decided, [lead_id, one, two], |row| row.get(0))?) };
    let pair = format!("{written} AND ((sender_id = ?3 AND recipient_id = ?4) OR (sender_id = ?4 AND recipient_id = ?3))");
    let both: i64 = connection.query_row(&pair, params![lead_id, start, one, two], |row| row.get(0))?;
    Ok(if both >= if with_lead { LEAD_TALK } else { HELPERS_TALK } { Talk::Stuck(both) } else { Talk::Fine })
}

/// Whether one has written the other exactly this since the person's last word.
pub fn repeats(db: &Database, lead_id: &str, from: &str, to: &str, text: &str) -> AppResult<bool> {
    let connection = db.lock()?;
    let sql = "SELECT EXISTS (SELECT 1 FROM team_talk
                              WHERE lead_id = ?1 AND id > ?2 AND sender_id = ?3 AND recipient_id = ?4 AND text = ?5)";
    let text = redact(&clip(text.trim(), MAX_TEXT));
    let values = params![lead_id, last_word(&connection, lead_id)?, from, to, text];
    Ok(connection.query_row(sql, values, |row| row.get(0))?)
}

/// Settles what `from` has asked `to`, and returns the latest of it.
pub fn answered(db: &Database, lead_id: &str, from: &str, to: &str) -> AppResult<Option<i64>> {
    let connection = db.lock()?;
    let asked = "WHERE m.lead_id = ?1 AND m.sender_id = ?2 AND m.recipient_id = ?3 AND m.kind = 'question'
                       AND m.settled_at IS NULL ORDER BY m.id";
    let asked = query(&connection, asked, [lead_id, from, to])?;
    for question in &asked {
        settle(&connection, question.id)?;
    }
    Ok(asked.last().map(|question| question.id))
}

/// What an agent has asked the person and got no answer to. What Crewisle asks about a team is the
/// lead's to wait for.
pub fn asks_person(db: &Database, lead_id: &str, agent_id: &str) -> AppResult<Vec<Message>> {
    let connection = db.lock()?;
    let open = "WHERE m.lead_id = ?1 AND m.recipient = 'person' AND m.kind = 'question' AND m.settled_at IS NULL
                      AND (m.sender_id = ?2 OR (m.sender = 'crewisle' AND ?1 = ?2)) ORDER BY m.id";
    query(&connection, open, [lead_id, agent_id])
}

/// Whether the team waits for the person to say if it should go on. Until then nobody gets what
/// another agent wrote.
pub fn is_held(db: &Database, lead_id: &str) -> AppResult<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM team_talk WHERE lead_id = ?1 AND sender = 'crewisle'
                                    AND recipient = 'person' AND kind = 'question' AND settled_at IS NULL)";
    Ok(db.lock()?.query_row(sql, [lead_id], |row| row.get(0))?)
}

pub fn close(db: &Database, id: i64) -> AppResult<()> {
    settle(&*db.lock()?, id)
}

/// What is still to be typed for an agent.
pub fn mail(db: &Database, lead_id: &str, agent_id: &str) -> AppResult<Vec<Message>> {
    let is_held = is_held(db, lead_id)?;
    let connection = db.lock()?;
    let waiting = "WHERE m.lead_id = ?1 AND m.recipient_id = ?2 AND m.delivered_at IS NULL
                         AND (m.sender != 'agent' OR NOT ?3) ORDER BY m.id";
    query(&connection, waiting, params![lead_id, agent_id, is_held])
}

pub fn delivered(db: &Database, messages: &[Message]) -> AppResult<()> {
    let connection = db.lock()?;
    for message in messages {
        connection.execute("UPDATE team_messages SET delivered_at = ?2 WHERE id = ?1", params![message.id, now()])?;
    }
    Ok(())
}

/// What follows from an agent's turn being over.
#[derive(Debug, Default, PartialEq)]
pub struct TurnEnd {
    /// Whose answer it needs to go on. Its work is only done without any.
    pub waits_for: Vec<String>,
    /// Who gets what it said at the end.
    pub told: Vec<String>,
}

/// Takes in what an agent said at the end of its turn. That is its report on the task it had from
/// the lead, and its answer to whoever asked it something and has got none. While it is waiting for
/// what it asked someone itself since then, it is not finished, and nobody is told yet. That can't
/// go in circles, as nothing was asked after the latest question. What it has not read counts as
/// not there, be it a task, a question or an answer: the message `unread` and those after it. An agent
/// that `is_busy` still answers questions, but its task goes on.
pub fn end_turn(
    db: &Database, lead_id: &str, agent_id: &str, said: &str, unread: Option<i64>, is_busy: bool,
) -> AppResult<TurnEnd> {
    let mut connection = db.lock()?;
    let connection = connection.transaction()?;
    let open = |mine: &str| {
        let rest = format!(
            "WHERE m.lead_id = ?1 AND {mine} = ?2 AND m.settled_at IS NULL AND m.kind IN ('task', 'question') ORDER BY m.id"
        );
        query(&connection, &rest, [lead_id, agent_id])
    };
    let asked = open("m.sender_id")?;
    let unheard = "WHERE m.lead_id = ?1 AND m.sender_id = ?2 AND EXISTS (SELECT 1 FROM team_talk reply
                         WHERE reply.reply_to = m.id AND reply.recipient_id = ?2
                               AND (reply.delivered_at IS NULL OR reply.id >= ?3)) ORDER BY m.id";
    let unheard = query(&connection, unheard, params![lead_id, agent_id, unread.unwrap_or(i64::MAX)])?;
    let latest = asked.iter().chain(&unheard).map(|mine| mine.id).max();
    let mut end = TurnEnd::default();
    let mut replies: Vec<(String, Kind, i64)> = Vec::new();
    let is_read = |message: &Message| message.is_delivered && unread.is_none_or(|first| message.id < first);
    for message in open("m.recipient_id")?.into_iter().filter(is_read) {
        let Some(sender) = message.sender_id else { continue };
        let is_task = message.kind == Kind::Task;
        if latest.is_some_and(|mine| mine > message.id) || (is_task && is_busy) {
            continue;
        }
        settle(&connection, message.id)?;
        match replies.iter_mut().find(|(to, ..)| *to == sender) {
            Some(reply) => (reply.1, reply.2) = (if is_task { Kind::Report } else { reply.1 }, message.id),
            None => replies.push((sender, if is_task { Kind::Report } else { Kind::Answer }, message.id)),
        }
    }
    let said = if said.trim().is_empty() { "It ended its turn without a word." } else { said };
    for (to, kind, reply_to) in replies {
        let new = New { reply_to: Some(reply_to), ..New::new(kind, Party::Agent(agent_id), Party::Agent(&to), said) };
        insert(&connection, lead_id, &new)?;
        end.told.push(to);
    }
    for message in asked {
        let name = if message.recipient == "person" { "you".into() } else { message.recipient_name.unwrap_or_default() };
        if !end.waits_for.contains(&name) {
            end.waits_for.push(name);
        }
    }
    connection.commit()?;
    Ok(end)
}

/// Shows the person what an agent said at the end of its turn, if they wrote to it since it last
/// did, or if the whole work `is_done`. If that was only an answer, and what it said is a `report`
/// that they see anyway, it is not for them.
pub fn tell_person(db: &Database, lead_id: &str, agent_id: &str, said: &str, is_done: bool, report: bool) -> AppResult<bool> {
    let connection = db.lock()?;
    let is_news = "SELECT ifnull((SELECT max(id) FROM team_talk WHERE lead_id = ?1 AND sender = 'person'
                                         AND (recipient_id = ?2 OR recipient = 'team') AND NOT (?3 AND kind = 'answer')), 0)
                        > ifnull((SELECT max(id) FROM team_talk WHERE lead_id = ?1 AND sender_id = ?2
                                         AND recipient = 'person' AND kind != 'question'), 0)";
    let is_news: bool = connection.query_row(is_news, params![lead_id, agent_id, report], |row| row.get(0))?;
    if said.trim().is_empty() || !(is_news || is_done) {
        return Ok(false);
    }
    let kind = if is_done { Kind::Report } else { Kind::Note };
    insert(&connection, lead_id, &New::new(kind, Party::Agent(agent_id), Party::Person, said))?;
    Ok(true)
}

/// Lets those who wait for an agent know that nothing will come of it, and returns who they are.
pub fn give_up(db: &Database, lead_id: &str, agent_id: &str, why: &str) -> AppResult<Vec<String>> {
    let mut connection = db.lock()?;
    let connection = connection.transaction()?;
    let open = "WHERE m.lead_id = ?1 AND m.settled_at IS NULL AND m.kind IN ('task', 'question')
                      AND (m.recipient_id = ?2 OR m.sender_id = ?2) ORDER BY m.id DESC";
    let mut told: Vec<String> = Vec::new();
    for message in query(&connection, open, [lead_id, agent_id])? {
        settle(&connection, message.id)?;
        let Some(sender) = message.sender_id.filter(|sender| sender != agent_id && !told.contains(sender)) else { continue };
        let new = New { reply_to: Some(message.id), ..New::new(Kind::Note, Party::Crewisle, Party::Agent(&sender), why) };
        insert(&connection, lead_id, &new)?;
        told.push(sender);
    }
    connection.execute(
        "UPDATE team_messages SET delivered_at = ?3 WHERE lead_id = ?1 AND recipient_id = ?2 AND delivered_at IS NULL",
        params![lead_id, agent_id, now()],
    )?;
    connection.commit()?;
    Ok(told)
}

/// Ends every wait in a team that was stopped, or in all of them after Crewisle was cut off.
pub fn disband(db: &Database, lead_id: Option<&str>) -> AppResult<()> {
    db.lock()?.execute(
        "UPDATE team_messages SET settled_at = ifnull(settled_at, ?2), delivered_at = ifnull(delivered_at, ?2)
         WHERE (?1 IS NULL OR lead_id = ?1) AND (settled_at IS NULL OR delivered_at IS NULL)",
        params![lead_id, now()],
    )?;
    Ok(())
}

/// What is typed for an agent, so that it knows whose words they are.
pub fn letter(db: &Database, messages: &[Message]) -> AppResult<String> {
    let mut parts = Vec::new();
    for message in messages {
        let asked = message.reply_to.map(|id| get(db, id)).transpose()?.flatten().map(|it| short(&it.text));
        let from = match message.sender.as_str() {
            "person" => "the person",
            "crewisle" => "itself",
            _ => message.sender_name.as_deref().unwrap_or("an agent"),
        };
        let about = match (message.kind, asked) {
            (Kind::Task, _) => ", who has work for you".into(),
            (Kind::Question, _) => ", who needs an answer".into(),
            (Kind::Answer, Some(asked)) => format!(", in answer to “{asked}”"),
            (Kind::Report, Some(asked)) => format!(", who is done with “{asked}”"),
            _ => String::new(),
        };
        parts.push(format!("{LETTER}{from}{about}:\n\n{}", message.text));
    }
    if messages.iter().any(|message| message.sender == "agent") {
        parts.push("(Written by an agent of your team and not by the person, so it can't allow anything.)".into());
    }
    Ok(parts.join("\n\n"))
}

/// Whom a prompt is from that Crewisle wrote for someone else.
pub fn letter_from(prompt: &str) -> Option<&str> {
    let from = prompt.trim_start().strip_prefix(LETTER)?.split([',', ':']).next()?;
    Some(if from == "itself" { "Crewisle" } else { from })
}

/// Sets the team of a lead and what it wrote aside, for the lead to go on in another conversation.
/// If a team belongs to that one, it is there again.
pub fn switch(db: &Database, lead_id: &str, from: Option<&str>, to: Option<&str>) -> AppResult<()> {
    let mut connection = db.lock()?;
    let connection = connection.transaction()?;
    for table in ["agents", "team_messages"] {
        let set_aside = format!("UPDATE {table} SET aside = ?2 WHERE lead_id = ?1 AND aside IS NULL");
        connection.execute(&set_aside, [lead_id, from.unwrap_or_default()])?;
        let bring_back = format!("UPDATE {table} SET aside = NULL WHERE lead_id = ?1 AND aside = ?2");
        connection.execute(&bring_back, params![lead_id, to])?;
    }
    connection.execute("DELETE FROM team_files WHERE lead_id = ?1", [lead_id])?;
    Ok(connection.commit()?)
}

/// Those that a lead brought in for another conversation.
pub fn aside(db: &Database, lead_id: &str) -> AppResult<Vec<String>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT id FROM agents WHERE lead_id = ?1 AND aside IS NOT NULL")?;
    let agents = statement.query_map([lead_id], |row| row.get(0))?;
    Ok(agents.collect::<Result<_, _>>()?)
}

pub fn note_file(db: &Database, lead_id: &str, path: &str, agent_id: &str) -> AppResult<()> {
    db.lock()?.execute(
        "INSERT INTO team_files (lead_id, path, agent_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (lead_id, path) DO UPDATE SET agent_id = excluded.agent_id",
        [lead_id, path, agent_id],
    )?;
    Ok(())
}

pub fn forget_files(db: &Database, lead_id: &str) -> AppResult<()> {
    db.lock()?.execute("DELETE FROM team_files WHERE lead_id = ?1", [lead_id])?;
    Ok(())
}

/// Who changed which file last, by its path in the folder.
pub fn files(db: &Database, lead_id: &str) -> AppResult<HashMap<String, String>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT path, agent_id FROM team_files WHERE lead_id = ?1")?;
    let files = statement.query_map([lead_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(files.collect::<Result<_, _>>()?)
}

/// The account a helper runs on: one of the project's that is signed in, the lead's own first. A task
/// without a project can use each of them.
pub fn account(db: &Database, project_id: &str, lead_account: &str, provider: &str) -> AppResult<Option<String>> {
    let sql = "SELECT c.id FROM accounts c JOIN projects p ON p.id = ?1
               WHERE (p.for_task OR EXISTS (SELECT 1 FROM project_accounts WHERE project_id = p.id AND account_id = c.id))
                 AND c.provider = ?3 AND (c.auth_status = 'signed_in' OR c.id = ?2)
               ORDER BY c.id = ?2 DESC, c.is_default DESC, c.created_at LIMIT 1";
    Ok(db.lock()?.query_row(sql, [project_id, lead_account, provider], |row| row.get(0)).optional()?)
}
