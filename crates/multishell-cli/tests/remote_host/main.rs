//! A host reached through a stand-in ssh that runs each command in a scratch
//! home on this machine, with this built helper as the build to copy there.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod fake_host;
mod real_ssh;
mod services;
mod throughput;

use std::time::{Duration, SystemTime};

use multishell_daemon::test_support::{output_until, shell_script_in};
use multishell_daemon::{RemoteHost, keep_connected};
use multishell_test_support::scratch::write_script;
use tokio::time::timeout;

use fake_host::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_host_without_this_build_gets_a_private_copy_and_a_later_connection_finds_it_there() {
    let fake = FakeHost::new();
    let mut first_link = keep_connected(fake.host(this_build()));
    let mut seen = Vec::new();
    let first = connected(&mut first_link.status, &mut seen).await;

    let installed = fake.installed_builds();
    assert_eq!(installed.len(), 1, "{installed:?}");
    assert_eq!(
        std::fs::read(&installed[0]).unwrap(),
        std::fs::read(BUILD).unwrap()
    );
    assert!(seen.contains(&"installing".to_owned()), "{seen:?}");
    stop_daemon(&first).await;
    drop(first_link);

    let copies_before = fake
        .ssh_log()
        .iter()
        .filter(|(_, command)| command.contains("cat >"))
        .count();
    let mut second_link = keep_connected(fake.host(this_build()));
    let second = connected(&mut second_link.status, &mut Vec::new()).await;
    let copies_after = fake
        .ssh_log()
        .iter()
        .filter(|(_, command)| command.contains("cat >"))
        .count();

    assert_eq!((copies_before, copies_after), (1, 1));
    stop_daemon(&second).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_outlives_its_ssh_and_the_reconnected_app_attaches_to_it_as_it_was() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let first = connected(&mut link.status, &mut Vec::new()).await;
    let session = first
        .open_session(shell_script_in(
            fake.home.path(),
            "printf 'before\\n'; read line; printf 'after:%s\\n' \"$line\"; sleep 30",
        ))
        .await
        .unwrap();
    let mut attachment = first.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "before").await;

    fake.end_connection(&first).await;
    let second = connected(&mut link.status, &mut Vec::new()).await;
    let mut reattached = second.attach(session).await.unwrap();
    output_until(&mut reattached.updates, "before").await;
    second.send_input(session, b"typed\r".to_vec()).unwrap();

    output_until(&mut reattached.updates, "after:typed").await;
    stop_daemon(&second).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shell_left_running_reaches_the_ssh_agent_of_the_connection_that_came_back() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let first = connected(&mut link.status, &mut Vec::new()).await;
    let script = "while read line; do readlink \"$SSH_AUTH_SOCK\" || echo no link; done";
    let session = first
        .open_session(shell_script_in(fake.home.path(), script))
        .await
        .unwrap();
    let mut attachment = first.attach(session).await.unwrap();
    first.send_input(session, b"\r".to_vec()).unwrap();
    let first_agent = fake.agent_of_latest_connection();
    output_until(&mut attachment.updates, &first_agent).await;

    fake.end_connection(&first).await;
    let second = connected(&mut link.status, &mut Vec::new()).await;
    let mut reattached = second.attach(session).await.unwrap();
    second.send_input(session, b"\r".to_vec()).unwrap();

    let second_agent = fake.agent_of_latest_connection();
    assert_ne!(second_agent, first_agent);
    output_until(&mut reattached.updates, &second_agent).await;
    stop_daemon(&second).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pane_on_a_host_runs_that_hosts_own_build_as_multishell() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let client = connected(&mut link.status, &mut Vec::new()).await;
    let found = fake.home.path().join("found");
    let script = format!(
        "command -v multishell > '{}'; printf 'looked.'; sleep 30",
        found.display()
    );
    let session = client
        .open_session(shell_script_in(fake.home.path(), &script))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "looked.").await;

    let found = std::fs::read_to_string(found).unwrap();
    let installed = fake.installed_builds();
    assert_eq!(
        std::fs::canonicalize(found.trim()).unwrap(),
        std::fs::canonicalize(&installed[0]).unwrap()
    );
    stop_daemon(&client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_ssh_cannot_reach_is_unreachable_in_ssh_s_own_words() {
    let fake = FakeHost::new();
    let refusing = write_script(
        "echo 'ssh: connect to host build-box port 22: Connection refused' >&2\nexit 255",
        &fake.home.path().join("refusing-ssh"),
    )
    .unwrap();
    let host = RemoteHost {
        ssh: refusing,
        ..fake.host(this_build())
    };

    let reason = unreachable_reason(&mut keep_connected(host).status).await;

    assert!(reason.contains("Connection refused"), "{reason}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_of_another_system_is_unreachable_in_words_that_name_it_and_given_nothing() {
    let fake = FakeHost::new();
    let tools = fake.home.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    write_script(
        "case \"$1\" in -s) echo Linux ;; -m) echo riscv64 ;; esac",
        &tools.join("uname"),
    )
    .unwrap();
    let ssh = write_script(
        &format!(
            "PATH='{}':\"$PATH\" exec '{}' \"$@\"",
            tools.display(),
            fake.ssh.display()
        ),
        &fake.home.path().join("ssh-to-riscv"),
    )
    .unwrap();
    let host = RemoteHost {
        ssh,
        ..fake.host(this_build())
    };

    let reason = unreachable_reason(&mut keep_connected(host).status).await;

    assert_eq!(
        reason,
        "this app has no build of multishell for linux-riscv64"
    );
    assert!(fake.installed_builds().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_with_other_builds_gets_this_one_too_and_loses_only_those_a_month_unused() {
    let fake = FakeHost::new();
    let build_used = |id: &str, days_ago: u64| {
        let folder = fake.home.path().join(".multishell-server").join(id);
        std::fs::create_dir_all(&folder).unwrap();
        let build = std::fs::File::create(folder.join("multishell")).unwrap();
        let used = SystemTime::now() - Duration::from_secs(days_ago * 24 * 60 * 60);
        build.set_modified(used).unwrap();
        folder.join("multishell")
    };
    let last_week = build_used("00000000000000aa", 7);
    let last_season = build_used("00000000000000bb", 90);

    let mut link = keep_connected(fake.host(this_build()));
    let mut seen = Vec::new();
    let client = connected(&mut link.status, &mut seen).await;

    assert!(seen.contains(&"installing".to_owned()), "{seen:?}");
    let installed = fake.installed_builds();
    assert_eq!(installed.len(), 2, "{installed:?}");
    assert!(installed.contains(&last_week));
    assert!(!installed.contains(&last_season));
    stop_daemon(&client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_let_go_of_hangs_up_even_while_another_waits_on_its_status() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let client = connected(&mut link.status, &mut Vec::new()).await;
    let mut waiting = link.status.clone();

    drop(link);

    timeout(PATIENCE, client.closed())
        .await
        .expect("the host stayed connected");
    let ended = timeout(PATIENCE, waiting.changed()).await;
    assert!(matches!(ended, Ok(Err(_))), "the status went on: {ended:?}");
    let mut again = keep_connected(fake.host(this_build()));
    let stopper = connected(&mut again.status, &mut Vec::new()).await;
    stop_daemon(&stopper).await;
}
