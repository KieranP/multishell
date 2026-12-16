//! An agent's reports and its program status as a client sees them: the dot,
//! the agent at the prompt, news as it lands, and a worktree's own dot.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::helper_socket::send;
use multishell_daemon::{
    Attachment, Client, DaemonSetup, GitWatchOrder, LaunchCommand, SessionLaunch, SessionState,
    SessionSummary, SessionUpdate, StateNews, TerminalRules, TerminalSize, WatchedProject,
    WatchedWorktree, WorktreeStateEvent, connect_in_process,
};
use multishell_test_support::scratch::{ScratchSocket, scratch_dir};
use tokio::time::timeout;
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(10);

fn launch(home: &Path, pane: Uuid, script: &str, agent: Option<&str>) -> SessionLaunch {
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
            ("HOME".to_owned(), home.display().to_string()),
            ("HISTFILE".to_owned(), String::new()),
            ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ],
        agent: agent.map(str::to_owned),
        colors: None,
        rules: TerminalRules::default(),
    }
}

async fn serving(socket: &ScratchSocket) -> Client {
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        ..DaemonSetup::default()
    };
    connect_in_process(setup).await.unwrap()
}

async fn report(socket: &Path, report: SessionStateReport) {
    let socket = socket.to_owned();
    tokio::task::spawn_blocking(move || {
        send(&report.encoded_line().unwrap(), &socket, Some(PATIENCE))
    })
    .await
    .unwrap()
    .unwrap();
}

async fn summary_where(
    attachment: &mut Attachment,
    what: &str,
    wanted: impl Fn(&SessionSummary) -> bool,
) -> SessionSummary {
    timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            if let SessionUpdate::Changed(summary) = update
                && wanted(&summary)
            {
                return summary;
            }
        }
        panic!("the session ended before {what}");
    })
    .await
    .unwrap_or_else(|_| panic!("never {what}"))
}

async fn next_news(attachment: &mut Attachment) -> StateNews {
    timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            if let SessionUpdate::News(news) = update {
                return news;
            }
        }
        panic!("the session ended before any news");
    })
    .await
    .expect("no news came")
}

#[tokio::test]
async fn a_report_moving_the_dot_is_news_and_a_later_attach_hears_only_the_summary() {
    let socket = ScratchSocket::new("news");
    let home = scratch_dir("news");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let session = client
        .open_session(launch(home.path(), pane, "sleep 20", None))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let waiting = SessionStateReport {
        session: Some(pane),
        message: Some("Needs Bash".to_owned()),
        agent_id: Some("claude".to_owned()),
        ..SessionStateReport::new(ReportedState::Attention)
    };
    report(socket.path(), waiting).await;
    let news = next_news(&mut attachment).await;
    assert_eq!(news.state, SessionState::Waiting);
    assert_eq!(news.message.as_deref(), Some("Needs Bash"));

    let mut later = client.attach(session).await.unwrap();
    let summary = summary_where(&mut later, "the summary came", |_| true).await;
    assert_eq!(summary.state, Some(SessionState::Waiting));
    assert_eq!(summary.detail.message.as_deref(), Some("Needs Bash"));
    assert_eq!(summary.agent.as_deref(), Some("claude"));
    while let Ok(update) = later.updates.try_recv() {
        assert!(!matches!(update, SessionUpdate::News(_)), "{update:?}");
    }
}

#[tokio::test]
async fn an_agent_moving_directory_is_told_apart_from_the_summary_and_to_a_later_attach() {
    let socket = ScratchSocket::new("moving");
    let home = scratch_dir("moving");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let session = client
        .open_session(launch(home.path(), pane, "sleep 20", None))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let claude_in = |directory: &str| SessionStateReport {
        session: Some(pane),
        agent_id: Some("claude".to_owned()),
        working_directory: Some(directory.to_owned()),
        ..SessionStateReport::new(ReportedState::Running)
    };

    report(socket.path(), claude_in("/w/main")).await;
    let said = which_were_summaries_up_to_the_move_to(&mut attachment, "/w/main").await;
    assert_eq!(said, [true, false], "the dot's summary, then the directory");
    report(socket.path(), claude_in("/w/main/app")).await;
    let moved = which_were_summaries_up_to_the_move_to(&mut attachment, "/w/main/app").await;
    assert_eq!(moved, [false], "the directory alone");

    let mut later = client.attach(session).await.unwrap();
    let on_attaching = which_were_summaries_up_to_the_move_to(&mut later, "/w/main/app").await;
    assert_eq!(on_attaching, [true, false]);
}

async fn which_were_summaries_up_to_the_move_to(
    attachment: &mut Attachment,
    directory: &str,
) -> Vec<bool> {
    let mut were_summaries = Vec::new();
    timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            match update {
                SessionUpdate::AgentDirectoryMoved(moved) => {
                    were_summaries.push(false);
                    if moved.as_deref() == Some(Path::new(directory)) {
                        return;
                    }
                }
                SessionUpdate::Changed(summary) if summary.agent.is_some() => {
                    were_summaries.push(true);
                }
                _ => {}
            }
        }
        panic!("the session ended before the agent moved");
    })
    .await
    .expect("the agent never moved");
    were_summaries
}

