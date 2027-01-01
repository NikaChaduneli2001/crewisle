//! What listens on a port of this Mac, whoever started it: where it comes from, how much it uses,
//! and a way to end it.

mod docker;
mod names;
mod ports;
mod processes;
mod rows;
mod stop;
#[cfg(test)]
pub mod tests;

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{agents::Runtime, database::Db, error::AppResult, shell::Shells};
use docker::{Container, Docker};
use rows::{Context, Mac, Row, Server};

/// How often is looked while nobody asks, so that the curves have a past.
const PACE: Duration = Duration::from_secs(30);
/// Who asks sooner than this after the last look gets what was seen then.
const FRESH: Duration = Duration::from_millis(900);
/// How far back the curves go, and how close their points are at most, in milliseconds.
const KEPT: i64 = 30 * 60 * 1000;
const STEP: i64 = 10 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    /// In milliseconds since 1970.
    at: i64,
    cpu: f64,
    memory: u64,
}

#[derive(Default)]
struct Seen {
    at: Option<Instant>,
    /// For how long each process had had the processor by then.
    used: HashMap<u32, u64>,
    rows: Vec<Row>,
    curves: HashMap<String, VecDeque<Point>>,
}

#[derive(Clone, Default)]
pub struct Monitor {
    seen: Arc<Mutex<Seen>>,
    docker: Docker,
}

impl Seen {
    /// Takes over what is there now and works out from the last time how much each has used since.
    fn update(&mut self, mut rows: Vec<Row>, mac: &Mac, at: Instant, now: i64) {
        let since = self.at.map(|before| at.duration_since(before)).filter(|since| !since.is_zero());
        for row in &mut rows {
            if let Some(since) = since.filter(|_| !row.members.is_empty()) {
                let used: u64 = row.members.iter().map(|pid| self.used_since(*pid, mac, since)).sum();
                row.server.cpu = Some(used as f64 / since.as_millis().max(1) as f64 * 100.0);
            }
        }
        let mut curves = std::mem::take(&mut self.curves);
        for server in rows.iter_mut().map(|row| &mut row.server) {
            let mut curve = curves.remove(&server.id).unwrap_or_default();
            if let Some(cpu) = server.cpu {
                add(&mut curve, Point { at: now, cpu, memory: server.memory });
            }
            server.curve = curve.iter().copied().collect();
            self.curves.insert(server.id.clone(), curve);
        }
        self.used = mac.processes.iter().map(|(pid, process)| (pid, process.used)).collect();
        (self.rows, self.at) = (rows, Some(at));
    }

    fn used_since(&self, pid: u32, mac: &Mac, since: Duration) -> u64 {
        let Some(process) = mac.processes.get(pid) else { return 0 };
        match self.used.get(&pid) {
            Some(before) => process.used.saturating_sub(*before),
            None if process.age <= since.as_secs() + 1 => process.used,
            None => 0,
        }
    }
}

/// The last point moves along until it is a step away from the one before.
fn add(curve: &mut VecDeque<Point>, point: Point) {
    if curve.len() > 1 && point.at - curve[curve.len() - 2].at <= STEP {
        curve.pop_back();
    }
    curve.push_back(point);
    while curve.front().is_some_and(|first| point.at - first.at > KEPT) {
        curve.pop_front();
    }
}

impl Monitor {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks again, unless that was done less than `age` ago.
    fn look(&self, app: &AppHandle, age: Duration) -> AppResult<MutexGuard<'_, Seen>> {
        // Held all the while, so that two who ask at once look only once.
        let mut seen = self.seen();
        if seen.at.is_none_or(|at| at.elapsed() >= age) {
            let mac = Mac::now()?;
            let containers = if mac.has_docker() { self.docker.containers() } else { Vec::new() };
            let rows = read(&mac, &app.state::<Db>(), &app.state::<Runtime>(), &app.state::<Shells>(), containers)?;
            seen.update(rows, &mac, Instant::now(), Utc::now().timestamp_millis());
        }
        Ok(seen)
    }
}

fn read(mac: &Mac, db: &Db, runtime: &Runtime, shells: &Shells, containers: Vec<Container>) -> AppResult<Vec<Row>> {
    let context = Context {
        db,
        agents: runtime.processes(),
        shells: shells.processes(),
        is_connected: &|agent_id| runtime.is_connected(agent_id),
        containers,
        home: std::env::home_dir(),
        me: std::process::id(),
    };
    rows::all(mac, &context)
}

/// Keeps looking now and then.
pub fn start(app: &AppHandle) {
    let (app, mut problem) = (app.clone(), String::new());
    thread::spawn(move || loop {
        match app.state::<Monitor>().look(&app, PACE / 2).map(drop) {
            Ok(()) => problem.clear(),
            // The same one would otherwise fill the log.
            Err(error) if error.to_string() != problem => {
                problem = error.to_string();
                eprintln!("What listens on localhost could not be read: {problem}");
            }
            Err(_) => {}
        }
        thread::sleep(PACE);
    });
}

#[tauri::command(async)]
pub fn list_servers(app: AppHandle) -> AppResult<Vec<Server>> {
    let monitor = app.state::<Monitor>();
    let seen = monitor.look(&app, FRESH)?;
    Ok(seen.rows.iter().map(|row| row.server.clone()).collect())
}

/// Ends one of them. Returns once it is gone.
#[tauri::command(async)]
pub fn stop_server(app: AppHandle, id: String) -> AppResult<()> {
    let monitor = app.state::<Monitor>();
    // What is ended is what is there now, and not what was there when the page was drawn.
    let found = monitor.look(&app, Duration::ZERO)?.rows.iter().find(|row| row.server.id == id).cloned();
    let Some(row) = found else { return Ok(()) };
    stop::stop(&app, &monitor.docker, &row)
}
