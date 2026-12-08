//! RecompLauncher format 1, code events only. All IPC runs off the game thread.

use std::{
    collections::{HashSet, VecDeque},
    ffi::{OsStr, OsString},
    io::{self, Read, Write},
    path::Path,
    sync::{
        OnceLock,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::Duration,
};

use serde_json::{Value, json};

use super::Achievement;

const RETRY: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_millis(250);
static EVENTS: OnceLock<Option<Sender<Event>>> = OnceLock::new();

pub(crate) fn start(data: &Path) {
    EVENTS.get_or_init(|| start_session(data));
}

fn start_session(data: &Path) -> Option<Sender<Event>> {
    #[cfg(not(target_os = "android"))]
    let session = std::env::var_os("RL_SESSION");
    #[cfg(target_os = "android")]
    let session = crate::android::launcher_session().map(OsString::from);

    let session = session.filter(|value| !value.is_empty())?;
    let (sender, receiver) = mpsc::channel();
    let earlier = Achievement::ALL
        .into_iter()
        .filter(|achievement| achievement.unlock_path(data).is_file())
        .collect::<Vec<_>>();
    match std::thread::Builder::new()
        .name("grid-recomp-ach".into())
        .spawn(move || run(&session, receiver, earlier.into_iter()))
    {
        Ok(_) => Some(sender),
        Err(error) => {
            eprintln!("Could not start RecompLauncher achievements: {error}");
            None
        }
    }
}

pub(super) fn earned(achievement: Achievement, frame: u64) {
    if let Some(Some(sender)) = EVENTS.get() {
        let _ = sender.send(Event {
            achievement,
            frame: Some(frame),
        });
    }
}

#[derive(Clone, Copy)]
struct Event {
    achievement: Achievement,
    // Earlier events import local unlocks as Casual according to the launcher protocol.
    frame: Option<u64>,
}

impl Event {
    fn message(self) -> Value {
        let mut message = json!({
            "t": "event",
            "name": self.achievement.id(),
            "frame": self.frame.unwrap_or(0),
        });
        if self.frame.is_none() {
            message["earlier"] = json!(true);
        }
        message
    }
}

fn run(session: &OsString, receiver: Receiver<Event>, earlier: impl Iterator<Item = Achievement>) {
    let mut pending: VecDeque<_> = earlier
        .map(|achievement| Event {
            achievement,
            frame: None,
        })
        .collect();
    let mut seen_live = HashSet::new();
    let mut channel = None;
    loop {
        if channel.is_none() {
            channel = connect(session).ok();
        }
        if let Some(stream) = &mut channel
            && exchange(stream, &mut pending).is_err()
        {
            channel = None;
        }
        match receiver.recv_timeout(if channel.is_some() { IO_TIMEOUT } else { RETRY }) {
            Ok(event) => {
                for event in std::iter::once(event).chain(receiver.try_iter()) {
                    if seen_live.insert(event.achievement) {
                        pending.push_back(event);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn exchange(stream: &mut Channel, pending: &mut VecDeque<Event>) -> io::Result<()> {
    while let Some(event) = pending.front() {
        // Keep the entire line in the queue until it has been written.
        write_json(stream, &event.message())?;
        pending.pop_front();
    }
    // Drain replies so the launcher can write without waiting for DRIG. This client
    // has no memory rules and DRIG shows unlocks in the results, not in a toast.
    let mut scratch = [0; 1024];
    match read_available(stream, &mut scratch) {
        Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
        Ok(_) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn write_json(stream: &mut impl Write, message: &Value) -> io::Result<()> {
    stream.write_all(format!("{message}\n").as_bytes())
}

fn connect(session: &OsStr) -> io::Result<Channel> {
    let mut stream = open(session)?;
    write_json(
        &mut stream,
        &json!({
            "t": "hello", "sdk": 1, "game": "drig-race-driver", "version": env!("CARGO_PKG_VERSION"),
            "console": "", "memory": false,
        }),
    )?;
    Ok(stream)
}

#[cfg(all(unix, not(target_os = "android")))]
type Channel = std::os::unix::net::UnixStream;
#[cfg(target_os = "android")]
type Channel = std::net::TcpStream;
#[cfg(windows)]
type Channel = std::fs::File;

#[cfg(all(unix, not(target_os = "android")))]
fn open(session: &OsStr) -> io::Result<Channel> {
    let path = Path::new(session);
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let stream = Channel::connect(path)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(stream)
}

#[cfg(target_os = "android")]
fn open(session: &OsStr) -> io::Result<Channel> {
    open_loopback(session)
}

#[cfg(any(test, target_os = "android"))]
fn open_loopback(session: &OsStr) -> io::Result<std::net::TcpStream> {
    use std::net::{Ipv4Addr, SocketAddr};
    let (port, key) = session
        .to_str()
        .and_then(|session| session.strip_prefix("tcp:")?.split_once(':'))
        .and_then(|(port, key)| Some((port.parse::<u16>().ok()?, key)))
        .filter(|(port, key)| {
            *port != 0 && key.len() == 32 && key.bytes().all(|c| c.is_ascii_hexdigit())
        })
        .ok_or(io::ErrorKind::InvalidInput)?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = std::net::TcpStream::connect_timeout(&address, IO_TIMEOUT)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    stream.write_all(format!("{key}\n").as_bytes())?;
    Ok(stream)
}

#[cfg(windows)]
fn open(session: &OsStr) -> io::Result<Channel> {
    use std::{
        ffi::c_void,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        ptr::null_mut,
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetNamedPipeHandleState(
            pipe: *mut c_void,
            mode: *mut u32,
            max_count: *mut u32,
            timeout: *mut u32,
        ) -> i32;
    }

    if !session
        .to_str()
        .is_some_and(|value| value.starts_with(r"\\.\pipe\RecompLauncher-"))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let stream = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(session)?;
    let mut pipe_nowait = 1; // PIPE_READMODE_BYTE | PIPE_NOWAIT
    // SAFETY: stream owns a valid pipe handle, and pipe_nowait is readable for this call.
    if unsafe {
        SetNamedPipeHandleState(
            stream.as_raw_handle(),
            &mut pipe_nowait,
            null_mut(),
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(stream)
}

#[cfg(unix)]
fn read_available(stream: &mut Channel, scratch: &mut [u8]) -> io::Result<usize> {
    stream.read(scratch)
}

#[cfg(windows)]
fn read_available(stream: &mut Channel, scratch: &mut [u8]) -> io::Result<usize> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle, ptr::null_mut};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            pipe: *mut c_void,
            buffer: *mut c_void,
            capacity: u32,
            read: *mut u32,
            available: *mut u32,
            left: *mut u32,
        ) -> i32;
    }

    let mut available = 0;
    // SAFETY: stream owns a valid pipe handle, and available is writable for this call.
    if unsafe {
        PeekNamedPipe(
            stream.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut available,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if available == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    let count = scratch.len().min(available as usize);
    stream.read(&mut scratch[..count])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };

    #[test]
    fn hub_list_maps_the_local_achievements_to_numeric_ids() {
        // The full catalogue holds every planned event. The publish list holds
        // exactly the events this build emits, each row copied from the full
        // catalogue, and the reference catalogue flags the same set as
        // implemented. A new trigger fails here until all three agree
        // (docs/RECOMPLAUNCHER_ACHIEVEMENTS.md). The old smoke list stays a
        // subset with the same IDs.
        let parse = |text: &str| -> Value { serde_json::from_str(text).unwrap() };
        let full = parse(include_str!(
            "../../../../docs/recomplauncher-achievements-format1.json"
        ));
        let publish = parse(include_str!(
            "../../../../docs/recomplauncher-achievements-publish.json"
        ));
        let smoke = parse(include_str!(
            "../../../../docs/recomplauncher-achievements-smoke.json"
        ));
        let reference = parse(include_str!(
            "../../../../docs/recomplauncher-achievements.json"
        ));
        for list in [&full, &publish, &smoke] {
            assert_eq!(list["format"], 1);
            assert_eq!(list["game"], "drig-race-driver");
            assert_eq!(list["source"], "events");
        }
        let entries = full["achievements"].as_array().unwrap();
        let mut ids = HashSet::new();
        for achievement in Achievement::ALL {
            let item = entries
                .iter()
                .find(|row| row["event"] == achievement.id())
                .unwrap();
            assert!(ids.insert(item["id"].as_u64().unwrap()));
            assert_eq!(item["title"], achievement.title());
            assert!(matches!(item["points"].as_u64(), Some(5 | 10 | 25 | 50)));
        }
        let emitted: HashSet<&str> = Achievement::ALL.iter().map(|a| a.id()).collect();
        let rows = publish["achievements"].as_array().unwrap();
        let listed: HashSet<&str> = rows.iter().map(|r| r["event"].as_str().unwrap()).collect();
        assert_eq!(listed, emitted, "publish list and emitted events differ");
        assert_eq!(rows.len(), emitted.len());
        let order: Vec<u64> = rows.iter().map(|r| r["id"].as_u64().unwrap()).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "publish list not in ID order");
        for row in rows {
            let item = entries.iter().find(|i| i["event"] == row["event"]).unwrap();
            assert_eq!(item, row, "publish row differs from the full catalogue");
        }
        let flagged: HashSet<&str> = reference["achievements"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["implemented"] == true)
            .map(|r| r["event"].as_str().unwrap())
            .collect();
        assert_eq!(flagged, emitted, "`implemented` flags and emitted events differ");
        for row in smoke["achievements"].as_array().unwrap() {
            assert!(emitted.contains(row["event"].as_str().unwrap()));
            let item = entries.iter().find(|i| i["event"] == row["event"]).unwrap();
            assert_eq!(item["id"], row["id"]);
            assert_eq!(item["title"], row["title"]);
        }
    }

    #[test]
    fn loopback_session_sends_the_key_before_json() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(
            open_loopback(OsStr::new(&format!("tcp:{port}:BAD\nkey")))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        let key = "a09f0123456789ab0123456789abcdef";
        let mut client = open_loopback(OsStr::new(&format!("tcp:{port}:{key}"))).unwrap();
        write_json(&mut client, &json!({"t":"hello"})).unwrap();
        let (server, _) = listener.accept().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut lines = BufReader::new(server).lines().map(Result::unwrap);
        assert_eq!(lines.next().unwrap(), key);
        assert_eq!(
            serde_json::from_str::<Value>(&lines.next().unwrap()).unwrap(),
            json!({"t":"hello"})
        );
    }

    #[cfg(all(unix, not(target_os = "android")))]
    #[test]
    fn desktop_session_imports_earlier_unlocks_and_reconnects_with_live_events() {
        use std::{os::unix::net::UnixListener, thread, time::Instant};

        let path = std::env::temp_dir().join(format!("drig-rl-{}.sock", std::process::id()));
        let accept = |listener: &UnixListener| {
            listener.set_nonblocking(true).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match listener.accept() {
                    Ok((socket, _)) => {
                        socket
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        break BufReader::new(socket);
                    }
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("achievement client did not connect: {error}"),
                }
            }
        };
        let listener = UnixListener::bind(&path).unwrap();
        let session = path.clone().into_os_string();
        let (tx, rx) = mpsc::channel();
        let worker =
            thread::spawn(move || run(&session, rx, [Achievement::FirstFinish].into_iter()));
        let mut first = accept(&listener);
        let read_message = |reader: &mut BufReader<Channel>| {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        };
        let hello = read_message(&mut first);
        assert_eq!(hello["sdk"], 1);
        assert_eq!(hello["game"], "drig-race-driver");
        assert_eq!(hello["memory"], false);
        assert_eq!(
            read_message(&mut first),
            json!({"t":"event","earlier":true,"frame":0,"name":"first-classified-finish"})
        );
        drop(first);
        drop(listener);
        std::fs::remove_file(&path).unwrap();

        tx.send(Event {
            achievement: Achievement::FirstFinish,
            frame: Some(740),
        })
        .unwrap();
        let win = Event {
            achievement: Achievement::FirstWin,
            frame: Some(740),
        };
        tx.send(win).unwrap();
        tx.send(win).unwrap();
        tx.send(Event {
            achievement: Achievement::FlashbackWin,
            frame: Some(900),
        })
        .unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        let mut second = accept(&listener);
        assert_eq!(read_message(&mut second), hello);
        assert_eq!(
            read_message(&mut second),
            json!({"t":"event","frame":740,"name":"first-classified-finish"})
        );
        assert_eq!(
            read_message(&mut second),
            json!({"t":"event","frame":740,"name":"first-circuit-win"})
        );
        assert_eq!(
            read_message(&mut second),
            json!({"t":"event","frame":900,"name":"flashback-circuit-win"})
        );
        drop(tx);
        worker.join().unwrap();
        std::fs::remove_file(path).unwrap();
    }
}
