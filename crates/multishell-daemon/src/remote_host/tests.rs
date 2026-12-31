use std::path::Path;
use std::time::Instant;

use multishell_test_support::scratch::{scratch_dir, shell_wait_for, write_script};
use multishell_test_support::wait::poll_until_async;
use tempfile::TempDir;

use super::build_shelf::HostSystem;
use super::reaching::{AnswerLimits, RemoteFailure, install};
use super::*;
use crate::protocol::{Frame, Hello};

const PATIENCE: Duration = Duration::from_secs(10);
/// Past any pipe's room, so a copy waits for the host to read.
const BUILD_LENGTH: usize = 1024 * 1024;
const NEVER_ANSWERS: &str = "sleep 60";
const HAS_NO_BUILD: &str = "echo --multishell-probe--; uname -s; uname -m";
const SAYS_MARKER: &str = r"printf '\n--multishell-daemon-stdio--\n'";

/// A host whose ssh answers each step with a script of the test's.
struct ScriptedHost {
    scratch: TempDir,
    host: RemoteHost,
}

impl ScriptedHost {
    fn new(probe: &str, copy: &str, relay: &str) -> ScriptedHost {
        let scratch = scratch_dir("scripted-host");
        let build = scratch.path().join("multishell");
        std::fs::write(&build, vec![7; BUILD_LENGTH]).unwrap();
        let script = format!(
            "cd '{}' || exit 1\nfor command; do :; done\ncase \"$command\" in\n\
             *--multishell-probe--*) {probe} ;;\n*'cat >'*) {copy} ;;\n*) {relay} ;;\nesac",
            scratch.path().display()
        );
        let ssh = write_script(&script, &scratch.path().join("ssh")).unwrap();
        let host = RemoteHost {
            destination: "build-box".to_owned(),
            ssh,
            builds: BuildShelf::new(Some(build), None),
        };
        ScriptedHost { scratch, host }
    }

    fn with_build_installed(relay: &str) -> ScriptedHost {
        let id = build_shelf::build_id(&vec![7; BUILD_LENGTH]);
        let probe = format!("{HAS_NO_BUILD}; echo .multishell-server/{id}/multishell");
        ScriptedHost::new(&probe, "exit 1", relay)
    }

    async fn failure_within(&self, limits: &AnswerLimits) -> RemoteFailure {
        let connecting = connect(&self.host, limits, || {});
        let connected = tokio::time::timeout(PATIENCE, connecting).await;
        let connected = connected.expect("the host was waited for past its limit");
        connected.err().expect("the host connected")
    }

    fn lines_of(&self, name: &str) -> usize {
        std::fs::read_to_string(self.scratch.path().join(name))
            .map_or(0, |text| text.lines().count())
    }

    async fn until_lines_of(&self, name: &str, count: usize) {
        let has_them = poll_until_async(PATIENCE * 2, || self.lines_of(name) >= count).await;
        assert!(has_them, "{name} never had {count} lines");
    }
}

const SHORT: Duration = Duration::from_millis(300);

fn short(shorten: impl FnOnce(&mut AnswerLimits)) -> AnswerLimits {
    let mut limits = ANSWER_LIMITS;
    shorten(&mut limits);
    limits
}

#[tokio::test]
async fn a_host_whose_login_hangs_is_unreachable_once_its_time_is_up() {
    let hanging = ScriptedHost::new(NEVER_ANSWERS, "exit 1", "exit 1");

    let failure = hanging
        .failure_within(&short(|limits| limits.probe = SHORT))
        .await;

    assert!(
        matches!(failure, RemoteFailure::Unreachable(_)),
        "{failure}"
    );
}

#[tokio::test]
async fn a_daemon_that_never_says_hello_is_given_up_on() {
    let silent = ScriptedHost::with_build_installed(&format!("{SAYS_MARKER}; {NEVER_ANSWERS}"));

    let failure = silent
        .failure_within(&short(|limits| limits.relay = SHORT))
        .await;

    assert!(matches!(failure, RemoteFailure::NoDaemon(_)), "{failure}");
}

#[tokio::test]
async fn a_copy_the_host_stops_reading_is_given_up_on() {
    let stalled = ScriptedHost::new(HAS_NO_BUILD, NEVER_ANSWERS, "exit 1");

    let failure = stalled
        .failure_within(&short(|limits| limits.copy_progress = SHORT))
        .await;

    assert!(
        matches!(failure, RemoteFailure::InstallFailed(_)),
        "{failure}"
    );
}

#[tokio::test]
async fn an_ssh_that_ends_with_no_word_is_told_by_its_status() {
    let refusing = ScriptedHost::new("exit 255", "exit 1", "exit 1");
    let full = ScriptedHost::new(HAS_NO_BUILD, "cat >/dev/null; exit 3", "exit 1");

    for (host, ended) in [
        (refusing, "ssh ended with status 255"),
        (full, "ssh ended with status 3"),
    ] {
        let failure = host.failure_within(&ANSWER_LIMITS).await.to_string();
        assert!(failure.contains(ended), "{failure}");
    }
}

