//! What macOS knows about the processes that run: who started them, where, with what, and how much
//! they use.

use std::{
    collections::HashMap,
    ffi::{c_void, CStr, OsStr},
    mem,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::Command,
    ptr,
    time::Duration,
};

use crate::{
    error::{AppError, AppResult},
    process,
};

const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub parent: u32,
    /// It runs as the person. Those of others can be neither looked into nor ended.
    pub is_mine: bool,
    /// For how long it has had the processor so far, in milliseconds.
    pub used: u64,
    /// In bytes.
    pub memory: u64,
    /// For how long it has been running, in seconds.
    pub age: u64,
    pub line: String,
}

pub struct Processes {
    all: HashMap<u32, Process>,
    children: HashMap<u32, Vec<u32>>,
}

impl Processes {
    pub fn now() -> AppResult<Self> {
        let mut ps = Command::new("/bin/ps");
        // In another language it could write numbers with a comma.
        ps.args(["-axww", "-o", "pid=,ppid=,uid=,time=,rss=,etime=,command="]).env("LC_ALL", "C");
        let listed = process::run(ps, TIMEOUT).map_err(|error| AppError::Tool(format!("ps: {error}")))?;
        // SAFETY: it only returns a number.
        Ok(Self::read(&listed.stdout, unsafe { libc::getuid() }))
    }

    pub fn read(listed: &str, me: u32) -> Self {
        let all: HashMap<u32, Process> = listed.lines().filter_map(|line| read(line, me)).collect();
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, process) in &all {
            children.entry(process.parent).or_default().push(*pid);
        }
        Self { all, children }
    }

    pub fn get(&self, pid: u32) -> Option<&Process> {
        self.all.get(&pid)
    }

    /// Who started it, who started that one, and so on, up to the first process of the system.
    pub fn ancestors(&self, pid: u32) -> Vec<u32> {
        let mut found = Vec::new();
        let mut next = self.get(pid).map(|process| process.parent);
        while let Some(parent) = next.filter(|parent| *parent > 1 && !found.contains(parent)) {
            found.push(parent);
            next = self.get(parent).map(|process| process.parent);
        }
        found
    }

    /// The process and everything that was started from it, without the branches that `skips`.
    pub fn branch(&self, pid: u32, skips: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut found = vec![pid];
        let mut at = 0;
        while let Some(parent) = found.get(at) {
            let mut children = self.children.get(parent).cloned().unwrap_or_default();
            children.sort_unstable();
            let new: Vec<u32> = children.into_iter().filter(|child| !found.contains(child) && !skips(*child)).collect();
            found.extend(new);
            at += 1;
        }
        found
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &Process)> {
        self.all.iter().map(|(pid, process)| (*pid, process))
    }
}

fn read(line: &str, me: u32) -> Option<(u32, Process)> {
    let mut rest = line;
    let mut next = || {
        let (word, after) = rest.trim_start().split_once(' ')?;
        rest = after;
        Some(word)
    };
    let pid = next()?.parse().ok()?;
    let parent = next()?.parse().ok()?;
    let is_mine = next()?.parse() == Ok(me);
    let used = (seconds(next()?)? * 1000.0) as u64;
    let memory = next()?.parse::<u64>().ok()? * 1024;
    let age = seconds(next()?)? as u64;
    Some((pid, Process { parent, is_mine, used, memory, age, line: rest.trim().to_owned() }))
}

/// Reads `[[days-]hours:]minutes:seconds`.
fn seconds(text: &str) -> Option<f64> {
    let (days, time) = text.split_once('-').unwrap_or(("0", text));
    let time = time.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))?;
    Some(days.parse::<f64>().ok()? * 86_400.0 + time)
}

