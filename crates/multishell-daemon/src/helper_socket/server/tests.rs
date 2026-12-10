use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use multishell_test_support::scratch::ScratchSocket;
use multishell_test_support::wait::poll_until;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::helper_socket::claim::lock_path;
use crate::helper_socket::descriptor::closes_on_exec;
use crate::helper_socket::{SocketError, SocketReply, request, send};

const WAIT: Duration = Duration::from_secs(10);

/// A server on a runtime of its own, the test's thread left free for the
/// blocking client. Fields drop in order: the server stops before the runtime goes.
struct Served {
    server: UnixSocketServer,
    socket: ScratchSocket,
    _runtime: Runtime,
}

fn runtime() -> Runtime {
    Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn serve(on_line: impl Fn(String, &SocketReplyChannel<'_>) + Send + Sync + 'static) -> Served {
    let runtime = runtime();
    let socket = ScratchSocket::new("srv");
    let server = UnixSocketServer::new(socket.path(), on_line);
    {
        let _entered = runtime.enter();
        server.start().unwrap();
    }
    Served {
        server,
        socket,
        _runtime: runtime,
    }
}

/// Lines the server read, kept for the test to look at.
fn recording() -> (Served, Arc<Mutex<Vec<String>>>) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&received);
    let served = serve(move |line, _| recorder.lock().unwrap().push(line));
    (served, received)
}

/// Up, but its runtime never runs, as a wedged app would be: nothing accepts.
fn wedged(socket: &ScratchSocket) -> (UnixSocketServer, Runtime) {
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let server = UnixSocketServer::new(socket.path(), |_, _| {});
    {
        let _entered = runtime.enter();
        server.start().unwrap();
    }
    (server, runtime)
}

/// Room for a full backlog of sockets, which the soft limit alone may not hold.
fn raise_descriptor_limit() {
    // SAFETY: rlimit is plain data; all zeroes is a valid value.
    let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
    // SAFETY: getrlimit and setrlimit read and write one live rlimit.
    unsafe {
        libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit);
        limit.rlim_cur = limit.rlim_max.min(10_240);
        libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit);
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn plant_dead_socket(path: &Path) {
    let socket = new_socket(path).unwrap();
    bind(socket.as_fd(), path).unwrap();
}

fn python() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join("python3"))
        .find(|candidate| candidate.is_file())
}

