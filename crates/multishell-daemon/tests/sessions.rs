//! Sessions run through the in-process daemon, so every test crosses the wire
//! format the app uses.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use multishell_core::shared::terminal::{SessionColors, TerminalSize};
use multishell_daemon::test_support::shell_script_in;
use multishell_daemon::{
    ActionRun, Attachment, Client, ClientError, DaemonSetup, DebugCounts, LaunchCommand,
    RequestFailure, SessionId, SessionLaunch, SessionProgram, SessionUpdate, connect_in_process,
};
use multishell_subprocess::program_exit::ProgramExit;
use multishell_test_support::rerun::{is_rerun, rerun_holding};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::wait::poll_until_async;
use tempfile::TempDir;
use tokio::time::timeout;

/// Only so a hang ends. Debug libghostty checks a whole page for each line scrolled, so
/// 5,000 lines take 4 s on an idle Mac and three times that on a busy one.
const PATIENCE: Duration = Duration::from_secs(60);
/// What a shell with its integration writes where the user starts typing.
const INPUT_START_MARK: &str = "\x1b]133;B";

fn size(columns: u16, rows: u16) -> TerminalSize {
    TerminalSize {
        columns,
        rows,
        cell_width: 8,
        cell_height: 16,
    }
}

async fn opened(script: &str) -> (Client, SessionId, TempDir) {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let session = client
        .open_session(shell_script_in(home.path(), script))
        .await
        .unwrap();
    (client, session, home)
}

/// The snapshot and the output after it, gathered until they contain `wanted`
/// or the session exits. Output a program wrote before the attach is in the snapshot.
async fn output_until(attachment: &mut Attachment, wanted: &str) -> (String, Option<ProgramExit>) {
    let mut text = String::new();
    let gathered = timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            match update {
                SessionUpdate::Changed(_)
                | SessionUpdate::News(_)
                | SessionUpdate::AgentDirectoryMoved(_)
                | SessionUpdate::ClipboardRequested(_)
                | SessionUpdate::PasswordPrompt(_) => {}
                SessionUpdate::Snapshot(_) | SessionUpdate::Output(_) => {
                    text.extend(update.text_for_tests());
                    if text.contains(wanted) {
                        return None;
                    }
                }
                SessionUpdate::Exited(exit) => return exit,
            }
        }
        None
    })
    .await;
    match gathered {
        Ok(exit) => (text, exit),
        Err(_) => panic!("{wanted:?} never came, only {text:?}"),
    }
}

async fn is_written_in_time(file: &Path) -> bool {
    poll_until_async(PATIENCE, || file.exists()).await
}

async fn next_snapshot_text(attachment: &mut Attachment) -> String {
    match attachment.updates.recv().await {
        Some(snapshot @ SessionUpdate::Snapshot(_)) => snapshot.text_for_tests().unwrap(),
        other => panic!("{other:?} came where a snapshot was due"),
    }
}

#[tokio::test]
async fn a_session_streams_its_programs_output_then_its_exit() {
    let (client, session, _home) = opened("printf hi; exit 3").await;
    let mut attachment = client.attach(session).await.unwrap();
    let snapshot = next_snapshot_text(&mut attachment).await;
    let (streamed, exit) = output_until(&mut attachment, "never printed").await;
    let text = snapshot + &streamed;
    assert!(text.contains("hi"), "{text:?}");
    assert_eq!(exit, Some(ProgramExit::Code(3)));
    assert!(attachment.updates.recv().await.is_none());
}

#[tokio::test]
async fn a_session_that_exits_before_the_attach_is_still_seen_to_exit() {
    let (client, session, _home) = opened("printf early").await;
    let mut first = client.attach(session).await.unwrap();
    let (_, exit) = output_until(&mut first, "never printed").await;
    assert_eq!(exit, Some(ProgramExit::Code(0)));
    let mut attachment = client.attach(session).await.unwrap();
    assert!(next_snapshot_text(&mut attachment).await.contains("early"));
    assert!(matches!(
        attachment.updates.recv().await,
        Some(SessionUpdate::Changed(_))
    ));
    assert_eq!(
        attachment.updates.recv().await,
        Some(SessionUpdate::Exited(Some(ProgramExit::Code(0))))
    );
}

