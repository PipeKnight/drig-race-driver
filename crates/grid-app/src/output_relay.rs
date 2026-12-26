//! No line this process prints waits for a launcher that does not read.
//!
//! A launcher may start the game with a pipe as its output. A pipe takes
//! 4 to 64 KiB; then the next write waits until the launcher reads. That
//! write holds the lock of `std::io::stdout`, so the next `println!` of any
//! crate waits as well: the render thread first, then the main thread, and
//! the window stops answering (backlog row 789, the start of 26 December).
//!
//! So a process whose stdout or stderr is a pipe puts a pipe of its own in
//! its place. One thread empties that pipe into a queue and never waits for
//! anything else; a second thread, the only one that may wait for the
//! launcher, writes the queue to the launcher's pipe. This covers every
//! line: this crate's, Bevy's, wgpu's, the log's and the panic message.
//! - Past [`LIMIT`] queued bytes whole lines are dropped, and the line
//!   `output_dropped lines=N bytes=N` stands in their place.
//! - A launcher that closed its end gets nothing more; the game plays on.
//! - [`settle`] waits at the end of the program until everything is written,
//!   but gives up on a reader that took nothing for [`PATIENCE`].
//!
//! Files and terminals are written directly, as before. Child processes the
//! game waits for inherit its own pipe: Windows may hold a new process that
//! shares a pipe somebody is stuck writing to. One that outlives the game
//! gets the launcher's pipe, see [`outlives`].

use std::fs::File;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Queued bytes past which lines are dropped: several minutes of play.
const LIMIT: usize = 16 << 20;
/// Bytes per write to the launcher: a pipe takes so many in one piece.
const PIECE: usize = 4096;
/// How long the end of the program waits for a reader that takes nothing.
const PATIENCE: Duration = Duration::from_secs(2);
/// A byte no text contains: [`Relay::settle`] sends it behind the last line.
const MARK: u8 = 0;

#[derive(Default)]
struct Queue {
    bytes: Vec<u8>,
    /// Bytes ever queued and ever written: equal when nothing is left.
    queued: u64,
    written: u64,
    /// Marks sent, marks received, and `queued` at the last one received.
    sent: u64,
    marks: u64,
    marked_at: u64,
    /// The queued text does not end with a line end.
    line_open: bool,
    dropping: bool,
    /// The dropped text ends inside a line: the rest of it goes as well.
    lost_open: bool,
    lost_lines: u64,
    lost_bytes: u64,
    /// The launcher closed its end.
    gone: bool,
    /// When the reader last took something, or the queue stopped being empty.
    moved: Option<Instant>,
}

impl Queue {
    fn accept(&mut self, chunk: &[u8], limit: usize) {
        for (i, text) in chunk.split(|&b| b == MARK).enumerate() {
            if i > 0 {
                self.note_loss();
                self.marks += 1;
                self.marked_at = self.queued;
            }
            self.add(text, limit);
        }
    }

    fn add(&mut self, mut text: &[u8], limit: usize) {
        if text.is_empty() || self.gone {
            return;
        }
        if self.dropping {
            // Go on at the start of a line, once half of the queue is free.
            let start = if self.lost_open { text.iter().position(|&b| b == b'\n').map(|end| end + 1) } else { Some(0) };
            let Some(start) = start.filter(|_| self.bytes.len() <= limit / 2) else {
                return self.lose(text);
            };
            self.lose(&text[..start]);
            self.note_loss();
            self.dropping = false;
            text = &text[start..];
        }
        if self.bytes.len() + text.len() > limit {
            if self.line_open {
                self.push(b"\n");
                // Only its end was missing: the line is whole, not lost.
                text = text.strip_prefix(b"\n").unwrap_or(text);
            }
            (self.dropping, self.lost_open) = (true, false);
            return self.lose(text);
        }
        self.push(text);
    }

    fn push(&mut self, text: &[u8]) {
        let Some(&last) = text.last() else { return };
        if self.queued == self.written {
            self.moved = Some(Instant::now());
        }
        self.bytes.extend_from_slice(text);
        self.queued += text.len() as u64;
        self.line_open = last != b'\n';
    }

