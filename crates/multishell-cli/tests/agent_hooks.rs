//! The built `multishell` as each agent's hook line runs it, and the hook
//! commands a person types, under homes the tests write.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use std::path::Path;
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::{
    DaemonSetup, LaunchCommand, SessionLaunch, SessionState, SessionUpdate, TerminalRules,
    TerminalSize, connect_in_process,
};
use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::waiting_shell::WaitingShell;
use serde_json::Value;
use support::{Listener, Run, run, run_with_input};
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(10);

fn report(line: &str) -> SessionStateReport {
    SessionStateReport::parse(line).expect("a report")
}

fn hook(agent_line: &[&str], socket: &str, payload: &str) -> Run {
    run_with_input(agent_line, &[("MULTISHELL_SOCKET", socket)], payload)
}

fn is_silent_success(output: &Run) -> bool {
    output.succeeded() && output.standard_output.is_empty() && output.standard_error.is_empty()
}

#[test]
fn an_agent_hook_payload_becomes_the_matching_report() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let session = Uuid::new_v4();
    let pane = session.to_string().to_uppercase();
    let payload = r#"{"session_id":"s","cwd":"/w/repo","hook_event_name":"Notification",
        "message":"Claude needs your permission to use Bash","notification_type":"permission_prompt"}"#;

    let output = run_with_input(
        &["agent-hook", "--agent", "claude"],
        &[
            ("MULTISHELL_SOCKET", &socket),
            ("MULTISHELL_PANE_ID", &pane),
        ],
        payload,
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert!(output.standard_output.is_empty());
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Attention);
    assert_eq!(sent.session, Some(session));
    assert_eq!(
        sent.message.as_deref(),
        Some("Claude needs your permission to use Bash")
    );
    assert!(sent.pid.is_some_and(|pid| pid > 0));
    assert_eq!(sent.agent_id.as_deref(), Some("claude"));
}

#[test]
fn an_event_that_says_nothing_and_a_missing_app_both_exit_zero_in_silence() {
    let listener = Listener::new(None);
    let ignored = hook(
        &["agent-hook", "--agent", "claude"],
        &listener.path_text(),
        r#"{"hook_event_name":"PreCompact","cwd":"/w"}"#,
    );
    assert!(is_silent_success(&ignored), "{}", ignored.standard_error);
    let orphan = run_with_input(
        &["agent-hook", "--agent", "claude"],
        &[],
        r#"{"hook_event_name":"Stop","cwd":"/w"}"#,
    );
    assert!(is_silent_success(&orphan), "{}", orphan.standard_error);
    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn a_gemini_turn_that_has_ended_is_done_with_gemini_at_the_prompt() {
    let listener = Listener::new(None);
    let output = hook(
        &["agent-hook", "--agent", "gemini"],
        &listener.path_text(),
        r#"{"hook_event_name":"AfterAgent","cwd":"/w/repo"}"#,
    );
    assert!(is_silent_success(&output), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Done);
    assert_eq!(sent.agent_id.as_deref(), Some("gemini"));
    assert_eq!(sent.working_directory.as_deref(), Some("/w/repo"));
}

#[test]
fn an_antigravity_stop_named_by_the_hook_line_is_done_in_its_first_workspace() {
    let listener = Listener::new(None);
    let output = hook(
        &["agent-hook", "--agent", "antigravity", "--event", "Stop"],
        &listener.path_text(),
        r#"{"conversationId":"c","terminationReason":"NO_TOOL_CALL","fullyIdle":true,
            "workspacePaths":["/w/repo"]}"#,
    );
    assert!(is_silent_success(&output), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Done);
    assert_eq!(sent.agent_id.as_deref(), Some("antigravity"));
    assert_eq!(sent.working_directory.as_deref(), Some("/w/repo"));
}

#[test]
fn claudes_permission_request_moves_the_dot_silently_and_without_words() {
    let listener = Listener::new(None);
    let output = hook(
        &["agent-hook", "--agent", "claude"],
        &listener.path_text(),
        r#"{"hook_event_name":"PermissionRequest","cwd":"/w/repo",
            "permission_mode":"default","tool_name":"Bash"}"#,
    );
    assert!(is_silent_success(&output), "{}", output.standard_error);
    let sent = report(&listener.wait_for_lines(1)[0]);
    assert_eq!(sent.state, ReportedState::Attention);
    assert_eq!(sent.is_silent, Some(true));
    assert_eq!(sent.message, None);
}

