//! Codex's own record of a conversation. It holds what Codex tells no hook: the limits, the
//! model in use, who judges its requests, and that a turn has failed. Crewisle only reads it.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde_json::Value;

/// The file is made with the first prompt, a moment after it is named.
const APPEARS_WITHIN: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
pub enum News {
    /// A turn began, with this model and effort.
    Turn { model: String, effort: Option<String>, reviewed: bool },
    /// The `rate_limits` of the account.
    Limits(Value),
    /// The turn ended without an answer. `passes` says that it may work in a moment.
    Failed { message: String, passes: bool },
}

pub struct Transcript {
    pub path: PathBuf,
    read: u64,
    /// The beginning of a line whose end is not written yet.
    rest: Vec<u8>,
    /// What was written before that is history, in a conversation that goes on.
    since: String,
    is_opened: bool,
}

impl Transcript {
    pub fn new(path: PathBuf, since: String) -> Self {
        Self { path, read: 0, rest: Vec::new(), since, is_opened: false }
    }

    /// What was added since the last time. The first time a turn is only beginning, so whatever
    /// failed is over.
    pub fn news(&mut self) -> Vec<News> {
        let mut added = std::mem::take(&mut self.rest);
        let read = File::open(&self.path).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.read))?;
            file.read_to_end(&mut added)
        });
        self.read += read.unwrap_or(0) as u64;
        let end = added.iter().rposition(|&byte| byte == b'\n').map_or(0, |at| at + 1);
        self.rest = added.split_off(end);
        let is_opened = std::mem::replace(&mut self.is_opened, true);
        let news = added.split(|&byte| byte == b'\n').filter_map(|line| self.understand(line));
        news.filter(|news| is_opened || !matches!(news, News::Failed { .. })).collect()
    }

    fn understand(&self, line: &[u8]) -> Option<News> {
        // Most lines are what was said, and some of those are long.
        let start = String::from_utf8_lossy(&line[..line.len().min(300)]);
        if !["\"turn_context\"", "\"token_count\"", "\"task_complete\""].iter().any(|kind| start.contains(kind)) {
            return None;
        }
        let line: Value = serde_json::from_slice(line).ok()?;
        if line["timestamp"].as_str()? < self.since.as_str() {
            return None;
        }
        let said = &line["payload"];
        let text = |value: &Value| value.as_str().map(str::to_owned);
        match (line["type"].as_str()?, said["type"].as_str().unwrap_or_default()) {
            ("turn_context", _) => Some(News::Turn {
                model: text(&said["model"])?,
                effort: text(&said["effort"]),
                reviewed: said["approvals_reviewer"].as_str().is_some_and(|reviewer| reviewer != "user"),
            }),
            ("event_msg", "token_count") => said["rate_limits"].is_object().then(|| News::Limits(said["rate_limits"].clone())),
            ("event_msg", "task_complete") => {
                let error = said["error"].as_object()?;
                let message = error.get("message").and_then(text).unwrap_or_else(|| "Codex reported an error".into());
                Some(News::Failed { message, passes: error.get("codex_error_info").is_some_and(passes) })
            }
            _ => None,
        }
    }
}

/// Whether a failure is one of the connection or the servers. The others, such as a used up
/// limit or a sign-in that has ended, stay.
fn passes(kind: &Value) -> bool {
    const PASSING: [&str; 6] = [
        "internal_server_error", "server_overloaded", "http_connection_failed", "response_stream_connection_failed",
        "response_stream_disconnected", "response_too_many_failed_attempts",
    ];
    // Those that carry an HTTP status are objects with their name as the only key.
    let name = kind.as_str().or_else(|| kind.as_object()?.keys().next().map(String::as_str));
    name.is_some_and(|name| PASSING.contains(&name))
}

