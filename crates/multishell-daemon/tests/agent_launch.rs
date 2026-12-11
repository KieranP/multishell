//! An agent tab's first program as the app builds it, run by a session's
//! login shell. A fake agent stands in, named by its full path so no real
//! one on the account's PATH could ever answer.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::shared::agents::{Resumption, agent, agent_command, custom_command_line};
use multishell_core::shared::worktree_placeholder::PlaceholderValues;
use multishell_daemon::{
    DaemonSetup, SessionLaunch, SessionUpdate, TerminalSize, connect_in_process,
};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::is_installed;
use tempfile::TempDir;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(50);
const AWKWARD_TASK: &str = r#"fix it's "done" $HOME `id` \n"#;

struct Scene {
    home: TempDir,
    agent: PathBuf,
    heard: PathBuf,
}

/// A scratch home holding an agent that writes each argument it was given
/// on a line of its own, then exits.
fn scene() -> Scene {
    let home = scratch_dir("agent-home");
    let heard = home.path().join("heard");
    let script = format!(
        "printf '%s\\n' \"$@\" > '{heard}.partial'\nmv '{heard}.partial' '{heard}'",
        heard = heard.display()
    );
    let agent = write_script(&script, &home.path().join("fake-agent")).unwrap();
    Scene { home, agent, heard }
}

fn values() -> PlaceholderValues {
    PlaceholderValues {
        branch: "kp/billing export".to_owned(),
        port: Some(3040),
        project_name: "widgets".to_owned(),
        project_path: "/code/widgets".to_owned(),
        worktree_name: "Billing".to_owned(),
        worktree_path: "/code/widgets-worktrees/billing".to_owned(),
    }
}

fn launch(
    scene: &Scene,
    shell: &str,
    words: Vec<String>,
    extra: Vec<(String, String)>,
) -> SessionLaunch {
    let home = scene.home.path().display().to_string();
    let mut environment = vec![
        ("HOME".to_owned(), home.clone()),
        ("ZDOTDIR".to_owned(), home),
        ("HISTFILE".to_owned(), String::new()),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ];
    environment.extend(extra);
    SessionLaunch {
        pane: uuid::Uuid::new_v4(),
        command: None,
        tab_command: Some(words),
        shell: Some(shell.into()),
        directory: scene.home.path().to_owned(),
        size: TerminalSize {
            columns: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        },
        environment,
        agent: Some("claude".to_owned()),
    }
}

/// What the agent wrote, once it has: sh has no integration to mark a prompt by.
async fn heard_after_running(scene: &Scene, launch: SessionLaunch) -> Vec<String> {
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let session = client.open_session(launch).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let mut said = String::new();
    let waited = timeout(PATIENCE, async {
        while !scene.heard.exists() {
            if let Ok(Some(SessionUpdate::Output(bytes))) =
                timeout(POLL, attachment.updates.recv()).await
            {
                said.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
    })
    .await;
    client.close_session(session).await.unwrap();
    assert!(waited.is_ok(), "the agent never ran: {said:?}");
    let heard = std::fs::read_to_string(&scene.heard).unwrap();
    heard.lines().map(str::to_owned).collect()
}

fn with_program(mut words: Vec<String>, program: &Path) -> Vec<String> {
    words[0] = program.display().to_string();
    words
}

#[tokio::test]
async fn a_new_agent_tab_hands_its_flags_and_task_over_word_for_word() {
    let scene = scene();
    let claude = agent("claude").unwrap();
    let words = agent_command(
        claude,
        Resumption::default(),
        "--model opus --name {{branch}}",
        &values(),
        Some(AWKWARD_TASK),
    )
    .unwrap();
    assert_eq!(words[0], "claude");

    let heard = heard_after_running(
        &scene,
        launch(
            &scene,
            "/bin/sh",
            with_program(words, &scene.agent),
            Vec::new(),
        ),
    )
    .await;

    assert_eq!(
        heard,
        [
            "--model",
            "opus",
            "--name",
            "kp/billing export",
            "--",
            AWKWARD_TASK
        ]
    );
}

#[tokio::test]
async fn a_restored_agent_tab_resumes_its_conversation_by_id() {
    let scene = scene();
    let resumed = Resumption {
        is_restored: true,
        conversation: Some("c-41"),
        is_beside_another_tab_of_its_agent: false,
    };
    let words = agent_command(agent("claude").unwrap(), resumed, "", &values(), None).unwrap();

    let heard = heard_after_running(
        &scene,
        launch(
            &scene,
            "/bin/sh",
            with_program(words, &scene.agent),
            Vec::new(),
        ),
    )
    .await;

    assert_eq!(heard, ["--resume", "c-41"]);
}

#[tokio::test]
async fn a_custom_command_reads_its_values_from_the_environment_in_each_shell() {
    for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
        if !is_installed(shell) {
            continue;
        }
        let scene = scene();
        let name = Path::new(shell).file_name().unwrap().to_str().unwrap();
        let typed = format!(
            "'{}' --on {{{{branch}}}} \"at {{{{worktree_path}}}}\" {{{{task}}}}",
            scene.agent.display()
        );
        let line = custom_command_line(&typed, &values(), name, AWKWARD_TASK);
        let environment = line
            .environment()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        let words = vec!["eval".to_owned(), line.text().to_owned()];

        let heard = heard_after_running(&scene, launch(&scene, shell, words, environment)).await;

        assert_eq!(
            heard,
            [
                "--on",
                "kp/billing export",
                "at /code/widgets-worktrees/billing",
                AWKWARD_TASK,
            ],
            "{shell}"
        );
    }
}