#[tokio::test]
async fn typed_input_reaches_the_program_and_is_echoed() {
    let (client, session, _home) = opened(r#"read line; printf "got %s." "$line""#).await;
    let mut attachment = client.attach(session).await.unwrap();
    client.send_input(session, b"hello\r".to_vec()).unwrap();
    let (text, _) = output_until(&mut attachment, "got hello.").await;
    let echoed = text.find("hello\r\n").expect("the pty echoes the line");
    assert!(echoed < text.find("got hello.").unwrap(), "{text:?}");
}

/// Twice what the queues and the pipe between them hold, as they drain and fill again while the
/// interrupt is on its way.
const MOST_AFTER_AN_INTERRUPT: usize = 4 * 1024 * 1024;

const ENDLESS_FLOOD: &str = "exec cat /dev/zero";

/// `script` let go once the session is attached to, so all it writes is streamed.
async fn flooding(script: &str) -> (Client, Attachment, SessionId, TempDir) {
    let (client, session, home) =
        opened(&format!("stty -echo; printf ready.; read go; {script}")).await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "ready.").await;
    client.send_input(session, b"\r".to_vec()).unwrap();
    (client, attachment, session, home)
}

async fn next_output(attachment: &mut Attachment) -> Result<Vec<u8>, ProgramExit> {
    timeout(PATIENCE, async {
        loop {
            match attachment.updates.recv().await.unwrap() {
                SessionUpdate::Output(bytes) => return Ok(bytes),
                SessionUpdate::Exited(exit) => return Err(exit.unwrap()),
                _ => {}
            }
        }
    })
    .await
    .expect("the session went quiet")
}

#[tokio::test]
async fn a_flood_reaches_the_app_whole_and_before_the_exit() {
    let length = 8 * 1024 * 1024;
    let script = format!("head -c {length} /dev/zero; printf last");
    let (_client, mut attachment, _, _home) = flooding(&script).await;

    let mut output = Vec::new();
    let exit = loop {
        match next_output(&mut attachment).await {
            Ok(piece) => output.extend(piece),
            Err(exit) => break exit,
        }
    };

    assert_eq!(exit, ProgramExit::Code(0));
    let written = output.iter().filter(|byte| **byte == 0).count();
    assert_eq!(written, length);
    assert!(output.ends_with(b"last"));
}

#[tokio::test]
async fn an_interrupted_flood_ends_within_about_what_the_queues_hold() {
    let (client, mut attachment, session, _home) = flooding(ENDLESS_FLOOD).await;
    let is_full = poll_until_async(PATIENCE, || attachment.updates.capacity() == 0).await;
    assert!(is_full, "the flood never filled the queue");

    client.send_input(session, b"\x03".to_vec()).unwrap();
    let mut came_after = 0;
    let exit = loop {
        match next_output(&mut attachment).await {
            Ok(piece) => came_after += piece.len(),
            Err(exit) => break exit,
        }
    };

    assert_eq!(exit, ProgramExit::Signal(2));
    assert!(came_after <= MOST_AFTER_AN_INTERRUPT, "{came_after} bytes");
}

#[tokio::test]
async fn a_key_typed_beside_a_flooding_pane_is_echoed_while_the_flood_goes_on() {
    let (client, mut flood, flooded, _home) = flooding(ENDLESS_FLOOD).await;
    let reading = tokio::spawn(async move { while next_output(&mut flood).await.is_ok() {} });
    let quiet_home = tempfile::tempdir().unwrap();
    let launch = shell_script_in(quiet_home.path(), "printf ready.; read line");
    let opening = timeout(PATIENCE, client.open_session(launch)).await;
    let quiet = opening.expect("the flood held up an open").unwrap();
    let attaching = timeout(PATIENCE, client.attach(quiet)).await;
    let mut attachment = attaching.expect("the flood held up an attach").unwrap();
    output_until(&mut attachment, "ready.").await;

    for key in ["a", "b", "c", "d", "e"] {
        client.send_input(quiet, key.into()).unwrap();
        output_until(&mut attachment, key).await;
    }

    assert!(!reading.is_finished(), "the flood ended before the keys");
    let closing = timeout(PATIENCE, client.close_session(flooded)).await;
    closing.expect("the flood held up its own close").unwrap();
    reading.abort();
}