const TAKE_LOCK: &str = "import fcntl, sys
handle = open(sys.argv[1], 'w')
try:
    fcntl.lockf(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    print('took', flush=True)
except OSError:
    print('refused', flush=True)
";

const HOLD_LOCK: &str = "import fcntl, sys, time
handle = open(sys.argv[1], 'w')
fcntl.lockf(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
print('held', flush=True)
time.sleep(60)
";

/// Another process is the only honest reader: a process's own record locks
/// never conflict with each other.
fn lock_answer_from_another_process(python: &Path, lock: &Path) -> String {
    let output = Command::new(python)
        .args(["-c", TAKE_LOCK])
        .arg(lock)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn lines_from_several_clients_arrive_whole_and_the_file_is_private() {
    let (served, received) = recording();
    let socket = served.socket.path();
    assert_eq!(mode(socket), 0o600);

    send("one\ntwo\n", socket, None).unwrap();
    send("three without newline", socket, None).unwrap();
    send("four\nfive", socket, None).unwrap();

    assert!(poll_until(WAIT, || received.lock().unwrap().len() == 5));
    let lines: BTreeSet<String> = received.lock().unwrap().iter().cloned().collect();
    let expected = ["five", "four", "one", "three without newline", "two"];
    assert_eq!(lines, expected.into_iter().map(String::from).collect());
}

#[test]
fn the_listening_socket_is_not_inherited_by_a_program_the_app_starts() {
    let socket = ScratchSocket::new("srv");
    let server = UnixSocketServer::new(socket.path(), |_, _| {});

    let listener = server.bind_and_listen().unwrap();

    assert!(closes_on_exec(listener.as_fd()));
}

#[test]
fn a_stale_socket_file_is_replaced_but_a_live_one_is_not() {
    let runtime = runtime();
    let _entered = runtime.enter();
    let socket = ScratchSocket::new("srv");
    let first = UnixSocketServer::new(socket.path(), |_, _| {});
    first.start().unwrap();

    let second = UnixSocketServer::new(socket.path(), |_, _| {});
    let failure = second.start().unwrap_err();
    assert_eq!(failure.kind, SocketFailureKind::InUse);
    assert!(socket.path().exists(), "the live socket was not unlinked");

    first.stop();
    plant_dead_socket(socket.path());
    assert!(socket.path().exists());
    second.start().unwrap();
    second.stop();
    assert!(!socket.path().exists(), "stop unlinks");
}

#[cfg(target_os = "macos")]
#[test]
fn a_live_server_whose_backlog_is_full_refuses_connects_like_a_dead_one() {
    raise_descriptor_limit();
    let socket = ScratchSocket::new("srv");
    let (_server, _runtime) = wedged(&socket);

    let mut pending = Vec::new();
    let mut refused = false;
    while pending.len() < 1024 && !refused {
        let connection = new_socket(socket.path()).unwrap();
        match connect(connection.as_fd(), socket.path()) {
            Ok(()) => pending.push(connection),
            Err(_) => refused = true,
        }
    }
    assert!(
        refused,
        "the backlog never filled, so nothing is being tested"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_live_server_whose_backlog_is_full_turns_a_probe_away_as_in_use() {
    raise_descriptor_limit();
    let socket = ScratchSocket::new("srv");
    let (_server, _runtime) = wedged(&socket);
    let mut pending = Vec::new();
    let mut full = false;
    while pending.len() < 10_000 && !full {
        let connection = new_socket(socket.path()).unwrap();
        set_nonblocking(connection.as_fd());
        match connect(connection.as_fd(), socket.path()) {
            Ok(()) => pending.push(connection),
            Err(_) => full = true,
        }
    }
    assert!(full, "the backlog never filled, so nothing is being tested");

    let second = UnixSocketServer::new(socket.path(), |_, _| {});
    let failure = second.probe_and_unlink_stale().unwrap_err();

    assert_eq!(failure.kind, SocketFailureKind::InUse);
    assert!(socket.path().exists());
}

#[test]
fn a_server_whose_runtime_is_busy_holds_a_hundred_connects_without_refusing_one() {
    let socket = ScratchSocket::new("srvburst");
    let (_server, _runtime) = wedged(&socket);

    let pending: Vec<_> = (0..100)
        .map(|_| {
            let connection = new_socket(socket.path()).unwrap();
            connect(connection.as_fd(), socket.path()).unwrap();
            connection
        })
        .collect();

    assert_eq!(pending.len(), 100);
}

#[test]
fn a_socket_whose_claim_another_process_holds_is_not_taken_over() {
    let Some(python) = python() else { return };
    let runtime = runtime();
    let _entered = runtime.enter();
    let socket = ScratchSocket::new("srv");
    let server = UnixSocketServer::new(socket.path(), |_, _| {});
    plant_dead_socket(socket.path());
    let mut holder = Command::new(python)
        .args(["-c", HOLD_LOCK])
        .arg(socket.lock_path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut announced = [0u8; 4];
    holder
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut announced)
        .unwrap();
    assert_eq!(&announced, b"held");

    let failure = server.start().unwrap_err();

    holder.kill().unwrap();
    holder.wait().unwrap();
    assert_eq!(failure.kind, SocketFailureKind::InUse);
    assert!(socket.path().exists(), "and left it where it was");
}

#[test]
fn the_socket_is_private_whatever_the_umask() {
    // SAFETY: umask takes no pointers.
    let previous = unsafe { libc::umask(0) };
    let served = serve(|_, _| {});
    // SAFETY: umask takes no pointers.
    unsafe { libc::umask(previous) };

    assert_eq!(mode(served.socket.path()), 0o600);
}

#[test]
fn a_failed_start_lets_its_claim_go_for_another_process() {
    let Some(python) = python() else { return };
    let long = PathBuf::from(format!("/tmp/{}.sock", "y".repeat(120)));
    let server = UnixSocketServer::new(&long, |_, _| {});

    let failure = server.start().unwrap_err();

    assert_eq!(failure.kind, SocketFailureKind::PathTooLong);
    let answer = lock_answer_from_another_process(&python, &lock_path(&long));
    let _ = std::fs::remove_file(lock_path(&long));
    assert!(answer.starts_with("took"), "the claim was kept: {answer}");
}

#[test]
fn starting_a_live_server_again_keeps_its_claim() {
    let Some(python) = python() else { return };
    let (served, received) = recording();
    {
        let _entered = served._runtime.enter();
        served.server.start().unwrap();
    }

    let answer = lock_answer_from_another_process(&python, &served.socket.lock_path());
    assert!(
        answer.starts_with("refused"),
        "the claim was let go: {answer}"
    );

    send("still here\n", served.socket.path(), None).unwrap();
    assert!(poll_until(WAIT, || !received.lock().unwrap().is_empty()));
    assert_eq!(*received.lock().unwrap(), ["still here"]);
}

fn socket_path_of_length(length: usize) -> PathBuf {
    let path = PathBuf::from(format!("/tmp/{}.sock", "z".repeat(length - 10)));
    assert_eq!(path.as_os_str().len(), length);
    path
}

#[test]
fn a_path_that_fits_only_without_its_staging_suffix_is_refused_by_its_own_name() {
    for length in [MAX_PATH_LEN - 1, MAX_PATH_LEN] {
        let long = socket_path_of_length(length);
        let server = UnixSocketServer::new(&long, |_, _| {});

        let failure = server.start().unwrap_err();

        let _ = std::fs::remove_file(lock_path(&long));
        assert_eq!(failure.kind, SocketFailureKind::PathTooLong, "{length}");
        assert_eq!(failure.path, long, "{length}");
    }
}

#[test]
fn a_path_that_fits_with_its_staging_suffix_starts() {
    let runtime = runtime();
    let _entered = runtime.enter();
    let socket = socket_path_of_length(MAX_PATH_LEN - 2);
    let server = UnixSocketServer::new(&socket, |_, _| {});

    server.start().unwrap();

    assert!(socket.exists());
    server.stop();
    let _ = std::fs::remove_file(lock_path(&socket));
}

#[test]
fn a_client_that_never_sends_a_newline_is_dropped_at_the_cap() {
    let (served, received) = recording();
    let socket = served.socket.path();

    let _ = send(&"a".repeat(MAX_LINE_LEN + 10), socket, None);
    send("after\n", socket, None).unwrap();

    assert!(poll_until(WAIT, || received
        .lock()
        .unwrap()
        .contains(&"after".to_string())));
    assert_eq!(
        *received.lock().unwrap(),
        ["after"],
        "the flood produced no line"
    );
}

#[test]
fn only_running_out_of_descriptors_or_memory_backs_accepting_off() {
    let backs = |errno| backs_off(&io::Error::from_raw_os_error(errno));
    assert!(backs(libc::EMFILE));
    assert!(backs(libc::ENFILE));
    assert!(backs(libc::ENOBUFS));
    assert!(backs(libc::ENOMEM));
    assert!(!backs(libc::EINTR), "a signal is not an answer");
    assert!(!backs(libc::ECONNABORTED), "the next peer is still waiting");
    assert!(!backs(libc::EINVAL));
}

#[test]
fn an_answer_sent_after_the_clients_eof_still_reaches_it() {
    let served = serve(|line, channel| {
        let reply = channel.open();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            if let Some(reply) = reply {
                reply.send(format!("answer to {line}\n"));
            }
        });
    });

    let answer = request("ping\n", served.socket.path(), Some(WAIT)).unwrap();

    assert_eq!(answer, "answer to ping\n");
}

#[test]
fn a_program_started_while_an_answer_is_pending_does_not_hold_it_open() {
    let started = Arc::new(Mutex::new(Vec::new()));
    let programs = Arc::clone(&started);
    let served = serve(move |_, channel| {
        let reply = channel.open();
        if let Ok(program) = Command::new("/bin/sleep").arg("30").spawn() {
            programs.lock().unwrap().push(program);
        }
        if let Some(reply) = reply {
            reply.send("answer\n");
        }
    });

    let answer = request("ping\n", served.socket.path(), Some(Duration::from_secs(5)));

    for mut program in started.lock().unwrap().drain(..) {
        let _ = program.kill();
        let _ = program.wait();
    }
    assert_eq!(answer.unwrap(), "answer\n");
}

#[test]
fn an_answer_longer_than_the_socket_buffer_arrives_whole() {
    let long = format!("{}\n", "x".repeat(1_000_000));
    let answer_text = long.clone();
    let served = serve(move |_, channel| {
        if let Some(reply) = channel.open() {
            reply.send(answer_text.clone());
        }
    });

    let answer = request("ping\n", served.socket.path(), Some(WAIT)).unwrap();

    assert_eq!(answer.len(), long.len());
}

fn slowly_read(text: &str, socket: &Path) -> String {
    let mut connection = StdUnixStream::connect(socket).unwrap();
    connection.write_all(text.as_bytes()).unwrap();
    connection.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = Vec::new();
    let mut chunk = [0u8; 1024];
    while let Ok(count) = connection.read(&mut chunk) {
        if count == 0 {
            break;
        }
        answer.extend_from_slice(&chunk[..count]);
        std::thread::sleep(Duration::from_micros(20));
    }
    String::from_utf8_lossy(&answer).into_owned()
}

#[test]
fn two_answers_on_one_connection_arrive_each_whole_rather_than_interleaved() {
    let served = serve(|line, channel| {
        if let Some(reply) = channel.open() {
            reply.send(format!("{}\n", line.repeat(1_000_000)));
        }
    });

    for _ in 0..5 {
        let answer = slowly_read("a\nb\n", served.socket.path());

        let lines: Vec<&str> = answer.split_terminator('\n').collect();
        assert_eq!(lines.len(), 2);
        let letters: BTreeSet<BTreeSet<char>> =
            lines.iter().map(|line| line.chars().collect()).collect();
        assert_eq!(
            letters,
            [BTreeSet::from(['a']), BTreeSet::from(['b'])].into()
        );
    }
}

#[test]
fn a_listener_that_never_opens_a_reply_gives_an_empty_answer() {
    let served = serve(|_, _| {});

    assert_eq!(
        request("ping\n", served.socket.path(), Some(WAIT)).unwrap(),
        ""
    );
}

#[test]
fn a_reply_dropped_unsent_closes_the_connection_as_no_answer() {
    let served = serve(|_, channel| drop(channel.open()));

    assert_eq!(
        request("ping\n", served.socket.path(), Some(WAIT)).unwrap(),
        ""
    );
}

#[test]
fn a_reply_held_open_runs_the_client_out_of_time_rather_than_hanging_it() {
    let held: Arc<Mutex<Vec<SocketReply>>> = Arc::new(Mutex::new(Vec::new()));
    let keeper = Arc::clone(&held);
    let served = serve(move |_, channel| {
        if let Some(reply) = channel.open() {
            keeper.lock().unwrap().push(reply);
        }
    });

    let failure = request("ping\n", served.socket.path(), Some(Duration::from_secs(1)));

    let Err(SocketError::NoAnswer(failure)) = failure else {
        panic!("not out of time: {failure:?}");
    };
    assert_eq!(failure.timeout, Duration::from_secs(1));
    assert_eq!(held.lock().unwrap().len(), 1);
}

#[test]
fn a_client_that_stops_reading_holds_up_no_other_answer() {
    let long = format!("{}\n", "x".repeat(4_000_000));
    let answered = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&answered);
    let served = serve(move |line, channel| {
        if let Some(reply) = channel.open() {
            reply.send(if line.starts_with("stuck") {
                long.clone()
            } else {
                "quick\n".to_string()
            });
        }
        recorder.lock().unwrap().push(line);
    });
    let mut stuck = StdUnixStream::connect(served.socket.path()).unwrap();
    stuck.write_all(b"stuck\n").unwrap();
    assert!(
        poll_until(Duration::from_secs(5), || !answered
            .lock()
            .unwrap()
            .is_empty()),
        "the stuck answer is under way"
    );
    let started = Instant::now();

    let answer = request("ping\n", served.socket.path(), Some(WAIT)).unwrap();

    assert_eq!(answer, "quick\n");
    assert!(started.elapsed() < Duration::from_secs(2));
}