#[test]
fn a_permission_request_in_a_mode_that_never_asks_says_nothing() {
    let listener = Listener::new(None);
    let output = hook(
        &["agent-hook", "--agent", "claude"],
        &listener.path_text(),
        r#"{"hook_event_name":"PermissionRequest","cwd":"/w/repo","permission_mode":"dontAsk"}"#,
    );
    assert!(is_silent_success(&output), "{}", output.standard_error);
    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn a_hook_line_naming_no_agent_reports_nothing_and_exits_zero_in_silence() {
    let listener = Listener::new(None);
    let output = hook(
        &["agent-hook"],
        &listener.path_text(),
        r#"{"hook_event_name":"Stop","cwd":"/w"}"#,
    );
    assert!(is_silent_success(&output), "{}", output.standard_error);
    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn the_first_builds_claude_hook_line_exits_zero_in_silence_and_reports_nothing() {
    let listener = Listener::new(None);
    let output = hook(
        &["claude-hook", "--help"],
        &listener.path_text(),
        r#"{"hook_event_name":"Stop","cwd":"/w"}"#,
    );
    assert!(is_silent_success(&output), "{}", output.status);
    assert!(listener.lines_up_to_a_barrier().is_empty());
}

#[test]
fn geminis_done_names_the_shells_it_left_running_and_resumes_only_when_set_to() {
    let listener = Listener::new(None);
    let socket = listener.path_text();
    let home = scratch_dir("gemini-home");
    let settings = home.path().join(".gemini/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let gemini_home = home.path().display().to_string();
    let system = home.path().join("system.json").display().to_string();
    let environment = [
        ("MULTISHELL_SOCKET", socket.as_str()),
        ("GEMINI_CLI_HOME", gemini_home.as_str()),
        ("GEMINI_CLI_SYSTEM_SETTINGS_PATH", system.as_str()),
    ];
    let shell = WaitingShell::marked("_bgpids_file=/tmp/gemini-shell-test/bgpids.tmp").unwrap();
    let send = |agent: &str, payload: &str| {
        let output = run_with_input(&["agent-hook", "--agent", agent], &environment, payload);
        assert!(is_silent_success(&output), "{}", output.standard_error);
    };

    send(
        "gemini",
        r#"{"hook_event_name":"AfterAgent","cwd":"/w/repo"}"#,
    );
    send(
        "gemini",
        r#"{"hook_event_name":"BeforeTool","cwd":"/w/repo"}"#,
    );
    send("claude", r#"{"hook_event_name":"Stop","cwd":"/w/repo"}"#);
    std::fs::write(
        &settings,
        "{\n  // Both are needed before a shell's end starts a turn.\n  \
         \"experimental\": { \"modelSteering\": true },\n  \
         \"tools\": { \"shell\": { \"backgroundCompletionBehavior\": \"inject\" } }\n}\n",
    )
    .unwrap();
    send(
        "gemini",
        r#"{"hook_event_name":"AfterAgent","cwd":"/w/repo"}"#,
    );

    let reports: Vec<SessionStateReport> = listener
        .wait_for_lines(4)
        .iter()
        .map(|line| report(line))
        .collect();
    assert_eq!(reports[0].state, ReportedState::Done);
    assert!(
        reports[0]
            .background_shells
            .as_ref()
            .is_some_and(|shells| shells.contains(&shell.pid())),
        "{:?}",
        reports[0].background_shells
    );
    assert_eq!(reports[0].resumes_after_workers, None);
    assert_eq!(reports[1].background_shells, None);
    assert_eq!(reports[2].background_shells, None);
    assert_eq!(reports[3].resumes_after_workers, Some(true));
}

#[tokio::test]
async fn a_hook_inside_a_session_reaches_the_daemons_socket_and_sets_the_panes_state() {
    let socket = multishell_test_support::scratch::ScratchSocket::new("hook-end-to-end");
    let home = scratch_dir("hook-end-to-end");
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        ..DaemonSetup::default()
    };
    let client = connect_in_process(setup).await.unwrap();
    let pane = Uuid::new_v4();
    let payload = r#"{"hook_event_name":"Notification","cwd":"/w/repo","message":"Claude needs your permission to use Bash","notification_type":"permission_prompt"}"#;
    let hook_line = format!(
        "printf '%s' '{payload}' | '{}' agent-hook --agent claude; sleep 10",
        env!("CARGO_BIN_EXE_multishell-cli")
    );
    let session = client
        .open_session(launch(home.path(), pane, &hook_line))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let summary = tokio::time::timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            if let SessionUpdate::Changed(summary) = update
                && summary.state == Some(SessionState::Waiting)
            {
                return summary;
            }
        }
        panic!("the session ended before the hook's report arrived");
    })
    .await
    .expect("the hook's report never arrived");
    assert_eq!(
        summary.detail.message.as_deref(),
        Some("Claude needs your permission to use Bash")
    );
    assert_eq!(summary.agent.as_deref(), Some("claude"));
}