#[tokio::test]
async fn a_panes_session_is_ended_by_the_panes_id_and_a_pane_with_none_is_ended_already() {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let ending = shell_script_in(home.path(), "read line");
    let other = shell_script_in(home.path(), "read line; printf typed.");
    let pane = ending.pane;
    let ended = client.open_session(ending).await.unwrap();
    let kept = client.open_session(other).await.unwrap();
    let mut attachment = client.attach(ended).await.unwrap();
    let mut kept_attachment = client.attach(kept).await.unwrap();

    client.close_pane(pane).await.unwrap();
    let (_, exit) = output_until(&mut attachment, "never printed").await;
    let closed_again = client.close_pane(pane).await;
    client.send_input(kept, b"\r".to_vec()).unwrap();
    output_until(&mut kept_attachment, "typed.").await;

    assert_eq!(exit, Some(ProgramExit::Signal(libc::SIGHUP)));
    assert!(closed_again.is_ok());
}

#[tokio::test]
async fn a_resize_reaches_the_size_the_program_reads() {
    let (client, session, _home) = opened(r#"read x; printf "size %s." "$(stty size)""#).await;
    let mut attachment = client.attach(session).await.unwrap();
    client.resize(session, size(50, 12)).await.unwrap();
    client.send_input(session, b"\r".to_vec()).unwrap();
    let (text, _) = output_until(&mut attachment, "size 12 50.").await;
    assert!(text.contains("size 12 50."), "{text:?}");
}

#[tokio::test]
async fn a_session_is_given_none_of_what_the_shell_that_launched_the_app_kept() {
    let kept = [
        ("__MISE_ORIG_PATH", "/launching/bin"),
        ("__MISE_DIFF", "launching"),
        ("DIRENV_DIFF", "launching"),
        ("MULTISHELL_LEADING_PATH", "/launching/helpers"),
        ("MULTISHELL_PORT", "3000"),
        ("DIRENV_LOG_FORMAT", "chosen"),
        ("MISE_DATA_DIR", "chosen"),
    ];
    if !is_rerun() {
        return rerun_holding(
            &kept,
            "a_session_is_given_none_of_what_the_shell_that_launched_the_app_kept",
        );
    }

    let names_safe_to_print =
        "^(__MISE_(ORIG_PATH|DIFF)|DIRENV_|MISE_DATA_DIR|MULTISHELL_(LEADING_PATH|PORT))";
    let script = format!("env | grep -E '{names_safe_to_print}'; printf 'listed.'");
    let (client, session, _home) = opened(&script).await;
    let mut attachment = client.attach(session).await.unwrap();
    let (text, _) = output_until(&mut attachment, "listed.").await;

    assert!(!text.contains("launching"), "{text}");
    assert!(!text.contains("MULTISHELL_PORT"), "{text}");
    assert!(text.contains("DIRENV_LOG_FORMAT=chosen"), "{text}");
    assert!(text.contains("MISE_DATA_DIR=chosen"), "{text}");
}

#[tokio::test]
async fn a_session_finds_the_helper_first_on_its_path_and_is_told_whose_child_its_shell_is() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("helpers");
    std::fs::create_dir(&folder).unwrap();
    let helper = write_script("exit 0", &folder.join("multishell")).unwrap();
    let setup = DaemonSetup {
        helper: Some(helper),
        ..DaemonSetup::default()
    };
    let client = connect_in_process(setup).await.unwrap();
    let heard = home.path().join("heard");
    let mut launch = shell_script_in(
        home.path(),
        &format!(
            "printf '%s\\n' \"$PATH\" \"$MULTISHELL_LEADING_PATH\" \"$MULTISHELL_APP_PID\" \"$PPID\" > '{}'; printf 'told.'",
            heard.display()
        ),
    );
    let given = format!("/usr/bin:{}:/bin", folder.display());
    launch.environment.push(("PATH".to_owned(), given));
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "told.").await;

    let heard = std::fs::read_to_string(heard).unwrap();
    let daemon = std::process::id().to_string();
    assert_eq!(
        heard.lines().collect::<Vec<_>>(),
        [
            format!("{}:/usr/bin:/bin", folder.display()).as_str(),
            folder.to_str().unwrap(),
            &daemon,
            &daemon,
        ]
    );
}

