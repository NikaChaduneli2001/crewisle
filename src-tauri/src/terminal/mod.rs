//! A process running in a real pseudo-terminal, kept apart from whoever is looking at it.

use std::{
    io::{Read, Write},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};

use crate::error::{AppError, AppResult};

/// How much output is kept for a view that opens later.
const HISTORY: usize = 1024 * 1024;
const KILL_AFTER: Duration = Duration::from_secs(5);

/// Says in the replayed output which size the terminal had from there on, or, without a size, that
/// the new output begins. `screen.ts` listens for it.
const SIZE_MARK: &str = "\x1b]7717;";

/// Receives output. Returning false means the view is gone.
type Viewer = Box<dyn Fn(&[u8]) -> bool + Send>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Exit {
    Code(u32),
    Signal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl Default for Size {
    fn default() -> Self {
        Self { cols: 120, rows: 40 }
    }
}

impl From<Size> for PtySize {
    fn from(Size { cols, rows }: Size) -> Self {
        Self { rows, cols, pixel_width: 0, pixel_height: 0 }
    }
}

struct Output {
    history: Vec<u8>,
    /// From where in the history on it was printed for which size. The first is from its start.
    sizes: Vec<(usize, Size)>,
    viewers: Vec<(u32, Viewer)>,
    last_at: Instant,
}

impl Output {
    fn resized(&mut self, size: Size) {
        let end = self.history.len();
        match self.sizes.last_mut() {
            Some((_, last)) if *last == size => {}
            Some((from, last)) if *from == end => *last = size,
            _ => self.sizes.push((end, size)),
        }
    }

    fn keep(&mut self, bytes: &[u8]) {
        self.history.extend_from_slice(bytes);
        if self.history.len() <= HISTORY + HISTORY / 4 {
            return;
        }
        let excess = self.history.len() - HISTORY;
        // Cut after a line end, so that no escape sequence is left in half.
        let cut = self.history[excess..].iter().position(|&byte| byte == b'\n').map_or(excess, |at| excess + at + 1);
        self.history.drain(..cut);
        let first = self.sizes.iter().rposition(|(from, _)| *from <= cut).unwrap_or(0);
        self.sizes.drain(..first);
        for (from, _) in &mut self.sizes {
            *from = from.saturating_sub(cut);
        }
    }

    /// The history, to be shown as it was printed. Lines drawn for a wide terminal fall apart in
    /// a narrower one, and what the tool then drew over them misses its place.
    fn replay(&self) -> Vec<u8> {
        let mut all = Vec::with_capacity(self.history.len() + 32 * (self.sizes.len() + 1));
        for (index, (from, Size { cols, rows })) in self.sizes.iter().enumerate() {
            let to = self.sizes.get(index + 1).map_or(self.history.len(), |(next, _)| *next);
            all.extend_from_slice(format!("{SIZE_MARK}{cols};{rows}\x07").as_bytes());
            all.extend_from_slice(&self.history[*from..to]);
        }
        all.extend_from_slice(format!("{SIZE_MARK}\x07").as_bytes());
        all
    }
}

struct Input {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
}

pub struct Terminal {
    pid: u32,
    output: Mutex<Output>,
    /// Taken away when the process has ended.
    input: Mutex<Option<Input>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::Tool(format!("The terminal could not be opened: {error}"))
}

impl Terminal {
    /// Starts `command` and calls `on_exit` once, from another thread, when it has ended.
    pub fn spawn(command: CommandBuilder, size: Size, on_exit: impl FnOnce(Exit) + Send + 'static) -> AppResult<Arc<Self>> {
        let pair = native_pty_system().openpty(size.into()).map_err(failed)?;
        let mut reader = pair.master.try_clone_reader().map_err(failed)?;
        let writer = pair.master.take_writer().map_err(failed)?;
        let mut child = pair.slave.spawn_command(command).map_err(failed)?;
        drop(pair.slave);

        let terminal = Arc::new(Self {
            pid: child.process_id().unwrap_or(0),
            output: Mutex::new(Output {
                history: Vec::new(),
                sizes: vec![(0, size)],
                viewers: Vec::new(),
                last_at: Instant::now(),
            }),
            input: Mutex::new(Some(Input { master: pair.master, writer })),
        });

        // macOS keeps a dying process around until its output has been read, so this thread
        // reads to the end whether or not anyone is watching.
        let reading = terminal.clone();
        let reader = thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                reading.publish(&buffer[..count]);
            }
        });
        let waiting = terminal.clone();
        thread::spawn(move || {
            let exit = match child.wait() {
                Ok(status) if status.signal().is_none() => Exit::Code(status.exit_code()),
                _ => Exit::Signal,
            };
            lock(&waiting.input).take();
            let _ = reader.join();
            on_exit(exit);
        });
        Ok(terminal)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    fn publish(&self, bytes: &[u8]) {
        let mut output = lock(&self.output);
        output.last_at = Instant::now();
        output.keep(bytes);
        output.viewers.retain(|(_, send)| send(bytes));
    }

    /// Sends what was printed so far, then everything new, with nothing lost between.
    pub fn attach(&self, viewer_id: u32, send: impl Fn(&[u8]) -> bool + Send + 'static) {
        let mut output = lock(&self.output);
        if send(&output.replay()) {
            output.viewers.push((viewer_id, Box::new(send)));
        }
    }

    pub fn detach(&self, viewer_id: u32) {
        lock(&self.output).viewers.retain(|(id, _)| *id != viewer_id);
    }

    /// The process that has the terminal now: a shell, or what it has started.
    fn foreground(&self) -> Option<i32> {
        lock(&self.input).as_ref()?.master.process_group_leader()
    }

    /// Whether a shell has started something that has not ended.
    pub fn runs_command(&self) -> bool {
        self.foreground().is_some_and(|leader| leader != self.pid as i32)
    }

    /// The name of the program that has the terminal now.
    pub fn program(&self) -> Option<String> {
        let leader = self.foreground()?;
        let mut name = [0_u8; 64];
        // SAFETY: it writes no more than the buffer is said to hold.
        let length = unsafe { libc::proc_name(leader, name.as_mut_ptr().cast(), name.len() as u32) };
        let name = name.get(..usize::try_from(length).ok()?)?;
        (!name.is_empty()).then(|| String::from_utf8_lossy(name).into_owned())
    }

    pub fn quiet_for(&self) -> Duration {
        lock(&self.output).last_at.elapsed()
    }

    pub fn write(&self, data: &[u8]) -> AppResult<()> {
        let mut input = lock(&self.input);
        let input = input.as_mut().ok_or_else(|| AppError::Invalid("This session has ended".into()))?;
        input.writer.write_all(data)?;
        Ok(input.writer.flush()?)
    }

    pub fn resize(&self, size: Size) -> AppResult<()> {
        match lock(&self.input).as_ref() {
            Some(input) if size.cols > 0 && size.rows > 0 => input.master.resize(size.into()).map_err(failed)?,
            _ => return Ok(()),
        }
        lock(&self.output).resized(size);
        Ok(())
    }

    /// Asks the process to end, and ends it with everything it started if it does not.
    pub fn terminate(self: &Arc<Self>) {
        self.end(libc::SIGTERM);
    }

    /// The same for a shell. It does not listen to that, but to its terminal being closed, which
    /// it passes on to what runs in it.
    pub fn hang_up(self: &Arc<Self>) {
        self.end(libc::SIGHUP);
    }

    fn end(self: &Arc<Self>, request: i32) {
        self.signal(self.pid as i32, request);
        let terminal = self.clone();
        thread::spawn(move || {
            thread::sleep(KILL_AFTER);
            terminal.signal(-(terminal.pid as i32), libc::SIGKILL);
        });
    }

    fn signal(&self, target: i32, signal: i32) {
        // While the input is still here the process has not been reaped, so its id is its own.
        let input = lock(&self.input);
        if input.is_some() && self.pid > 1 {
            // SAFETY: kill takes no pointers. The target is a child of this process.
            unsafe { libc::kill(target, signal) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(10);

    struct Running {
        terminal: Arc<Terminal>,
        exit: mpsc::Receiver<Exit>,
    }

    fn shell(script: &str) -> Running {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", script]);
        let (sender, exit) = mpsc::channel();
        let terminal = Terminal::spawn(command, Size::default(), move |status| sender.send(status).unwrap()).unwrap();
        Running { terminal, exit }
    }

    impl Running {
        fn watch(&self, viewer_id: u32) -> mpsc::Receiver<Vec<u8>> {
            let (sender, receiver) = mpsc::channel();
            self.terminal.attach(viewer_id, move |bytes| sender.send(bytes.to_vec()).is_ok());
            receiver
        }
    }

    fn read_until(receiver: &mpsc::Receiver<Vec<u8>>, wanted: &str) -> String {
        let (mut seen, end) = (String::new(), Instant::now() + LIMIT);
        while !seen.contains(wanted) {
            let left = end.saturating_duration_since(Instant::now());
            let bytes = receiver.recv_timeout(left).unwrap_or_else(|_| panic!("no {wanted:?} in {seen:?}"));
            seen += &String::from_utf8_lossy(&bytes);
        }
        seen
    }

    #[test]
    fn is_an_interactive_terminal() {
        let it = shell("test -t 0 && test -t 1 && echo ready; read line; echo \"got $line\"; stty size; exit 7");
        let output = it.watch(1);
        read_until(&output, "ready");
        it.terminal.resize(Size { cols: 91, rows: 33 }).unwrap();
        it.terminal.write("გამარჯობა\r".as_bytes()).unwrap();
        read_until(&output, "33 91");
        assert_eq!(it.exit.recv_timeout(LIMIT).unwrap(), Exit::Code(7));
        assert!(it.terminal.write(b"x").is_err());
    }

    #[test]
    fn closing_a_view_leaves_the_process_and_its_history() {
        let it = shell("echo first; read line; echo second; read line");
        let output = it.watch(1);
        read_until(&output, "first");
        it.terminal.detach(1);
        drop(output);
        it.terminal.write(b"\r").unwrap();
        assert!(it.exit.recv_timeout(Duration::from_millis(300)).is_err(), "it must still be running");
        let again = read_until(&it.watch(2), "second");
        assert!(again.contains("first"));
        it.terminal.write(b"\r").unwrap();
        assert_eq!(it.exit.recv_timeout(LIMIT).unwrap(), Exit::Code(0));
        assert!(read_until(&it.watch(3), "second").contains("first"), "history outlives the process");
    }

    #[test]
    fn a_later_view_learns_for_which_size_each_part_was_printed() {
        let it = shell("echo first; read line; echo second; read line");
        read_until(&it.watch(1), "first");
        for cols in [80, 91] {
            it.terminal.resize(Size { cols, rows: 33 }).unwrap(); // Nothing is printed between.
        }
        it.terminal.resize(Size { cols: 0, rows: 0 }).unwrap(); // A window that is not laid out yet.
        it.terminal.write(b"\r").unwrap();
        let output = it.watch(2);
        let seen = read_until(&output, "second");
        let place = |text: &str| seen.find(text).unwrap_or_else(|| panic!("no {text:?} in {seen:?}"));
        assert!(place("\x1b]7717;120;40\x07") < place("first") && place("first") < place("\x1b]7717;91;33\x07"));
        assert!(place("\x1b]7717;91;33\x07") < place("second") && !seen.contains(";80;"));
        assert_eq!(seen.matches("\x1b]7717;\x07").count(), 1, "it ends, and what is new comes after it");
    }

    #[test]
    fn sizes_move_along_when_the_history_is_cut() {
        let small = Size { cols: 80, rows: 20 };
        let mut output = Output { history: Vec::new(), sizes: vec![(0, Size::default())], viewers: Vec::new(), last_at: Instant::now() };
        output.keep(b"old\n");
        output.resized(small);
        output.keep(&b"0123456789\n".repeat(HISTORY / 11));
        output.resized(Size::default());
        output.keep(&b"abcdefghij\n".repeat(HISTORY / 22));
        assert_eq!(output.sizes.iter().map(|(_, size)| *size).collect::<Vec<_>>(), [small, Size::default()]);
        assert_eq!(output.sizes[0].0, 0);
        assert!(output.history[output.sizes[1].0..].starts_with(b"abcdefghij"));
        assert!(output.history[..output.sizes[1].0].ends_with(b"0123456789\n"));
    }

    #[test]
    fn terminating_one_leaves_the_other() {
        let (one, two) = (shell("exec sleep 30"), shell("exec sleep 30"));
        one.terminal.terminate();
        assert_eq!(one.exit.recv_timeout(LIMIT).unwrap(), Exit::Signal);
        assert!(two.exit.recv_timeout(Duration::from_millis(300)).is_err());
        two.terminal.terminate();
        two.exit.recv_timeout(LIMIT).unwrap();
    }

    #[test]
    fn a_process_that_ignores_the_request_is_killed() {
        let it = shell("trap '' TERM; echo armed; while :; do sleep 0.1; done");
        read_until(&it.watch(1), "armed");
        it.terminal.terminate();
        assert_eq!(it.exit.recv_timeout(LIMIT).unwrap(), Exit::Signal);
    }

    #[test]
    fn history_is_bounded() {
        let it = shell("yes 0123456789 | head -c 3000000; echo; echo END");
        it.exit.recv_timeout(LIMIT).unwrap();
        let history = lock(&it.terminal.output).history.clone();
        assert!(history.len() <= HISTORY + HISTORY / 4);
        assert!(history.starts_with(b"0123456789"));
        assert!(String::from_utf8_lossy(&history).trim_end().ends_with("END"));
    }
}
