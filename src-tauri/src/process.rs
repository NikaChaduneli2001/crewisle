//! Runs short command line tools without letting them hang the app.

use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// How long to wait before looking again whether a tool has ended: a quarter of the time it has
/// taken so far, within these. Git often needs only a few milliseconds, and opening a file or the
/// changes takes several of its answers, one after another.
const PAUSE: (Duration, Duration) = (Duration::from_millis(1), Duration::from_millis(20));

#[derive(Debug)]
pub struct Finished {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Starts `command` so that `end` reaches everything it starts in turn. Codex from npm, for one,
/// is a script around the real program.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.process_group(0).spawn()
}

/// Ends a process from `spawn` at once, with what it started.
pub fn end(child: &mut Child) {
    if let Ok(None) = child.try_wait() {
        // SAFETY: kill takes no pointers. The process has not been reaped, so the group is its own.
        unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
        let _ = child.wait();
    }
}

/// Runs `command` to its end, or kills it at `timeout`. Both streams are drained meanwhile,
/// so a tool that prints a lot cannot block on a full pipe.
pub fn run(command: Command, timeout: Duration) -> Result<Finished, String> {
    run_with(command, None, timeout)
}

/// The same for a tool that reads `input`.
pub fn run_with(mut command: Command, input: Option<Vec<u8>>, timeout: Duration) -> Result<Finished, String> {
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = spawn(&mut command).map_err(|error| format!("Could not be started: {error}"))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        // A tool that has read enough hangs up, which is its own business.
        thread::spawn(move || drop(stdin.write_all(&input)));
    }
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => thread::sleep((started.elapsed() / 4).clamp(PAUSE.0, PAUSE.1)),
            _ => {
                end(&mut child);
                return Err("Did not answer in time".into());
            }
        }
    };
    let collect = |stream: Option<JoinHandle<String>>| stream.and_then(|it| it.join().ok()).unwrap_or_default();
    Ok(Finished { success: status.success(), stdout: collect(stdout), stderr: collect(stderr) })
}

fn drain(mut stream: impl Read + Send + 'static) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn collects_output_larger_than_a_pipe() {
        let finished = run(shell("yes x | head -c 300000; echo oops >&2; exit 3"), Duration::from_secs(10)).unwrap();
        assert!(!finished.success);
        assert_eq!(finished.stdout.len(), 300_000);
        assert_eq!(finished.stderr, "oops\n");
    }

    #[test]
    fn hands_over_input_larger_than_a_pipe() {
        let finished = run_with(shell("wc -c"), Some(vec![b'x'; 300_000]), Duration::from_secs(10)).unwrap();
        assert_eq!(finished.stdout.trim(), "300000");
        assert!(run_with(shell("exit 0"), Some(vec![b'x'; 300_000]), Duration::from_secs(10)).unwrap().success);
    }

    #[test]
    fn stops_a_tool_that_hangs() {
        let started = Instant::now();
        assert!(run(shell("sleep 30; echo late"), Duration::from_millis(200)).unwrap_err().contains("in time"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