/// What a program in a session finds of its terminal, with `environment` added.
async fn terminal_told(environment: &[(&str, &str)]) -> Vec<String> {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let heard = home.path().join("heard");
    let mut launch = shell_script_in(
        home.path(),
        &format!(
            "{{ echo \"$TERM\"; tput -T xterm-ghostty colors; infocmp | grep -v '^#' | head -n 1; \
             test -r \"$GHOSTTY_RESOURCES_DIR/shell-integration/zsh/ghostty-integration\"; \
             echo $?; }} > '{}' 2>&1; printf 'told.'",
            heard.display()
        ),
    );
    let added = environment
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    launch.environment.extend(added);
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "told.").await;
    let heard = std::fs::read_to_string(heard).unwrap();
    heard.lines().map(str::to_owned).collect()
}

#[tokio::test]
async fn a_session_is_a_ghostty_terminal_its_programs_can_look_up() {
    assert_eq!(
        terminal_told(&[]).await,
        [
            "xterm-ghostty",
            "256",
            "xterm-ghostty|ghostty|Ghostty terminal emulator,",
            "0"
        ]
    );
}

#[tokio::test]
async fn a_session_told_another_terminal_takes_it_and_still_has_ghosttys_entry() {
    let told = terminal_told(&[("TERM", "xterm-256color")]).await;
    assert_eq!(told[..2], ["xterm-256color", "256"]);
    assert!(told[2].starts_with("xterm-256color|"), "{told:?}");
}

/// What `script` writes to its standard output, launched as `shape` leaves it.
async fn written_by(script: &str, shape: impl FnOnce(&mut SessionLaunch)) -> String {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let heard = home.path().join("heard");
    let script = format!("{{ {script}; }} > '{}'; printf 'told.'", heard.display());
    let mut launch = shell_script_in(home.path(), &script);
    shape(&mut launch);
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "told.").await;
    std::fs::read_to_string(heard).unwrap()
}

#[tokio::test]
async fn a_program_is_told_ghosttys_version_and_none_of_the_terminal_the_app_was_opened_from() {
    let inherited = [
        ("TERM_PROGRAM", "Apple_Terminal"),
        ("TERM_PROGRAM_VERSION", "455"),
        ("VTE_VERSION", "7600"),
    ];
    if !is_rerun() {
        return rerun_holding(
            &inherited,
            "a_program_is_told_ghosttys_version_and_none_of_the_terminal_the_app_was_opened_from",
        );
    }
    let script = r#"echo "$TERM_PROGRAM $TERM_PROGRAM_VERSION ${VTE_VERSION-unset}""#;
    assert_eq!(
        written_by(script, |_| {}).await,
        "ghostty 1.4.1-dev unset\n"
    );
}

#[tokio::test]
async fn a_shell_started_in_a_linked_folder_names_it_as_the_link_does() {
    let scratch = scratch_dir("linked");
    let folder = scratch.path();
    std::fs::create_dir_all(folder.join("target")).unwrap();
    let link = folder.join("link");
    std::os::unix::fs::symlink(folder.join("target"), &link).unwrap();

    let named = written_by("pwd", |launch| launch.directory.clone_from(&link)).await;

    assert_eq!(named, format!("{}\n", link.display()));
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_mac_shell_has_a_language_the_system_has_where_nothing_set_one() {
    if !is_rerun() {
        return rerun_holding(
            &[("LANG", "")],
            "a_mac_shell_has_a_language_the_system_has_where_nothing_set_one",
        );
    }
    let script = r#"echo "$LANG""#;
    let language = written_by(script, |_| {}).await;
    let locale = std::path::Path::new("/usr/share/locale").join(language.trim_end());
    assert!(language.ends_with(".UTF-8\n"), "{language}");
    assert!(locale.is_dir(), "{language}");

    let chosen = |launch: &mut SessionLaunch| {
        launch.environment.push(("LANG".into(), "C".into()));
    };
    assert_eq!(written_by(script, chosen).await, "C\n");
}

#[tokio::test]
async fn a_program_that_asked_to_hear_is_told_as_its_pane_is_hidden_and_shown() {
    let script = "stty -icanon -echo min 9; printf '\\033[?2033h'; \
        while :; do dd bs=9 count=1 2>/dev/null | tr '\\033' 'E'; done";
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let launch = shell_script_in(home.path(), script);
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "E[?999;1n").await;

    client.set_visible(session, false).await.unwrap();
    output_until(&mut attachment, "E[?999;2n").await;
    client.set_visible(session, true).await.unwrap();
    output_until(&mut attachment, "E[?999;1n").await;
}

