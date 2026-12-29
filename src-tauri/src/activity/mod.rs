use std::{thread, time::Duration};

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::{
    database::{now, Database, Db},
    error::AppResult,
    events::{announce, ACTIVITY_APPENDED},
    redact::redact,
    settings,
};

const MAX_EVENTS: u32 = 500;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    id: i64,
    kind: String,
    /// `confirmed` when a process or hook reported it, `inferred` when Crewisle deduced it.
    certainty: String,
    summary: String,
    agent_id: Option<String>,
    project_name: Option<String>,
    agent_name: Option<String>,
    created_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct NewEvent<'a> {
    pub kind: &'a str,
    pub summary: &'a str,
    pub inferred: bool,
    pub project_id: Option<&'a str>,
    pub agent_id: Option<&'a str>,
    pub session_id: Option<&'a str>,
}

/// What to look for in the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    Questions,
    Files,
    Tools,
    Problems,
    Progress,
}

impl Topic {
    /// As a list for SQL.
    fn kinds(self) -> &'static str {
        match self {
            Self::Questions => "'approval.requested', 'approval.decided', 'agent.question', 'agent.answered'",
            Self::Files => "'file.edited'",
            Self::Tools => "'tool.finished', 'tool.failed', 'tool.blocked'",
            Self::Problems => "'tool.failed', 'tool.blocked', 'agent.failed', 'agent.error', 'agent.disconnected'",
            Self::Progress => {
                "'agent.started', 'agent.resumed', 'agent.instructed', 'agent.notified', 'agent.interrupted', 'agent.completed', \
                 'agent.reported', 'agent.stopped', 'agent.failed', 'agent.error', 'team.created', 'team.told'"
            }
        }
    }
}