#[tokio::test]
async fn a_programs_own_status_holds_the_dot_and_names_the_agent() {
    let socket = ScratchSocket::new("program");
    let home = scratch_dir("program");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let printing = "printf '\\033]7501;state=working:app=claude-code\\033\\\\'; sleep 20";
    let session = client
        .open_session(launch(home.path(), pane, printing, None))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let summary = summary_where(&mut attachment, "the program held the dot", |summary| {
        summary.state == Some(SessionState::Running)
    })
    .await;
    assert_eq!(summary.agent.as_deref(), Some("claude"));
    assert!(summary.is_agent_working);
}

#[tokio::test]
async fn a_reported_process_that_exits_without_a_report_takes_its_working_dot_with_it() {
    let socket = ScratchSocket::new("poll");
    let home = scratch_dir("poll");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let session = client
        .open_session(launch(home.path(), pane, "sleep 20", None))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let mut agent = std::process::Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let working = SessionStateReport {
        session: Some(pane),
        pid: Some(i32::try_from(agent.id()).unwrap()),
        ..SessionStateReport::new(ReportedState::Running)
    };
    report(socket.path(), working).await;
    summary_where(&mut attachment, "the agent was working", |summary| {
        summary.state == Some(SessionState::Running)
    })
    .await;

    agent.kill().unwrap();
    agent.wait().unwrap();

    summary_where(&mut attachment, "the poll saw the agent go", |summary| {
        summary.state.is_none()
    })
    .await;
}

#[tokio::test]
async fn a_report_naming_only_a_directory_marks_the_watched_worktree_holding_it() {
    let socket = ScratchSocket::new("worktree");
    let worktree = scratch_dir("worktree");
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    let folder = worktree.path().to_owned();
    client.watch_git(GitWatchOrder {
        projects: vec![WatchedProject {
            folder: folder.clone(),
            worktrees: vec![WatchedWorktree {
                folder: folder.clone(),
                ..WatchedWorktree::default()
            }],
            ..WatchedProject::default()
        }],
        ..GitWatchOrder::default()
    });
    client.folder_kind(folder.clone()).await.unwrap();

    let nested = folder.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    let waiting = SessionStateReport {
        working_directory: Some(nested.display().to_string()),
        ..SessionStateReport::new(ReportedState::Attention)
    };
    report(socket.path(), waiting).await;

    let changed = timeout(PATIENCE, events.recv()).await.unwrap().unwrap();
    assert!(matches!(
        changed,
        WorktreeStateEvent::Changed { worktree, state, .. } if worktree == folder && state == Some(SessionState::Waiting)
    ));
    let news = timeout(PATIENCE, events.recv()).await.unwrap().unwrap();
    assert!(matches!(
        news,
        WorktreeStateEvent::News { worktree, news } if worktree == folder && news.state == SessionState::Waiting
    ));
}

#[tokio::test]
async fn looking_at_a_worktree_clears_its_done_and_keeps_none_landing_while_it_is_seen() {
    let socket = ScratchSocket::new("worktree-seen");
    let worktree = scratch_dir("worktree");
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    let folder = worktree.path().to_owned();
    client.watch_git(GitWatchOrder {
        projects: vec![WatchedProject {
            folder: folder.clone(),
            worktrees: vec![WatchedWorktree {
                folder: folder.clone(),
                ..WatchedWorktree::default()
            }],
            ..WatchedProject::default()
        }],
        ..GitWatchOrder::default()
    });
    client.folder_kind(folder.clone()).await.unwrap();
    let report_in_folder = |state| SessionStateReport {
        working_directory: Some(folder.display().to_string()),
        ..SessionStateReport::new(state)
    };
    let next_state =
        async |events: &mut tokio::sync::mpsc::UnboundedReceiver<WorktreeStateEvent>| loop {
            if let WorktreeStateEvent::Changed { state, .. } =
                timeout(PATIENCE, events.recv()).await.unwrap().unwrap()
            {
                return state;
            }
        };

    report(socket.path(), report_in_folder(ReportedState::Running)).await;
    assert_eq!(next_state(&mut events).await, Some(SessionState::Running));
    report(socket.path(), report_in_folder(ReportedState::Done)).await;
    assert_eq!(next_state(&mut events).await, Some(SessionState::Done));

    client
        .set_seen_worktree(Some(folder.clone()))
        .await
        .unwrap();
    assert_eq!(next_state(&mut events).await, None);

    report(socket.path(), report_in_folder(ReportedState::Running)).await;
    assert_eq!(next_state(&mut events).await, Some(SessionState::Running));
    report(socket.path(), report_in_folder(ReportedState::Done)).await;
    assert_eq!(next_state(&mut events).await, None);
}