/// Not through sh: bash and sh take the terminal on by themselves, which hid
/// that zsh and fish were given none.
#[tokio::test]
async fn the_pty_is_the_programs_controlling_terminal() {
    let home = tempfile::tempdir().unwrap();
    let mut launch = shell_script_in(home.path(), "");
    launch.runs = SessionProgram::Command(LaunchCommand {
        program: "/bin/cat".into(),
        arguments: vec!["/dev/tty".to_owned()],
    });
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    client.send_input(session, b"typed\r".to_vec()).unwrap();
    let (text, exit) = output_until(&mut attachment, "typed\r\ntyped").await;
    assert_eq!(exit, None, "{text:?}");
}

#[tokio::test]
async fn an_attach_after_output_starts_with_a_snapshot_holding_it() {
    let (client, session, _home) = opened("printf 'before.'; read x").await;
    let mut first = client.attach(session).await.unwrap();
    output_until(&mut first, "before.").await;
    let mut second = client.attach(session).await.unwrap();
    assert!(next_snapshot_text(&mut second).await.contains("before."));
    assert_eq!(second.size, size(80, 24));
}

#[tokio::test]
async fn a_reattach_brings_back_a_history_of_many_pages() {
    let (client, session, _home) = opened("echo the top; seq 5000; echo the end; read x").await;
    let mut first = client.attach(session).await.unwrap();
    output_until(&mut first, "the end").await;

    let mut again = client.attach(session).await.unwrap();

    assert!(next_snapshot_text(&mut again).await.contains("the top"));
}