/// Stores an event, without any secret its summary may quote.
pub fn record(db: &Database, event: &NewEvent) -> AppResult<i64> {
    let connection = db.lock()?;
    connection.execute(
        "INSERT INTO agent_events (kind, certainty, summary, project_id, agent_id, session_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            event.kind,
            if event.inferred { "inferred" } else { "confirmed" },
            redact(event.summary),
            event.project_id,
            event.agent_id,
            event.session_id,
            now()
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

/// Stores a confirmed event and tells open windows that the feed changed.
pub fn publish(app: &AppHandle, kind: &str, summary: &str, project_id: Option<&str>) -> AppResult<()> {
    let event = NewEvent { kind, summary, project_id, ..Default::default() };
    let id = record(&app.state::<Db>(), &event)?;
    announce(app, ACTIVITY_APPENDED, id);
    Ok(())
}

/// Forgets events that are older than the settings say, once a day. What agents were asked and
/// told, their tasks and the memory are kept apart from the feed and stay.
pub fn start_forgetting(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || loop {
        let db = app.state::<Db>();
        match settings::load(&db).and_then(|settings| forget(&db, settings.keep_activity_days, Utc::now())) {
            Ok(0) => {}
            Ok(_) => announce(&app, ACTIVITY_APPENDED, ()),
            Err(error) => eprintln!("Old activity could not be removed: {error}"),
        }
        thread::sleep(DAY);
    });
}

fn forget(db: &Database, days: Option<u32>, now: DateTime<Utc>) -> AppResult<usize> {
    let Some(oldest) = days.and_then(|days| now.checked_sub_signed(TimeDelta::days(days.into()))) else { return Ok(0) };
    let oldest = oldest.to_rfc3339_opts(SecondsFormat::Millis, true);
    Ok(db.lock()?.execute("DELETE FROM agent_events WHERE created_at < ?1", [oldest])?)
}

fn list(
    db: &Database,
    limit: u32,
    project_id: Option<&str>,
    agent_id: Option<&str>,
    topic: Option<Topic>,
) -> AppResult<Vec<ActivityEvent>> {
    let connection = db.lock()?;
    let kinds = topic.map_or(String::new(), |topic| format!("AND e.kind IN ({})", topic.kinds()));
    let mut statement = connection.prepare(&format!(
        "SELECT e.id, e.kind, e.certainty, e.summary, iif(p.for_task, NULL, p.name), a.name, e.created_at, a.id
         FROM agent_events e
         LEFT JOIN projects p ON p.id = e.project_id
         LEFT JOIN agents a ON a.id = e.agent_id
         WHERE (?2 IS NULL OR e.project_id = ?2) AND (?3 IS NULL OR e.agent_id = ?3) {kinds}
         ORDER BY e.id DESC LIMIT ?1"
    ))?;
    let events = statement.query_map(params![limit.min(MAX_EVENTS), project_id, agent_id], |row| {
        Ok(ActivityEvent {
            id: row.get(0)?,
            kind: row.get(1)?,
            certainty: row.get(2)?,
            summary: row.get(3)?,
            project_name: row.get(4)?,
            agent_name: row.get(5)?,
            created_at: row.get(6)?,
            agent_id: row.get(7)?,
        })
    })?;
    Ok(events.collect::<Result<_, _>>()?)
}

/// When an agent did what, the latest first.
pub fn latest(db: &Database, agent_id: &str, limit: u32) -> AppResult<Vec<(String, String)>> {
    let events = list(db, limit, None, Some(agent_id), None)?;
    Ok(events.into_iter().map(|event| (event.created_at, event.summary)).collect())
}

#[tauri::command(async)]
pub fn list_activity(
    db: State<'_, Db>,
    limit: u32,
    project_id: Option<String>,
    agent_id: Option<String>,
    topic: Option<Topic>,
) -> AppResult<Vec<ActivityEvent>> {
    list(&db, limit, project_id.as_deref(), agent_id.as_deref(), topic)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summaries(db: &Database, limit: u32, project_id: Option<&str>) -> Vec<String> {
        list(db, limit, project_id, None, None).unwrap().into_iter().map(|event| event.summary).collect()
    }

    fn add(db: &Database, summary: &str, project_id: Option<&str>) {
        record(db, &NewEvent { kind: "test", summary, project_id, ..Default::default() }).unwrap();
    }

    #[test]
    fn lists_newest_first_within_the_limit() {
        let db = Database::in_memory();
        for n in 1..=3 {
            add(&db, &format!("event {n}"), None);
        }
        assert_eq!(summaries(&db, 2, None), ["event 3", "event 2"]);
    }

    #[test]
    fn only_events_past_their_time_are_forgotten() {
        let db = Database::in_memory();
        add(&db, "old", None);
        add(&db, "new", None);
        let written = "UPDATE agent_events SET created_at = '2026-01-01T10:00:00.000Z' WHERE summary = 'old'";
        db.lock().unwrap().execute(written, []).unwrap();
        let at = |time: &str| time.parse::<DateTime<Utc>>().unwrap();
        assert_eq!(forget(&db, None, at("2099-01-01T00:00:00Z")).unwrap(), 0);
        assert_eq!(forget(&db, Some(30), at("2026-01-31T09:59:59Z")).unwrap(), 0);
        assert_eq!(forget(&db, Some(30), at("2026-01-31T10:00:01Z")).unwrap(), 1);
        assert_eq!(summaries(&db, 10, None), ["new"]);
    }

    #[test]
    fn a_topic_finds_its_own_kinds() {
        let db = Database::in_memory();
        for kind in ["file.edited", "tool.failed", "agent.completed"] {
            record(&db, &NewEvent { kind, summary: kind, ..Default::default() }).unwrap();
        }
        let found = |topic| list(&db, 10, None, None, Some(topic)).unwrap().into_iter().map(|it| it.kind).collect::<Vec<_>>();
        assert_eq!(found(Topic::Files), ["file.edited"]);
        assert_eq!(found(Topic::Problems), ["tool.failed"]);
        assert_eq!(found(Topic::Progress), ["agent.completed"]);
        assert!(found(Topic::Questions).is_empty());
    }

    #[test]
    fn a_project_sees_only_its_own_events() {
        let db = Database::in_memory();
        db.lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES
                     ('p1', 'One', '/1', '', ''), ('p2', 'Two', '/2', '', '');",
            )
            .unwrap();
        add(&db, "one", Some("p1"));
        add(&db, "two with API_KEY=abcdef123456", Some("p2"));
        assert_eq!(summaries(&db, 10, Some("p1")), ["one"]);
        assert_eq!(summaries(&db, 10, None), ["two with API_KEY=[hidden]", "one"]);
    }
}
