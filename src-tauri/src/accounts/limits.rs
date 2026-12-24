//! How much of a subscription's limits is used. Claude Code reports it to its status line after
//! each answer, and Codex notes it in the conversation's own record. Crewisle never asks the
//! servers itself, so what it knows is as old as the last answer an agent got.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use crate::{
    database::{now, Database},
    error::AppResult,
};

/// The periods that are counted, with their length in minutes.
const PERIODS: [(&str, i64); 4] = [("five_hour", 300), ("day", 1440), ("seven_day", 10_080), ("month", 43_200)];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    /// One of `PERIODS`.
    pub period: String,
    /// In percent.
    pub used: f64,
    pub resets_at: String,
    pub reported_at: String,
}

/// A limit as a tool reports it, with the second when it starts again.
#[derive(Debug, PartialEq)]
pub struct Reported {
    period: &'static str,
    used: f64,
    resets_at: i64,
}

/// Reads the `rate_limits` that Claude Code tells its status line.
pub fn of_claude(reported: &Value) -> Vec<Reported> {
    let read = |period: &'static str| {
        let limit = &reported[period];
        Some(Reported { period, used: limit["used_percentage"].as_f64()?, resets_at: limit["resets_at"].as_i64()? })
    };
    ["five_hour", "seven_day"].into_iter().filter_map(read).collect()
}

/// Reads the `rate_limits` that Codex notes. They have no fixed periods, only their length,
/// and some models have a further limit of their own, which is not the account's.
pub fn of_codex(reported: &Value) -> Vec<Reported> {
    if reported["limit_id"].as_str().is_some_and(|id| id != "codex") {
        return Vec::new();
    }
    let read = |window: &str| {
        let limit = &reported[window];
        let minutes = limit["window_minutes"].as_i64()?;
        // A month is not always as long, and the servers are a few minutes off at times.
        let (period, _) = PERIODS.into_iter().find(|(_, length)| (minutes - length).abs() * 20 <= *length)?;
        Some(Reported { period, used: limit["used_percent"].as_f64()?, resets_at: limit["resets_at"].as_i64()? })
    };
    ["primary", "secondary"].into_iter().filter_map(read).collect()
}