#[tokio::test]
async fn a_closed_session_hangs_up_its_program_and_goes() {
    let (client, session, home) =
        opened("trap 'touch hung-up; exit 0' HUP; printf ready.; while :; do sleep 1; done").await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "ready.").await;
    client.close_session(session).await.unwrap();
    let gone = timeout(PATIENCE, async {
        loop {
            match client.attach(session).await {
                Err(ClientError::Refused(RequestFailure::NoSuchSession(_))) => return,
                _ => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    })
    .await;
    assert!(gone.is_ok(), "the session outlived its close");
    assert!(
        home.path().join("hung-up").exists(),
        "the program was killed, not hung up"
    );
}

#[tokio::test]
async fn a_program_that_cannot_start_is_refused_with_the_reason() {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let mut launch = shell_script_in(home.path(), "true");
    launch.runs = SessionProgram::Command(LaunchCommand {
        program: home.path().join("missing"),
        arguments: Vec::new(),
    });
    let refused = client.open_session(launch).await;
    assert!(
        matches!(
            refused,
            Err(ClientError::Refused(RequestFailure::LaunchFailed(_)))
        ),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_program_whose_folder_is_gone_starts_all_the_same() {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let mut launch = shell_script_in(home.path(), "printf started");
    launch.directory = home.path().join("unmounted");
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let (text, _) = output_until(&mut attachment, "started").await;
    assert!(text.contains("started"), "{text}");
}

#[tokio::test]
async fn dropping_the_last_client_of_the_in_process_daemon_hangs_up_its_programs() {
    let (client, session, home) =
        opened("trap 'touch hung-up; exit 0' HUP; printf ready.; while :; do sleep 0.1; done")
            .await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "ready.").await;
    drop(client);
    let hung_up = is_written_in_time(&home.path().join("hung-up")).await;
    assert!(hung_up, "the program outlived its client");
}

#[tokio::test]
async fn a_paste_past_the_frame_limit_reaches_the_program_and_keeps_the_connection() {
    let (client, session, _home) =
        opened("stty raw -echo; printf ready.; head -c 17825792 | wc -c | tr -d ' '").await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "ready.").await;
    client
        .send_input(session, vec![b'x'; 17 * 1024 * 1024])
        .unwrap();
    let (text, _) = output_until(&mut attachment, "17825792").await;
    assert!(text.contains("17825792"), "{text:?}");
    client.resize(session, size(70, 20)).await.unwrap();
}

#[tokio::test]
async fn a_tab_command_runs_then_leaves_its_shell_at_a_prompt() {
    let home = tempfile::tempdir().unwrap();
    let mut launch = shell_script_in(home.path(), "");
    launch.shell = Some("/bin/bash".into());
    launch.runs = SessionProgram::TabCommand(vec!["echo".to_owned(), "ran it".to_owned()]);
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let (text, exit) = output_until(&mut attachment, INPUT_START_MARK).await;

    let ran = text.find("ran it").expect("the command ran");
    assert!(ran < text.find(INPUT_START_MARK).unwrap(), "{text:?}");
    assert_eq!(exit, None, "{text:?}");
}

#[tokio::test]
async fn an_actions_run_ends_with_its_script_and_not_with_the_shell_that_takes_its_tab() {
    let home = tempfile::tempdir().unwrap();
    let mut launch = shell_script_in(home.path(), "");
    launch.shell = Some("/bin/bash".into());
    let script = "read line\nprintf 'got %s.' \"$line\"\nexit 3";
    launch.runs = SessionProgram::ActionScript(script.to_owned());
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let before = action_run_once(&mut attachment, |run| run != ActionRun::Ended).await;
    client.send_input(session, b"once\r".to_vec()).unwrap();
    let after = action_run_once(&mut attachment, |run| run == ActionRun::Ended).await;
    client
        .send_input(session, b"echo taken\r".to_vec())
        .unwrap();
    let (text, exit) = output_until(&mut attachment, "taken\r\n\x1b]133;D;0").await;

    assert!(matches!(before, ActionRun::Running { .. }), "{before:?}");
    assert_eq!(after, ActionRun::Ended);
    assert_eq!(exit, None, "{text:?}");
}

async fn action_run_once(
    attachment: &mut Attachment,
    is_wanted: impl Fn(ActionRun) -> bool,
) -> ActionRun {
    timeout(PATIENCE, async {
        loop {
            if let SessionUpdate::Changed(summary) = attachment.updates.recv().await.unwrap()
                && let Some(run) = summary.action_run
                && is_wanted(run)
            {
                return run;
            }
        }
    })
    .await
    .expect("the action's run was never told so")
}

#[tokio::test]
async fn opening_a_pane_whose_session_still_runs_reattaches_to_it() {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let launch = shell_script_in(home.path(), "read line; printf 'got %s.' \"$line\"");
    let first = client.open_session(launch.clone()).await.unwrap();

    let again = client.open_session(launch).await.unwrap();

    assert_eq!(again, first);
    let mut attachment = client.attach(again).await.unwrap();
    client.send_input(again, b"once\r".to_vec()).unwrap();
    let (text, _) = output_until(&mut attachment, "got once.").await;
    assert!(text.contains("got once."), "{text:?}");
}

#[tokio::test]
async fn opening_a_pane_whose_program_has_ended_starts_it_afresh() {
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let launch = shell_script_in(home.path(), "printf done");
    let first = client.open_session(launch.clone()).await.unwrap();
    let mut attachment = client.attach(first).await.unwrap();
    let (_, exit) = output_until(&mut attachment, "never printed").await;
    assert_eq!(exit, Some(ProgramExit::Code(0)));

    let again = client.open_session(launch).await.unwrap();

    assert_ne!(again, first);
}

#[tokio::test]
async fn a_daemon_started_again_never_gives_a_session_an_earlier_daemons_id() {
    let (_first_client, first, _first_home) = opened("read x").await;
    let (_second_client, second, _second_home) = opened("read x").await;

    assert_ne!(first, second);
}

/// The job stays in the ended program's group, ignoring the kernel's hang-up as
/// its leader exits. Linux only: macOS revokes the terminal then, ending the drain.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_daemon_dropped_while_an_ended_programs_output_drains_hangs_up_no_one() {
    let (client, session, home) = opened(
        r#"sh -c 'trap "" HUP
printf ignoring.
while kill -0 "$1" 2>/dev/null; do sleep 0.02; done
trap "touch hung-up; exit 0" HUP
printf armed.
while printf .; do sleep 0.05; done
touch survived' sh $$ &
read x"#,
    )
    .await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "ignoring.").await;
    client.send_input(session, b"\r".to_vec()).unwrap();
    let (text, exit) = output_until(&mut attachment, "armed.").await;
    assert_eq!(exit, None, "{text:?}");

    drop(attachment);
    drop(client);

    let (hung_up, survived) = (home.path().join("hung-up"), home.path().join("survived"));
    let has_ended = poll_until_async(PATIENCE, || hung_up.exists() || survived.exists()).await;
    assert!(has_ended, "the background job never ended");
    assert!(!hung_up.exists(), "a reaped program's group was hung up");
}