fn launch(home: &Path, pane: Uuid, script: &str) -> SessionLaunch {
    let home_text = home.display().to_string();
    SessionLaunch {
        pane,
        command: Some(LaunchCommand {
            program: "/bin/sh".into(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
        }),
        tab_command: None,
        action_script: None,
        shell: None,
        directory: home.to_owned(),
        size: TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        environment: vec![
            ("HOME".to_owned(), home_text.clone()),
            ("XDG_DATA_HOME".to_owned(), home_text),
            ("HISTFILE".to_owned(), String::new()),
            ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ],
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
}

fn printed_file(output: &Run) -> String {
    let fields: Value = serde_json::from_str(&output.standard_output).expect("JSON");
    fields["file"].as_str().expect("a file").to_owned()
}

#[test]
fn printing_the_hooks_gives_the_file_as_install_writes_it_without_touching_any_file() {
    let home = scratch_dir("home");
    let installed = scratch_dir("installed-home");
    let data = scratch_dir("data");
    let home_text = home.path().display().to_string();
    let installed_text = installed.path().display().to_string();
    let data_text = data.path().display().to_string();
    for agent in ["claude", "copilot", "opencode"] {
        let printed = run(
            &["install-agent-hooks", "--agent", agent, "--print"],
            &[("HOME", &home_text), ("XDG_DATA_HOME", &data_text)],
        );
        let install = run(
            &["install-agent-hooks", "--agent", agent],
            &[("HOME", &installed_text), ("XDG_DATA_HOME", &data_text)],
        );
        assert!(
            printed.succeeded() && install.succeeded(),
            "{agent}: {} {}",
            printed.standard_error,
            install.standard_error
        );
        let file = printed_file(&install);
        assert_eq!(
            printed.standard_output,
            std::fs::read_to_string(&file).unwrap(),
            "{agent}"
        );
    }
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn a_typed_hooks_command_refuses_a_misspelt_or_missing_agent() {
    let home = scratch_dir("home");
    let home_text = home.path().display().to_string();
    let environment = [("HOME", home_text.as_str())];

    let misspelt = run(&["install-agent-hooks", "--agnet", "codex"], &environment);
    assert_eq!(misspelt.status, 2, "{}", misspelt.standard_output);
    assert!(misspelt.standard_error.contains("--agnet"));

    let missing = run(&["remove-agent-hooks"], &environment);
    assert_eq!(missing.status, 2);
    assert!(missing.standard_error.contains("--agent"));

    let stray = run(
        &[
            "install-agent-hooks",
            "--agent",
            "codex",
            "--print",
            "extra",
        ],
        &environment,
    );
    assert_eq!(stray.status, 2);

    let unknown = run(
        &["install-agent-hooks", "--agent", "nonesuch"],
        &environment,
    );
    assert_eq!(unknown.status, 2);
    assert!(
        unknown.standard_error.contains(
            "no hooks for nonesuch; known agents: claude, codex, gemini, antigravity, copilot, opencode"
        ),
        "{}",
        unknown.standard_error
    );
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn hooks_are_installed_and_removed_under_the_home_the_helper_is_given() {
    let home = scratch_dir("home");
    let home_text = home.path().display().to_string();
    let file = home.path().join(".codex/hooks.json");

    let installed = run(
        &["install-agent-hooks", "--agent", "codex"],
        &[("HOME", &home_text)],
    );
    assert!(installed.succeeded(), "{}", installed.standard_error);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("agent-hook --agent codex")
    );

    let removed = run(
        &["remove-agent-hooks", "--agent", "codex"],
        &[("HOME", &home_text)],
    );
    assert!(removed.succeeded(), "{}", removed.standard_error);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("agent-hook")
    );
}

#[test]
fn claudes_hooks_are_installed_and_removed_in_the_config_directory_its_variable_names() {
    let home = scratch_dir("home");
    let home_text = home.path().display().to_string();
    let config = home.path().join("claude-work");
    let config_text = config.display().to_string();
    let environment = [
        ("HOME", home_text.as_str()),
        ("CLAUDE_CONFIG_DIR", config_text.as_str()),
    ];
    let file = config.join("settings.json");

    let installed = run(&["install-agent-hooks", "--agent", "claude"], &environment);
    assert!(installed.succeeded(), "{}", installed.standard_error);
    assert_eq!(printed_file(&installed), file.display().to_string());
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("agent-hook --agent claude")
    );
    assert!(!home.path().join(".claude").exists());

    let removed = run(&["remove-agent-hooks", "--agent", "claude"], &environment);
    assert!(removed.succeeded(), "{}", removed.standard_error);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("agent-hook")
    );
}

#[test]
fn installing_and_removing_name_the_agent_and_its_file_as_json() {
    let home = scratch_dir("home");
    let home_text = home.path().display().to_string();
    for command in ["install-agent-hooks", "remove-agent-hooks"] {
        let output = run(&[command, "--agent", "claude"], &[("HOME", &home_text)]);
        let printed: Value = serde_json::from_str(&output.standard_output).expect("JSON");
        assert_eq!(printed["agent"], "claude", "{command}");
        assert!(
            printed["file"]
                .as_str()
                .is_some_and(|file| file.starts_with(&home_text)),
            "{command}"
        );
    }
}

#[test]
fn an_installed_hook_line_runs_the_helper_through_the_link_under_home() {
    let home = scratch_dir("home");
    let home_text = home.path().display().to_string();
    let data = format!("{home_text}/.local/share");
    let printed = run(
        &["install-agent-hooks", "--agent", "codex", "--print"],
        &[("HOME", &home_text), ("XDG_DATA_HOME", &data)],
    );
    assert!(printed.succeeded(), "{}", printed.standard_error);
    assert!(
        printed.standard_output.contains("\\\"$HOME/")
            && printed.standard_output.contains("/multishell\\\""),
        "{}",
        printed.standard_output
    );
}