#[tokio::test]
async fn a_worktree_said_to_be_seen_before_the_watch_order_keeps_no_done() {
    let socket = ScratchSocket::new("worktree-seen-first");
    let worktree = scratch_dir("worktree");
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    let folder = worktree.path().to_owned();
    client
        .set_seen_worktree(Some(folder.clone()))
        .await
        .unwrap();
    client.watch_git(GitWatchOrder {
        projects: vec![WatchedProject {
            folder: folder.clone(),
            worktrees: vec![WatchedWorktree {
                folder: folder.clone(),
                ..WatchedWorktree::default()
            }],
            ..WatchedProject::default()
        }],
        ..GitWatchOrder::default()
    });
    client.folder_kind(folder.clone()).await.unwrap();
    let report_in_folder = |state| SessionStateReport {
        working_directory: Some(folder.display().to_string()),
        ..SessionStateReport::new(state)
    };

    report(socket.path(), report_in_folder(ReportedState::Running)).await;
    report(socket.path(), report_in_folder(ReportedState::Done)).await;

    let mut states = Vec::new();
    while states.last() != Some(&None) {
        if let WorktreeStateEvent::Changed { state, .. } =
            timeout(PATIENCE, events.recv()).await.unwrap().unwrap()
        {
            states.push(state);
        }
    }
    assert_eq!(states, [Some(SessionState::Running), None]);
}

fn order_watching(folders: &[&Path]) -> GitWatchOrder {
    GitWatchOrder {
        projects: folders
            .iter()
            .map(|folder| WatchedProject {
                folder: folder.to_path_buf(),
                worktrees: vec![WatchedWorktree {
                    folder: folder.to_path_buf(),
                    ..WatchedWorktree::default()
                }],
                ..WatchedProject::default()
            })
            .collect(),
        ..GitWatchOrder::default()
    }
}

fn waiting_in(folder: &Path) -> SessionStateReport {
    SessionStateReport {
        working_directory: Some(folder.display().to_string()),
        ..SessionStateReport::new(ReportedState::Attention)
    }
}

async fn next_change(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<WorktreeStateEvent>,
    what: &str,
) -> (std::path::PathBuf, Option<SessionState>) {
    loop {
        let event = timeout(PATIENCE, events.recv())
            .await
            .unwrap_or_else(|_| panic!("never {what}"))
            .unwrap();
        if let WorktreeStateEvent::Changed {
            worktree, state, ..
        } = event
        {
            return (worktree, state);
        }
    }
}

#[tokio::test]
async fn whoever_takes_the_worktree_events_over_hears_the_states_that_already_stand() {
    let socket = ScratchSocket::new("worktree-late");
    let worktree = scratch_dir("worktree");
    let folder = worktree.path().to_owned();
    let client = serving(&socket).await;
    let mut first = client.worktree_state_events();
    client.watch_git(order_watching(&[&folder]));
    client.folder_kind(folder.clone()).await.unwrap();
    report(socket.path(), waiting_in(&folder)).await;
    next_change(&mut first, "marked waiting").await;

    let mut later = client.worktree_state_events();

    assert_eq!(
        next_change(&mut later, "heard by the later taker").await,
        (folder, Some(SessionState::Waiting))
    );
}

#[tokio::test]
async fn a_watch_order_that_drops_a_worktree_clears_its_state() {
    let socket = ScratchSocket::new("worktree-narrowed");
    let worktree = scratch_dir("worktree");
    let folder = worktree.path().to_owned();
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    client.watch_git(order_watching(&[&folder]));
    client.folder_kind(folder.clone()).await.unwrap();
    report(socket.path(), waiting_in(&folder)).await;
    next_change(&mut events, "marked waiting").await;

    client.watch_git(order_watching(&[]));

    assert_eq!(next_change(&mut events, "cleared").await, (folder, None));
}

#[tokio::test]
async fn a_report_sent_before_the_first_watch_order_marks_the_worktree_once_watched() {
    let socket = ScratchSocket::new("worktree-early");
    let worktree = scratch_dir("worktree");
    let folder = worktree.path().to_owned();
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    report(socket.path(), waiting_in(&folder)).await;

    client.watch_git(order_watching(&[&folder]));

    assert_eq!(
        next_change(&mut events, "marked once watched").await,
        (folder, Some(SessionState::Waiting))
    );
}

#[tokio::test]
async fn clearing_a_worktrees_own_dot_takes_its_state_and_tells_every_watcher() {
    let socket = ScratchSocket::new("worktree-cleared");
    let worktree = scratch_dir("worktree");
    let folder = worktree.path().to_owned();
    let client = serving(&socket).await;
    let mut events = client.worktree_state_events();
    client.watch_git(order_watching(&[&folder]));
    client.folder_kind(folder.clone()).await.unwrap();
    report(socket.path(), waiting_in(&folder)).await;
    next_change(&mut events, "marked waiting").await;

    client.clear_worktree_state(folder.clone()).await.unwrap();

    assert_eq!(next_change(&mut events, "cleared").await, (folder, None));
}