#[tokio::test]
async fn a_slow_copy_goes_on_past_the_limit_while_it_moves() {
    let limit = Duration::from_secs(2);
    let slow = ScriptedHost::new(
        HAS_NO_BUILD,
        "for turn in 1 2 3 4 5 6 7 8 9 10; do dd bs=8192 count=2 2>/dev/null >/dev/null; \
         sleep 0.3; done; cat >/dev/null",
        "exit 1",
    );
    let system = HostSystem::this_machine();
    let build = slow.host.builds.build_for(&system).unwrap().unwrap();
    let started = Instant::now();

    let copied = install(&slow.host, &build, limit).await;

    assert!(copied.is_ok(), "{copied:?}");
    assert!(started.elapsed() > limit);
}

#[tokio::test]
async fn a_copy_ends_with_its_ssh_though_another_process_holds_the_pipes() {
    let held = |copy: &str| {
        let holds = shell_wait_for(Path::new("released"));
        ScriptedHost::new(
            HAS_NO_BUILD,
            &format!("exec 3<&0; {{ {holds}; echo > let-go; }} & {copy}"),
            "exit 1",
        )
    };
    let copied_whole = held("cat >/dev/null; exit 0");
    let left_unread = held("exit 3");
    let limit = Duration::from_secs(2);
    let system = HostSystem::this_machine();

    let mut ended = Vec::new();
    for scripted in [&copied_whole, &left_unread] {
        let build = scripted.host.builds.build_for(&system).unwrap().unwrap();
        let copying = install(&scripted.host, &build, limit);
        ended.push(tokio::time::timeout(PATIENCE, copying).await);
        std::fs::write(scripted.scratch.path().join("released"), "").unwrap();
        scripted.until_lines_of("let-go", 1).await;
    }

    assert!(matches!(ended[0], Ok(Ok(()))), "{ended:?}");
    assert!(
        matches!(ended[1], Ok(Err(RemoteFailure::InstallFailed(_)))),
        "{ended:?}"
    );
}

#[tokio::test]
async fn a_host_let_go_of_at_any_step_of_connecting_has_its_ssh_hung_up() {
    let hangs = "trap 'echo >> hung-up; exit' HUP; echo >> reached; while :; do sleep 0.1; done";
    let hosts = [
        ScriptedHost::new(hangs, "exit 1", "exit 1"),
        ScriptedHost::new(HAS_NO_BUILD, hangs, "exit 1"),
        ScriptedHost::with_build_installed(hangs),
    ];
    for scripted in hosts {
        let link = keep_connected(scripted.host.clone());
        scripted.until_lines_of("reached", 1).await;

        drop(link);

        scripted.until_lines_of("hung-up", 1).await;
    }
}

#[tokio::test]
async fn an_ssh_that_ignores_its_hang_up_is_not_waited_for_past_its_grace() {
    let ignores = "trap '' HUP";
    let connects = ScriptedHost::with_build_installed(&format!(
        "{ignores}; {SAYS_MARKER}; cat hello; {NEVER_ANSWERS}"
    ));
    let hello = Frame::Hello(Hello::ours()).encode().unwrap();
    std::fs::write(connects.scratch.path().join("hello"), hello).unwrap();
    let connection = connect(&connects.host, &ANSWER_LIMITS, || {}).await;
    let connection = connection.expect("the host connected");
    let silent =
        ScriptedHost::with_build_installed(&format!("{ignores}; {SAYS_MARKER}; {NEVER_ANSWERS}"));

    let ended = tokio::time::timeout(PATIENCE, connection.end()).await;
    let failure = silent
        .failure_within(&short(|limits| limits.relay = SHORT))
        .await;

    assert!(ended.is_ok());
    assert!(matches!(failure, RemoteFailure::NoDaemon(_)), "{failure}");
}

#[tokio::test]
async fn a_host_that_drops_each_connection_at_once_is_tried_at_longer_and_longer_waits() {
    let dropping = ScriptedHost::with_build_installed(&format!(
        "echo >> tries; {SAYS_MARKER}; cat hello; sleep 0.2"
    ));
    let hello = Frame::Hello(Hello::ours()).encode().unwrap();
    std::fs::write(dropping.scratch.path().join("hello"), hello).unwrap();
    let mut link = keep_connected(dropping.host.clone());
    dropping.until_lines_of("tries", 1).await;
    let first_try = Instant::now();
    let connected = link
        .status
        .wait_for(|status| matches!(status, HostStatus::Connected(_)));
    assert!(connected.await.is_ok());

    dropping.until_lines_of("tries", 3).await;

    let waited = first_try.elapsed();
    assert!(waited >= FIRST_RETRY * 3 - SHORT, "{waited:?}");
}

#[tokio::test]
async fn a_host_asked_for_during_a_long_wait_is_tried_at_once() {
    let away = ScriptedHost::new("echo >> tries; exit 1", "exit 1", "exit 1");
    let link = keep_connected(away.host.clone());
    away.until_lines_of("tries", 3).await;
    let mut status = link.status.clone();
    let failed = status.wait_for(|status| matches!(status, HostStatus::Unreachable(_)));
    assert!(failed.await.is_ok());
    let asked = Instant::now();

    link.try_now();
    away.until_lines_of("tries", 4).await;

    let waited = asked.elapsed();
    assert!(waited < FIRST_RETRY * 2, "{waited:?}");
}