    fn lose(&mut self, text: &[u8]) {
        let Some(&last) = text.last() else { return };
        self.lost_open = last != b'\n';
        self.lost_lines += text.iter().filter(|&&b| b == b'\n').count() as u64;
        self.lost_bytes += text.len() as u64;
    }

    fn note_loss(&mut self) {
        if self.lost_bytes > 0 && !self.gone {
            let note = format!("output_dropped lines={} bytes={}\n", self.lost_lines, self.lost_bytes);
            (self.lost_lines, self.lost_bytes) = (0, 0);
            self.push(note.as_bytes());
        }
    }
}

/// The next piece of `bytes` to write: whole lines, where they fit.
fn piece(bytes: &[u8]) -> &[u8] {
    let piece = &bytes[..bytes.len().min(PIECE)];
    match piece.iter().rposition(|&b| b == b'\n') {
        Some(end) => &piece[..=end],
        None => piece,
    }
}

struct Relay {
    queue: Mutex<Queue>,
    changed: Condvar,
    limit: usize,
    patience: Duration,
}

impl Relay {
    fn new(limit: usize, patience: Duration) -> Arc<Self> {
        Arc::new(Relay { queue: Mutex::default(), changed: Condvar::new(), limit, patience })
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Empties the program's own pipe; never waits for the launcher.
    fn empty(&self, mut own: impl Read) {
        let mut chunk = vec![0; 64 << 10];
        loop {
            match own.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => {
                    self.lock().accept(&chunk[..n], self.limit);
                    self.changed.notify_all();
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }

    /// Writes the queue to the launcher.
    fn pass_on(&self, mut launcher: impl Write) {
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            let queue = self.lock();
            let mut queue = self.changed.wait_while(queue, |q| q.bytes.is_empty()).unwrap_or_else(PoisonError::into_inner);
            std::mem::swap(&mut queue.bytes, &mut bytes);
            drop(queue);
            let mut rest = &bytes[..];
            while !rest.is_empty() {
                let piece = piece(rest);
                let result = launcher.write_all(piece).and_then(|()| launcher.flush());
                let mut queue = self.lock();
                if result.is_err() {
                    queue.gone = true;
                    queue.bytes = Vec::new();
                    queue.written = queue.queued;
                    self.changed.notify_all();
                    return;
                }
                queue.written += piece.len() as u64;
                queue.moved = Some(Instant::now());
                drop(queue);
                self.changed.notify_all();
                rest = &rest[piece.len()..];
            }
        }
    }

    /// Waits until everything printed before is written; false when the
    /// reader took nothing for `patience`.
    fn settle(&self, send_mark: impl FnOnce() -> std::io::Result<()>) -> bool {
        let mut queue = self.lock();
        queue.sent += 1;
        let mark = queue.sent;
        drop(queue);
        if send_mark().is_err() {
            return false;
        }
        let start = Instant::now();
        let mut queue = self.lock();
        loop {
            let arrived = queue.marks >= mark;
            if queue.gone || arrived && queue.written >= queue.marked_at {
                return !queue.gone;
            }
            let since = queue.moved.filter(|_| arrived).unwrap_or(start);
            let Some(left) = self.patience.checked_sub(since.elapsed()).filter(|d| !d.is_zero()) else {
                return false;
            };
            queue = self.changed.wait_timeout(queue, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// A relayed stream of this process.
struct Stream {
    relay: Arc<Relay>,
    /// The launcher's pipe.
    launcher: File,
    out: bool,
    err: bool,
}

static STREAMS: OnceLock<Vec<Stream>> = OnceLock::new();

/// Replaces stdout and stderr where they are pipes. Before the first line and
/// before any thread that prints.
pub fn install() {
    let (out, err) = (os::pipe_of(os::OUT), os::pipe_of(os::ERR));
    let one = out.is_some() && err.is_some() && os::same_pipe();
    let mut streams = Vec::new();
    if let Some(launcher) = out {
        streams.extend(start(launcher, true, one));
    }
    if let Some(launcher) = err.filter(|_| !one) {
        streams.extend(start(launcher, false, true));
    }
    if streams.is_empty() || STREAMS.set(streams).is_err() {
        return;
    }
    // The panic message is on its way to the launcher before an abort.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        settle();
    }));
}

/// Without a pipe or a thread the stream stays as it was.
fn start(launcher: File, out: bool, err: bool) -> Option<Stream> {
    let (own, end) = os::own_pipe().ok()?;
    let relay = Relay::new(LIMIT, PATIENCE);
    let (sink, writer) = (launcher.try_clone().ok()?, relay.clone());
    let thread = |name: &str| std::thread::Builder::new().name(name.into());
    thread("output writer").spawn(move || writer.pass_on(sink)).ok()?;
    let reader = relay.clone();
    thread("output reader").spawn(move || reader.empty(own)).ok()?;
    os::replace(end, out, err);
    Some(Stream { relay, launcher, out, err })
}

/// Waits until every printed line reached the launcher; false when it does
/// not read or a stream is closed. At once when nothing is relayed.
pub fn settle() -> bool {
    STREAMS.get().into_iter().flatten().fold(true, |all, stream| {
        let mark = || {
            if stream.out {
                let mut out = std::io::stdout().lock();
                out.write_all(&[MARK])?;
                out.flush()
            } else {
                std::io::stderr().write_all(&[MARK])
            }
        };
        stream.relay.settle(mark) && all
    })
}

/// For a child process that goes on after this one ends: it writes to the
/// launcher itself, or nowhere when the launcher does not read.
pub fn outlives(command: &mut Command) -> &mut Command {
    let reads = settle();
    for stream in STREAMS.get().into_iter().flatten() {
        let end = || match stream.launcher.try_clone() {
            Ok(file) if reads => Stdio::from(file),
            _ => Stdio::null(),
        };
        if stream.out {
            command.stdout(end());
        }
        if stream.err {
            command.stderr(end());
        }
    }
    command
}

#[cfg(windows)]
mod os {
    use std::fs::File;
    use std::os::windows::io::{FromRawHandle, IntoRawHandle};

    type Handle = *mut core::ffi::c_void;
    pub const OUT: u32 = -11i32 as u32;
    pub const ERR: u32 = -12i32 as u32;
    const FILE_TYPE_PIPE: u32 = 3;
    const INVALID: Handle = -1isize as Handle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> Handle;
        fn SetStdHandle(which: u32, handle: Handle) -> i32;
        fn GetFileType(file: Handle) -> u32;
        fn CreatePipe(read: *mut Handle, write: *mut Handle, security: *const core::ffi::c_void, size: u32) -> i32;
        fn GetModuleHandleA(name: *const core::ffi::c_char) -> Handle;
        fn GetProcAddress(module: Handle, name: *const core::ffi::c_char) -> Handle;
    }

    fn handle(which: u32) -> Option<Handle> {
        // SAFETY: a plain query.
        let handle = unsafe { GetStdHandle(which) };
        (!handle.is_null() && handle != INVALID).then_some(handle)
    }

    /// The standard stream when it is a pipe (or a socket).
    pub fn pipe_of(which: u32) -> Option<File> {
        let handle = handle(which)?;
        // SAFETY: an open handle of this process. The copy closes itself; the
        // original stays open.
        unsafe {
            if GetFileType(handle) != FILE_TYPE_PIPE {
                return None;
            }
            let file = std::mem::ManuallyDrop::new(File::from_raw_handle(handle));
            file.try_clone().ok()
        }
    }

    /// Stdout and stderr lead into the same pipe.
    pub fn same_pipe() -> bool {
        let (Some(out), Some(err)) = (handle(OUT), handle(ERR)) else { return false };
        if out == err {
            return true;
        }
        // SAFETY: CompareObjectHandles(HANDLE, HANDLE) -> BOOL of Windows 10;
        // looked up by name, because an import would keep the program from
        // starting where it is missing.
        unsafe {
            let compare = GetProcAddress(GetModuleHandleA(c"kernelbase.dll".as_ptr()), c"CompareObjectHandles".as_ptr());
            if compare.is_null() {
                return false;
            }
            let compare: unsafe extern "system" fn(Handle, Handle) -> i32 = std::mem::transmute(compare);
            compare(out, err) != 0
        }
    }

    /// A pipe with room for a burst of lines while the reader is not running.
    pub fn own_pipe() -> std::io::Result<(File, File)> {
        let (mut read, mut write) = (INVALID, INVALID);
        // SAFETY: two places for the handles, which the files then own.
        unsafe {
            if CreatePipe(&mut read, &mut write, std::ptr::null(), 256 << 10) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok((File::from_raw_handle(read), File::from_raw_handle(write)))
        }
    }

    pub fn replace(end: File, out: bool, err: bool) {
        let handle = end.into_raw_handle();
        // SAFETY: the process owns the handle from here on and never closes
        // it; std reads the standard handle on each write.
        unsafe {
            if out {
                SetStdHandle(OUT, handle);
            }
            if err {
                SetStdHandle(ERR, handle);
            }
        }
    }
}

#[cfg(unix)]
mod os {
    use std::fs::File;
    use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};

    pub const OUT: i32 = 1;
    pub const ERR: i32 = 2;

    fn stat(fd: i32) -> Option<libc::stat> {
        // SAFETY: fstat only fills the structure.
        unsafe {
            let mut stat: libc::stat = std::mem::zeroed();
            (libc::fstat(fd, &mut stat) == 0).then_some(stat)
        }
    }

    /// The standard stream when it is a pipe or a socket.
    pub fn pipe_of(fd: i32) -> Option<File> {
        let kind = stat(fd)?.st_mode & libc::S_IFMT;
        if kind != libc::S_IFIFO && kind != libc::S_IFSOCK {
            return None;
        }
        // SAFETY: fstat has just found the descriptor open.
        let copy = unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned().ok()?;
        Some(File::from(copy))
    }

    /// Stdout and stderr lead into the same pipe.
    pub fn same_pipe() -> bool {
        matches!((stat(OUT), stat(ERR)), (Some(a), Some(b)) if (a.st_dev, a.st_ino) == (b.st_dev, b.st_ino))
    }

    pub fn own_pipe() -> std::io::Result<(File, File)> {
        let (read, write) = std::io::pipe()?;
        Ok((File::from(OwnedFd::from(read)), File::from(OwnedFd::from(write))))
    }

    pub fn replace(end: File, out: bool, err: bool) {
        // SAFETY: puts copies of an open descriptor in the place of 1 and 2.
        unsafe {
            if out {
                libc::dup2(end.as_raw_fd(), OUT);
            }
            if err {
                libc::dup2(end.as_raw_fd(), ERR);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    /// Takes nothing until it is let go, as a launcher that does not read.
    struct Stuck {
        go: Receiver<()>,
        text: Arc<Mutex<Vec<u8>>>,
        closed: bool,
    }

    impl Write for Stuck {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            // An error means: let go for good.
            let _ = self.go.recv();
            if self.closed {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            self.text.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    type Started = (Arc<Relay>, std::io::PipeWriter, std::sync::mpsc::Sender<()>, Arc<Mutex<Vec<u8>>>);

    fn relayed(limit: usize, closed: bool) -> Started {
        let relay = Relay::new(limit, Duration::from_millis(300));
        let (own, end) = std::io::pipe().unwrap();
        let (let_go, go) = channel();
        let text = Arc::new(Mutex::new(Vec::new()));
        let sink = Stuck { go, text: text.clone(), closed };
        let (a, b) = (relay.clone(), relay.clone());
        std::thread::spawn(move || a.pass_on(sink));
        std::thread::spawn(move || b.empty(own));
        (relay, end, let_go, text)
    }

    /// Far more text than the queue takes, and nobody reads: every write
    /// returns, the end of the program does not wait long, and a reader that
    /// starts late gets whole lines and the number of the missing ones.
    #[test]
    fn a_reader_that_takes_nothing_stops_nobody() {
        const LINES: usize = 40_000;
        let (relay, mut end, let_go, text) = relayed(100_000, false);
        for i in 0..LINES {
            // In pieces, as a line of `write!` can come.
            write!(end, "line {i} of ").unwrap();
            writeln!(end, "{LINES}").unwrap();
        }
        let start = Instant::now();
        assert!(!relay.settle(|| end.write_all(&[MARK])));
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        drop(let_go);
        // It gives up until the reader has taken its first piece.
        let start = Instant::now();
        while !relay.settle(|| end.write_all(&[MARK])) {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
        }
        writeln!(end, "after").unwrap();
        assert!(relay.settle(|| end.write_all(&[MARK])));
        let text = String::from_utf8(text.lock().unwrap().clone()).unwrap();
        let (mut whole, mut lost) = (0, 0);
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("output_dropped lines=") {
                lost += rest.split_once(' ').unwrap().0.parse::<usize>().unwrap();
            } else if line.ends_with(" of 40000") && line.starts_with("line ") {
                whole += 1;
            }
        }
        // The line the queue ended in is cut and counts as lost.
        assert_eq!(whole + lost, LINES, "whole {whole} lost {lost}");
        assert!(whole > 1000 && lost > 1000, "whole {whole} lost {lost}");
        assert!(text.ends_with("\nafter\n"));
    }

    /// The queue fills up at each place of a line: a line is either there or
    /// counted, never both.
    #[test]
    fn a_line_is_there_or_counted() {
        const TEXT: &str = "one\ntwo\nsix\nten\nnew\nold\n";
        for (limit, split) in (4..20).flat_map(|limit| (1..8).map(move |split| (limit, split))) {
            let mut queue = Queue::default();
            for part in TEXT.as_bytes().chunks(split) {
                queue.accept(part, limit);
            }
            queue.accept(&[MARK], limit);
            let text = String::from_utf8(queue.bytes).unwrap();
            let lost: usize = text.split("lines=").skip(1).map(|n| n.split(' ').next().unwrap().parse::<usize>().unwrap()).sum();
            let whole = text.lines().filter(|l| l.len() == 3).count();
            assert_eq!(whole + lost, 6, "limit {limit} split {split} {text:?}");
        }
    }

    /// Once the reader has caught up, the next line is there again: only the
    /// rest of a line that lost its start still goes.
    #[test]
    fn the_first_line_after_a_loss_arrives() {
        for (lost, rest) in [("two\nsix\n", ""), ("two\nsi", "x\n")] {
            let mut queue = Queue::default();
            queue.accept(b"one\n", 8);
            queue.accept(lost.as_bytes(), 8);
            queue.bytes.clear();
            queue.accept(rest.as_bytes(), 8);
            queue.bytes.clear();
            queue.accept(b"after", 1000);
            queue.accept(b"\n", 1000);
            assert!(queue.bytes.ends_with(b"after\n"), "{lost:?} {:?}", String::from_utf8_lossy(&queue.bytes));
        }
    }

    /// With a reader every byte arrives, in order, before `settle` returns.
    #[test]
    fn a_reader_gets_every_line() {
        let (relay, mut end, let_go, text) = relayed(LIMIT, false);
        drop(let_go);
        let mut sent = Vec::new();
        for i in 0..20_000 {
            let line = format!("{i} {}\n", "ä".repeat(i % 90));
            end.write_all(line.as_bytes()).unwrap();
            sent.extend_from_slice(line.as_bytes());
        }
        assert!(relay.settle(|| end.write_all(&[MARK])));
        assert!(*text.lock().unwrap() == sent);
    }

    /// A launcher that ended: printing goes on, and nothing waits.
    #[test]
    fn a_closed_launcher_stops_nobody() {
        let (relay, mut end, let_go, text) = relayed(1000, true);
        drop(let_go);
        for i in 0..50_000 {
            writeln!(end, "line {i}").unwrap();
        }
        let start = Instant::now();
        assert!(!relay.settle(|| end.write_all(&[MARK])));
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(text.lock().unwrap().is_empty());
    }

    #[test]
    fn a_piece_ends_with_a_line_where_one_fits() {
        assert_eq!(piece(b"a\nb\nc"), b"a\nb\n");
        assert_eq!(piece(b"abc"), b"abc");
        let long = vec![b'x'; 3 * PIECE];
        assert_eq!(piece(&long).len(), PIECE);
        let mut lines = vec![b'x'; PIECE - 1];
        lines.extend(b"\nnext\n");
        assert_eq!(piece(&lines).len(), PIECE);
    }
}
