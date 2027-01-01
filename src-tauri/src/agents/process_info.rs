//! Tells a process Crewisle started from a later one that got the same id.

use std::{mem, thread, time::Duration};

/// How long a process gets to end by itself.
const KILL_AFTER: Duration = Duration::from_secs(5);

/// When the process started, in microseconds since 1970, or nothing if there is no such
/// process or it belongs to someone else.
pub fn started_at(pid: u32) -> Option<String> {
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = mem::size_of_val(&info) as i32;
    // SAFETY: `info` is a plain C struct of exactly `size` bytes, which the call fills in.
    let read = unsafe {
        libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast::<libc::c_void>(), size)
    };
    (read == size).then(|| format!("{}", info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec))
}

/// Ends a process left over from an earlier run, if it is still the same one. If it does not
/// listen, it is killed together with what it started: it leads a process group of its own.
pub fn end_leftover(pid: u32, expected_start: &str) -> bool {
    if !signal(pid, expected_start, pid as i32, libc::SIGTERM) {
        return false;
    }
    let expected_start = expected_start.to_owned();
    thread::spawn(move || {
        thread::sleep(KILL_AFTER);
        signal(pid, &expected_start, -(pid as i32), libc::SIGKILL);
    });
    true
}

/// Sends a signal, unless the process is another one by now.
pub fn signal(pid: u32, expected_start: &str, target: i32, signal: i32) -> bool {
    if pid <= 1 || started_at(pid).as_deref() != Some(expected_start) {
        return false;
    }
    // SAFETY: kill takes no pointers, and the start time shows that the process is ours.
    unsafe { libc::kill(target, signal) == 0 }
}

#[cfg(test)]
mod tests {
    use std::process::{self, Command};

    use super::*;

    #[test]
    fn a_reused_id_is_not_mistaken_for_ours() {
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let start = started_at(child.id()).unwrap();
        assert_ne!(Some(&start), started_at(process::id()).as_ref());
        assert!(!end_leftover(child.id(), "1"));
        assert!(child.try_wait().unwrap().is_none());
        assert!(end_leftover(child.id(), &start));
        assert!(!child.wait().unwrap().success());
        assert_eq!(started_at(u32::MAX >> 1), None);
    }
}