/// The program that a process runs.
pub fn program(pid: u32) -> Option<PathBuf> {
    let mut path = vec![0u8; 4096];
    // SAFETY: the call writes at most as many bytes as the buffer has.
    let length = unsafe { libc::proc_pidpath(pid as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    (length > 0).then(|| PathBuf::from(OsStr::from_bytes(&path[..length as usize])))
}

/// The folder that a process works in.
pub fn folder(pid: u32) -> Option<PathBuf> {
    let mut info: libc::proc_vnodepathinfo = unsafe { mem::zeroed() };
    let size = mem::size_of_val(&info) as i32;
    // SAFETY: `info` is a plain C struct of exactly `size` bytes, which the call fills in.
    let read = unsafe {
        libc::proc_pidinfo(pid as i32, libc::PROC_PIDVNODEPATHINFO, 0, (&raw mut info).cast::<c_void>(), size)
    };
    if read != size {
        return None;
    }
    // SAFETY: the kernel ends the path with a zero within the field.
    let path = unsafe { CStr::from_ptr((&raw const info.pvi_cdir.vip_path).cast()) };
    (!path.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

/// How much memory belongs to a process alone, which is what the Activity Monitor shows.
pub fn footprint(pid: u32) -> Option<u64> {
    let mut usage: libc::rusage_info_v2 = unsafe { mem::zeroed() };
    // SAFETY: this version of the call fills in exactly this struct.
    let result = unsafe { libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V2, (&raw mut usage).cast()) };
    (result == 0).then_some(usage.ri_phys_footprint)
}

/// What a process was started with.
#[derive(Debug, Default)]
pub struct Start {
    pub arguments: Vec<String>,
    variables: Vec<String>,
}

impl Start {
    pub fn of(pid: u32) -> Option<Self> {
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as i32];
        let mut size = 0;
        let (at, count, none) = (name.as_mut_ptr(), name.len() as u32, ptr::null_mut());
        // SAFETY: without a buffer the call only says how large one has to be.
        if unsafe { libc::sysctl(at, count, none, &raw mut size, none, 0) } != 0 {
            return None;
        }
        let mut bytes = vec![0u8; size];
        // SAFETY: the call writes at most `size` bytes and sets it to how many they were.
        if unsafe { libc::sysctl(at, count, bytes.as_mut_ptr().cast(), &raw mut size, none, 0) } != 0 {
            return None;
        }
        Self::read(bytes.get(..size)?)
    }

    /// First comes how many arguments there are, then the program, and then the arguments and the
    /// variables, each ended by a zero.
    fn read(bytes: &[u8]) -> Option<Self> {
        let (count, rest) = bytes.split_first_chunk::<4>()?;
        let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
        let program = rest.iter().position(|byte| *byte == 0)?;
        let begin = program + rest[program..].iter().position(|byte| *byte != 0)?;
        let mut parts = rest[begin..].split(|byte| *byte == 0).map(|part| String::from_utf8_lossy(part).into_owned());
        let mut arguments: Vec<String> = parts.by_ref().take(count).filter(|part| !part.is_empty()).collect();
        // One that gave itself a title wrote it over its arguments, so what comes next may be variables.
        if arguments.first().is_some_and(|title| title.contains(' ') && !title.starts_with('/')) {
            arguments.truncate(1);
        }
        Some(Self { arguments, variables: parts.filter(|part| !part.is_empty()).collect() })
    }

    /// As far as the list of all processes tells it.
    pub fn listed(line: &str) -> Self {
        Self { arguments: line.split(' ').map(str::to_owned).collect(), variables: Vec::new() }
    }

    pub fn variable(&self, name: &str) -> Option<&str> {
        self.variables.iter().find_map(|it| it.strip_prefix(name)?.strip_prefix('='))
    }
}

#[cfg(test)]
impl Start {
    pub fn new(arguments: &[&str], variables: &[&str]) -> Self {
        let owned = |list: &[&str]| list.iter().map(|it| (*it).to_owned()).collect();
        Self { arguments: owned(arguments), variables: owned(variables) }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{self, Command};

    use super::*;

    #[test]
    fn a_line_of_ps_is_read_with_all_its_times() {
        let (pid, process) = read("  512     1   501   1:02.50  2048 02-03:04:05 /usr/bin/some program -x", 501).unwrap();
        assert_eq!((pid, process.parent, process.is_mine), (512, 1, true));
        assert_eq!((process.used, process.memory), (62_500, 2048 * 1024));
        assert_eq!(process.age, 2 * 86_400 + 3 * 3600 + 4 * 60 + 5);
        assert_eq!(process.line, "/usr/bin/some program -x");
        assert!(!read("1 0 0 0:01.00 10 01:00 /sbin/launchd", 501).unwrap().1.is_mine);
        assert!(read("no process", 501).is_none());
    }

    #[test]
    fn a_process_is_found_with_who_started_it_and_what_it_started() {
        let listed = "1 0 0 0:00.00 1 1:00 launchd\n10 1 5 0:00.00 1 1:00 zsh\n11 10 5 0:00.00 1 1:00 npm\n\
                      12 11 5 0:00.00 1 1:00 node\n13 12 5 0:00.00 1 1:00 esbuild\n14 11 5 0:00.00 1 1:00 other\n";
        let processes = Processes::read(listed, 5);
        assert_eq!(processes.ancestors(13), [12, 11, 10]);
        assert_eq!(processes.branch(11, |_| false), [11, 12, 14, 13]);
        assert_eq!(processes.branch(11, |pid| pid == 12), [11, 14]);
        assert!(processes.ancestors(99).is_empty());
    }

    #[test]
    fn a_title_hides_no_variable_among_the_arguments() {
        let bytes = |text: &str| [&3i32.to_ne_bytes()[..], text.as_bytes()].concat();
        let start = Start::read(&bytes("/bin/node\0\0\0node\0server.js\0--port\0PORT=1\0TOKEN=x\0")).unwrap();
        assert_eq!(start.arguments, ["node", "server.js", "--port"]);
        assert_eq!((start.variable("PORT"), start.variable("TOK")), (Some("1"), None));
        let titled = Start::read(&bytes("/bin/node\0\0npm run dev\0TOKEN=x\0PORT=1\0HOME=/\0")).unwrap();
        assert_eq!(titled.arguments, ["npm run dev"]);
    }

    #[test]
    fn a_process_of_our_own_is_known_in_full() {
        let dir = tempfile::tempdir().unwrap();
        let mut child =
            Command::new("/bin/sleep").arg("30").current_dir(dir.path()).env("MADE_UP", "yes").spawn().unwrap();
        // Until it runs the other program, it is a copy of this one.
        while program(child.id()).is_none_or(|path| !path.ends_with("sleep")) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let processes = Processes::now().unwrap();
        let known = processes.get(child.id()).unwrap();
        assert!(known.is_mine && known.parent == process::id() && known.memory > 0);
        assert!(processes.branch(process::id(), |_| false).contains(&child.id()));
        assert_eq!(folder(child.id()).unwrap(), dir.path().canonicalize().unwrap());
        assert!(footprint(child.id()).unwrap() > 0);
        assert_eq!(Start::of(child.id()).unwrap().arguments, ["/bin/sleep", "30"]);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(program(child.id()).is_none() && folder(child.id()).is_none() && Start::of(child.id()).is_none());
    }
}