/// Calls `on_change` whenever the file grows, until the process `pid` has ended. The system
/// says when, so nothing runs in between.
pub fn watch(path: &Path, pid: u32, on_change: impl Fn()) {
    let Some(file) = appeared(path) else { return };
    // SAFETY: kqueue takes no pointers, and the arrays given to kevent live through each call.
    unsafe {
        let queue = libc::kqueue();
        if queue < 0 {
            return;
        }
        let event = |ident: usize, filter: i16, flags: u16, fflags: u32| libc::kevent {
            ident,
            filter,
            flags,
            fflags,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        let grows = event(file.as_raw_fd() as usize, libc::EVFILT_VNODE, libc::EV_ADD | libc::EV_CLEAR, libc::NOTE_WRITE | libc::NOTE_EXTEND);
        let ends = event(pid as usize, libc::EVFILT_PROC, libc::EV_ADD, libc::NOTE_EXIT);
        // The second is refused for a process that is already gone.
        let is_watched = |change: &libc::kevent| libc::kevent(queue, change, 1, std::ptr::null_mut(), 0, std::ptr::null()) == 0;
        if is_watched(&grows) && is_watched(&ends) {
            on_change(); // It may have grown before it was watched.
            let mut happened = grows;
            while libc::kevent(queue, std::ptr::null(), 0, &mut happened, 1, std::ptr::null()) == 1 {
                on_change();
                if happened.filter == libc::EVFILT_PROC {
                    break;
                }
            }
        }
        libc::close(queue);
    }
}

fn appeared(path: &Path) -> Option<File> {
    const STEP: Duration = Duration::from_millis(50);
    (0..APPEARS_WITHIN.as_millis() / STEP.as_millis()).find_map(|_| {
        let file = File::open(path).ok();
        if file.is_none() {
            thread::sleep(STEP);
        }
        file
    })
}

#[cfg(test)]
mod tests {
    use std::{fs::OpenOptions, io::Write, process::Command, sync::mpsc};

    use super::*;

    const TURN: &str = r#"{"timestamp":"2026-12-24T15:22:02.996Z","ordinal":9,"type":"turn_context","payload":{"turn_id":"t","cwd":"/p","approval_policy":"on-request","approvals_reviewer":"auto_review","model":"gpt-6.2-sol","effort":"xhigh"}}"#;
    const LIMITS: &str = r#"{"timestamp":"2026-12-24T15:22:03.212Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"codex"}}}"#;
    const FAILED: &str = r#"{"timestamp":"2026-12-24T15:22:04.000Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t","last_agent_message":null,"error":{"message":"High demand","codex_error_info":"internal_server_error"}}}"#;

    fn write(path: &Path, text: &str) {
        OpenOptions::new().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn news_come_once_and_history_never() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollout.jsonl");
        let mut transcript = Transcript::new(path.clone(), "2026-12-24T15:22:03.000Z".into());
        assert_eq!(transcript.news(), [], "it is not there yet");
        write(&path, &format!("{TURN}\n{LIMITS}\n{}", &FAILED[..40]));
        assert_eq!(transcript.news(), [News::Limits(serde_json::json!({ "limit_id": "codex" }))]);
        write(&path, &FAILED[40..]);
        assert_eq!(transcript.news(), [], "the line may go on");
        write(&path, "\nnot json with \"task_complete\"\n");
        assert_eq!(transcript.news(), [News::Failed { message: "High demand".into(), passes: true }]);
        assert_eq!(transcript.news(), []);

        let mut from_the_start = Transcript::new(path, String::new());
        let turn = News::Turn { model: "gpt-6.2-sol".into(), effort: Some("xhigh".into()), reviewed: true };
        let limits = News::Limits(serde_json::json!({ "limit_id": "codex" }));
        assert_eq!(from_the_start.news(), [turn, limits], "a failure from before is over");
    }

    #[test]
    fn only_a_lost_connection_passes() {
        for kind in [r#""server_overloaded""#, r#"{"response_stream_disconnected":{"http_status_code":502}}"#] {
            assert!(passes(&serde_json::from_str(kind).unwrap()), "{kind}");
        }
        for kind in [r#""usage_limit_exceeded""#, r#""unauthorized""#, r#""other""#, "null", "{}"] {
            assert!(!passes(&serde_json::from_str(kind).unwrap()), "{kind}");
        }
    }

    #[test]
    fn it_is_watched_until_the_process_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollout.jsonl");
        let mut process = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let (sender, changes) = mpsc::channel();
        let (watched, pid) = (path.clone(), process.id());
        let watching = thread::spawn(move || watch(&watched, pid, || sender.send(()).unwrap()));
        let changed = || changes.recv_timeout(Duration::from_secs(5)).unwrap();
        write(&path, "one\n");
        changed();
        while changes.recv_timeout(Duration::from_millis(300)).is_ok() {}
        write(&path, "two\n");
        changed();
        process.kill().unwrap();
        process.wait().unwrap();
        watching.join().unwrap();
    }
}
