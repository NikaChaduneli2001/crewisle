//! Ends what listens, as gently as each kind of program allows.

use std::{
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use super::{
    docker::Docker,
    names,
    processes::Processes,
    rows::{End, Row},
};
use crate::{
    agents::process_info,
    error::{AppError, AppResult},
    process,
};

/// How long a program gets to end by itself.
const PATIENCE: Duration = Duration::from_secs(5);
/// An app may have much to put away, and a database as well.
const MORE_PATIENCE: Duration = Duration::from_secs(12);
const TIMEOUT: Duration = Duration::from_secs(20);

// Defined in macos-overlay/Bridge.swift. Must be called on the main thread.
extern "C" {
    fn crewisle_quit(pid: i32) -> bool;
}

pub fn stop(app: &AppHandle, docker: &Docker, row: &Row) -> AppResult<()> {
    let name = &row.server.name;
    match &row.end {
        End::Never => Err(AppError::Invalid(format!("{name} can't be stopped from here"))),
        End::Container(id) => docker.stop(id),
        End::Service(label) => stop_service(label),
        End::App(pid) => {
            let (pid, start) = (*pid, process_info::started_at(*pid).unwrap_or_default());
            let (sender, answer) = mpsc::channel();
            // SAFETY: it runs on the main thread and is given only a number.
            app.run_on_main_thread(move || {
                let _ = sender.send(unsafe { crewisle_quit(pid as i32) });
            })
            .map_err(|error| AppError::Internal(error.to_string()))?;
            if !answer.recv_timeout(PATIENCE).unwrap_or(false) {
                return Err(AppError::Tool(format!("{name} could not be asked to quit")));
            }
            if is_over(&[(pid, start)], MORE_PATIENCE) {
                return Ok(());
            }
            Err(AppError::Tool(format!("{name} is still open. It may be asking you something.")))
        }
        End::Processes(all) if names::is_database(name) => {
            // To PostgreSQL this is what ends it without waiting for all that is connected to leave.
            let signal = if name == "PostgreSQL" { libc::SIGINT } else { libc::SIGTERM };
            send(all, signal);
            if is_over(all, MORE_PATIENCE) {
                return Ok(());
            }
            Err(AppError::Tool(format!("{name} was asked to stop and is still at it. It is not ended by force, as it holds data.")))
        }
        End::Processes(all) => end(all).map_err(|()| AppError::Tool(format!("{name} could not be stopped"))),
    }
}

fn send(processes: &[(u32, String)], signal: i32) {
    for (pid, start) in processes {
        process_info::signal(*pid, start, *pid as i32, signal);
    }
}

fn is_over(processes: &[(u32, String)], patience: Duration) -> bool {
    let end = Instant::now() + patience;
    let is_there = |(pid, start): &(u32, String)| process_info::started_at(*pid).as_ref() == Some(start);
    while processes.iter().any(is_there) {
        if Instant::now() > end {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Asks all of them to end, and ends those by force that don't, with what they have started since.
pub(super) fn end(processes: &[(u32, String)]) -> Result<(), ()> {
    send(processes, libc::SIGTERM);
    if is_over(processes, PATIENCE) {
        return Ok(());
    }
    let mut left = processes.to_vec();
    left.retain(|process| !is_over(std::slice::from_ref(process), Duration::ZERO));
    if let Ok(now) = Processes::now() {
        let new = left.iter().flat_map(|(pid, _)| now.branch(*pid, |_| false)).collect::<Vec<_>>();
        left.extend(new.into_iter().filter_map(|pid| Some((pid, process_info::started_at(pid)?))));
    }
    send(&left, libc::SIGKILL);
    if is_over(&left, PATIENCE) { Ok(()) } else { Err(()) }
}

/// macOS would start it again if only its process ended. It begins anew with the next login.
pub(super) fn stop_service(label: &str) -> AppResult<()> {
    // SAFETY: it only returns a number.
    let target = format!("gui/{}/{label}", unsafe { libc::getuid() });
    let mut launchctl = Command::new("/bin/launchctl");
    launchctl.args(["bootout", &target]);
    let finished = process::run(launchctl, TIMEOUT).map_err(|error| AppError::Tool(format!("launchctl: {error}")))?;
    if finished.success { Ok(()) } else { Err(AppError::Tool(finished.stderr.trim().to_owned())) }
}