/// Takes in what one agent was told, and returns whether that is news. `working` says that
/// it is getting answers now: an idle agent repeats what it heard long ago, and may be behind
/// another one on the same account.
pub fn record(db: &Database, account_id: &str, reported: &[Reported], working: bool) -> AppResult<bool> {
    let mut connection = db.lock()?;
    let transaction = connection.transaction()?;
    let mut is_news = false;
    for Reported { period, used, resets_at } in reported {
        let Some(resets) = DateTime::<Utc>::from_timestamp(*resets_at, 0) else { continue };
        let resets_at = resets.to_rfc3339_opts(SecondsFormat::Millis, true);
        let known: Option<(f64, String)> = transaction
            .query_row(
                "SELECT used, resets_at FROM account_limits WHERE account_id = ?1 AND period = ?2",
                [account_id, period],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        // Within one period the use only grows.
        let is_newer = known.is_none_or(|(before, until)| resets_at > until || (resets_at == until && *used > before));
        if is_newer || working {
            is_news |= is_newer;
            transaction.execute(
                "INSERT INTO account_limits (account_id, period, used, resets_at, reported_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (account_id, period) DO UPDATE
                 SET used = excluded.used, resets_at = excluded.resets_at, reported_at = excluded.reported_at
                 WHERE ?6 OR (excluded.resets_at = resets_at AND excluded.used = used)",
                params![account_id, period, used, resets_at, now(), is_newer],
            )?;
        }
    }
    transaction.commit()?;
    Ok(is_news)
}

pub fn all(db: &Database) -> AppResult<HashMap<String, Vec<Limit>>> {
    let connection = db.lock()?;
    let mut statement = connection.prepare("SELECT account_id, period, used, resets_at, reported_at FROM account_limits")?;
    let rows = statement.query_map([], |row| {
        let limit = Limit { period: row.get(1)?, used: row.get(2)?, resets_at: row.get(3)?, reported_at: row.get(4)? };
        Ok((row.get::<_, String>(0)?, limit))
    })?;
    let mut limits = HashMap::<_, Vec<_>>::new();
    for row in rows {
        let (account_id, limit) = row?;
        limits.entry(account_id).or_default().push(limit);
    }
    let length = |limit: &Limit| PERIODS.iter().position(|(period, _)| *period == limit.period);
    limits.values_mut().for_each(|limits| limits.sort_by_key(length));
    Ok(limits)
}

/// Limits belong to who is signed in, so they go when that changes.
pub fn forget(db: &Database, account_id: &str) -> AppResult<()> {
    db.lock()?.execute("DELETE FROM account_limits WHERE account_id = ?1", [account_id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn used(db: &Database, account: &str) -> Vec<(String, f64)> {
        all(db).unwrap().remove(account).unwrap_or_default().into_iter().map(|limit| (limit.period, limit.used)).collect()
    }

    fn accounts() -> Database {
        let db = Database::in_memory();
        db.lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES
                     ('a1', 'Work', '/a1', '', ''), ('a2', 'Home', '/a2', '', '');",
            )
            .unwrap();
        db
    }

    #[test]
    fn the_newest_report_of_any_agent_counts() {
        let db = accounts();
        let record = |account: &str, reported: &Value, working| record(&db, account, &of_claude(reported), working).unwrap();
        // The shape that Claude Code documents for its status line.
        let report = |used: f64, resets: i64| json!({ "five_hour": { "used_percentage": used, "resets_at": resets } });
        let both = json!({
            "five_hour": { "used_percentage": 23.5, "resets_at": 1738425600 },
            "seven_day": { "used_percentage": 41, "resets_at": 1738857600 },
        });
        assert!(record("a1", &both, true));
        assert_eq!(used(&db, "a1"), [("five_hour".into(), 23.5), ("seven_day".into(), 41.0)]);
        assert_eq!(all(&db).unwrap()["a1"][0].resets_at, "2025-02-01T16:00:00.000Z");

        assert!(!record("a1", &report(12.0, 1738425600), true), "an agent that is behind");
        assert!(!record("a1", &report(90.0, 1738400000), false), "a period that is over");
        assert_eq!(used(&db, "a1")[0].1, 23.5);
        assert!(record("a1", &report(1.0, 1738443600), false), "the next period");
        assert_eq!(used(&db, "a1")[0].1, 1.0);

        assert!(!record("a2", &Value::Null, true), "without a subscription there are none");
        assert!(used(&db, "a2").is_empty(), "accounts don't share limits");
        forget(&db, "a1").unwrap();
        assert!(used(&db, "a1").is_empty());
    }

    #[test]
    fn codex_limits_are_told_apart_by_their_length() {
        let db = accounts();
        // The shape that Codex 0.180.0 writes.
        let window = |used: f64, minutes: i64| json!({ "used_percent": used, "window_minutes": minutes, "resets_at": 1766591882 });
        let paid = json!({ "limit_id": "codex", "primary": window(42.0, 300), "secondary": window(7.0, 10080), "plan_type": "plus" });
        assert!(record(&db, "a1", &of_codex(&paid), true).unwrap());
        assert_eq!(used(&db, "a1"), [("five_hour".into(), 42.0), ("seven_day".into(), 7.0)]);

        let free = json!({ "limit_id": null, "primary": window(3.0, 43800), "secondary": null });
        assert!(record(&db, "a2", &of_codex(&free), true).unwrap());
        assert_eq!(used(&db, "a2"), [("month".into(), 3.0)]);

        let of_a_model = json!({ "limit_id": "codex_other", "primary": window(99.0, 300) });
        assert_eq!(of_codex(&of_a_model), []);
        assert_eq!(of_codex(&json!({ "primary": window(1.0, 77) })), []);
    }
}