async fn next_matching(
    attachment: &mut Attachment,
    mut is_wanted: impl FnMut(&SessionUpdate) -> bool,
) -> SessionUpdate {
    timeout(PATIENCE, async {
        loop {
            let update = attachment.updates.recv().await.unwrap();
            if is_wanted(&update) {
                return update;
            }
        }
    })
    .await
    .expect("the update never came")
}

#[tokio::test]
async fn a_program_reading_the_clipboard_with_no_app_attached_is_refused() {
    let script = "stty -icanon -echo min 6 time 50; printf '\\033]52;c;?\\007'; \
        dd bs=64 count=1 2>/dev/null | tr '\\033\\007' 'EB'; : > answered; read line";
    let (client, session, home) = opened(script).await;
    let answered = home.path().join("answered");
    assert!(is_written_in_time(&answered).await);

    let mut attachment = client.attach(session).await.unwrap();
    let (text, _) = output_until(&mut attachment, "E]52;c;B").await;
    assert!(text.contains("E]52;c;B"), "{text}");
}

#[tokio::test]
async fn a_password_prompt_is_told_while_the_session_is_seen_and_as_it_goes() {
    let (client, session, _home) =
        opened("stty -echo; read secret; stty echo; read line; read line").await;
    client.set_seen(session, true).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let is_prompt = |update: &SessionUpdate| matches!(update, SessionUpdate::PasswordPrompt(_));

    let came = next_matching(&mut attachment, is_prompt).await;
    let mut attached_later = client.attach(session).await.unwrap();
    let on_attaching = next_matching(&mut attached_later, is_prompt).await;
    client.send_input(session, b"hunter2\n".to_vec()).unwrap();
    let went = next_matching(&mut attached_later, is_prompt).await;

    assert_eq!(came, SessionUpdate::PasswordPrompt(true));
    assert_eq!(on_attaching, SessionUpdate::PasswordPrompt(true));
    assert_eq!(went, SessionUpdate::PasswordPrompt(false));
}

#[tokio::test]
async fn a_program_is_told_the_colours_it_was_launched_in_then_those_set_since() {
    let colors = |shade: u8| SessionColors {
        is_dark: shade < 128,
        foreground: [0; 3],
        background: [shade; 3],
        cursor: [0; 3],
        palette: Vec::new(),
    };
    let home = tempfile::tempdir().unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let script = "stty -icanon -echo min 1 time 20; \
        printf '\\033]11;?\\007'; dd bs=64 count=1 2>/dev/null | tr -d '\\033\\007'; \
        dd bs=1 count=1 2>/dev/null; \
        printf '\\033]11;?\\007'; dd bs=64 count=1 2>/dev/null | tr -d '\\033\\007'; read line";
    let mut launch = shell_script_in(home.path(), script);
    launch.colors = Some(colors(0x11));
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let (launched_in, _) = output_until(&mut attachment, "1111/1111/1111").await;

    client.set_colors(session, colors(0xEE)).await.unwrap();
    client.send_input(session, b"x".to_vec()).unwrap();
    let (set_since, _) = output_until(&mut attachment, "eeee/eeee/eeee").await;

    assert!(launched_in.contains("1111/1111/1111"), "{launched_in}");
    assert!(set_since.contains("eeee/eeee/eeee"), "{set_since}");
}

#[tokio::test]
async fn a_long_history_is_compressed_while_its_program_goes_on_printing() {
    const HISTORY_UNCOMPRESSED: u64 = 5_000 * 80 * 8;
    let (client, session, _home) =
        opened("seq 5000; echo the end; while :; do printf .; sleep 0.1; done").await;
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment, "the end").await;
    tokio::spawn(async move { while attachment.updates.recv().await.is_some() {} });

    let compressed = timeout(PATIENCE, async {
        loop {
            let counts = client.read_debug_counts().await.unwrap();
            let held = counts.sessions[0].terminal_memory;
            if held.is_some_and(|held| held < HISTORY_UNCOMPRESSED / 4) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });

    assert!(compressed.await.is_ok());
}

/// A session too busy to answer in time leaves its terminal's memory out.
async fn counts_once_the_terminal_answers(client: &Client) -> DebugCounts {
    timeout(PATIENCE, async {
        loop {
            let counts = client.read_debug_counts().await.unwrap();
            if counts.sessions[0].terminal_memory.is_some() {
                return counts;
            }
        }
    })
    .await
    .expect("the terminal never said what it holds")
}

#[tokio::test]
async fn the_debug_counts_name_a_sessions_program_until_it_ends_and_what_its_terminal_holds() {
    let (client, session, _home) = opened("printf 'PID=%s:END' $$; read line").await;
    let mut attachment = client.attach(session).await.unwrap();
    let (text, _) = output_until(&mut attachment, ":END").await;
    let printed: i32 = text
        .split_once("PID=")
        .and_then(|(_, rest)| rest.split_once(":END"))
        .and_then(|(pid, _)| pid.parse().ok())
        .unwrap();

    let counts = counts_once_the_terminal_answers(&client).await;

    assert_eq!(counts.sessions.len(), 1);
    assert_eq!(counts.sessions[0].session, session);
    assert_eq!(counts.sessions[0].pid, Some(printed));
    assert!(counts.sessions[0].terminal_memory.unwrap() > 0);

    client.send_input(session, b"\n".to_vec()).unwrap();
    while !matches!(
        timeout(PATIENCE, attachment.updates.recv()).await.unwrap(),
        Some(SessionUpdate::Exited(_)) | None
    ) {}
    let counts = client.read_debug_counts().await.unwrap();
    assert_eq!(counts.sessions[0].pid, None);
}

#[tokio::test]
async fn an_image_named_by_a_temporary_file_reaches_a_local_apps_terminal_and_no_remote_ones() {
    for is_local in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let image = home.path().join("tty-graphics-protocol-1");
        std::fs::write(&image, [0xff, 0, 0]).unwrap();
        let script = format!(
            r"read go; path=$(printf %s '{}' | base64 | tr -d '\n'); printf '\033_Ga=T,t=t,f=24,s=1,v=1,q=2;%s\033\\done' $path",
            image.display()
        );
        let mut launch = shell_script_in(home.path(), &script);
        launch.rules.reads_named_images = is_local;
        let client = connect_in_process(DaemonSetup::default()).await.unwrap();
        let session = client.open_session(launch).await.unwrap();
        let mut attachment = client.attach(session).await.unwrap();
        client.send_input(session, b"go\n".to_vec()).unwrap();

        let (output, _) = output_until(&mut attachment, "done").await;

        let sent_whole = "\x1b_Ga=T,f=24,s=1,v=1,q=2,m=0;/wAA\x1b\\";
        assert_eq!(output.contains(sent_whole), is_local, "{output:?}");
        assert_eq!(output.contains("t=t"), !is_local, "{output:?}");
        assert_eq!(image.exists(), !is_local);
    }
}

#[tokio::test]
async fn half_an_image_command_left_at_the_exit_still_goes_out_and_nothing_empty_does() {
    for (written, last) in [
        (r"read go; printf 'all'", "all"),
        (
            r"read go; printf 'all\033_Ga=T,t=f;L2'",
            "all\x1b_Ga=T,t=f;L2",
        ),
    ] {
        let home = tempfile::tempdir().unwrap();
        let mut launch = shell_script_in(home.path(), written);
        launch.rules.reads_named_images = true;
        let client = connect_in_process(DaemonSetup::default()).await.unwrap();
        let session = client.open_session(launch).await.unwrap();
        let mut attachment = client.attach(session).await.unwrap();
        client.send_input(session, b"go\n".to_vec()).unwrap();

        let mut output = Vec::new();
        while let Some(update) = timeout(PATIENCE, attachment.updates.recv()).await.unwrap() {
            if let SessionUpdate::Output(bytes) = update {
                assert!(!bytes.is_empty());
                output.extend(bytes);
            }
        }

        let output = String::from_utf8(output).unwrap();
        assert!(output.ends_with(last), "{output:?}");
    }
}
