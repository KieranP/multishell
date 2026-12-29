//! An agent's reports and its program status as a client sees them: the dot,
//! the agent at the prompt, news as it lands, and a worktree's own dot.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use multishell_core::process_log::lines_logged_since;
use multishell_daemon::control::{ReportedState, SessionStateReport, wire_uuid};
use multishell_daemon::test_support::{
    open_and_attach, report, script_in, serving, summary_where, update_where,
};
use multishell_daemon::{
    Attachment, Client, GitWatchOrder, SessionState, SessionUpdate, StateNews, WatchedProject,
    WatchedWorktree, WorktreeStateEvent,
};
use multishell_test_support::scratch::{ScratchSocket, scratch_dir};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(10);

async fn next_news(attachment: &mut Attachment) -> StateNews {
    let news_of = |update| match update {
        SessionUpdate::News(news) => Some(news),
        _ => None,
    };
    update_where(&mut attachment.updates, "any news came", news_of).await
}

#[tokio::test]
async fn a_report_moving_the_dot_is_news_and_a_later_attach_hears_only_the_summary() {
    let socket = ScratchSocket::new("news");
    let home = scratch_dir("news");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let (session, mut attachment) =
        open_and_attach(&client, script_in(home.path(), pane, "sleep 20")).await;

    let waiting = SessionStateReport {
        pane: Some(pane),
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
    let next = SessionStateReport {
        pane: Some(pane),
        message: Some("Needs Edit".to_owned()),
        agent_id: Some("claude".to_owned()),
        ..SessionStateReport::new(ReportedState::Attention)
    };
    report(socket.path(), next).await;
    let first_heard = next_news(&mut later).await;
    assert_eq!(first_heard.message.as_deref(), Some("Needs Edit"));
}

#[tokio::test]
async fn an_agent_moving_directory_is_told_apart_from_the_summary_and_to_a_later_attach() {
    let socket = ScratchSocket::new("moving");
    let home = scratch_dir("moving");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let (session, mut attachment) =
        open_and_attach(&client, script_in(home.path(), pane, "sleep 20")).await;
    let claude_in = |directory: &str| SessionStateReport {
        pane: Some(pane),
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
    let (_, mut attachment) =
        open_and_attach(&client, script_in(home.path(), pane, printing)).await;

    let summary = summary_where(&mut attachment, "the program held the dot", |summary| {
        summary.state == Some(SessionState::Running)
    })
    .await;
    assert_eq!(summary.agent.as_deref(), Some("claude"));
    assert!(summary.is_agent_working);
}

#[tokio::test]
async fn a_programs_status_is_logged_as_it_lands_without_its_message() {
    let socket = ScratchSocket::new("logged");
    let home = scratch_dir("logged");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let printing = "printf '\\033]7501;state=working:app=claude-code\\033\\\\'; \
        printf '\\033]7501;state=blocked:kind=question:id=task1:msg=QnVpbGRpbmc=\\033\\\\'; sleep 20";
    let before = SystemTime::now();
    let (_, mut attachment) =
        open_and_attach(&client, script_in(home.path(), pane, printing)).await;
    summary_where(&mut attachment, "the program asked", |summary| {
        summary.state == Some(SessionState::Waiting)
    })
    .await;

    let named = format!("{} ", wire_uuid::text(pane));
    let logged: Vec<(String, i32)> = lines_logged_since(before)
        .iter()
        .filter_map(|line| line.text.strip_prefix(&named)?.split_once(" pid="))
        .map(|(status, pid)| (status.to_owned(), pid.parse().unwrap()))
        .collect();
    let statuses: Vec<&str> = logged.iter().map(|(status, _)| status.as_str()).collect();
    assert_eq!(
        statuses,
        [
            "working id=- app=claude-code reason=-",
            "blocked id=task1 app=- reason=question"
        ]
    );
    assert!(logged.iter().all(|(_, pid)| *pid > 1), "{logged:?}");
}

#[tokio::test]
async fn a_reported_process_that_exits_without_a_report_takes_its_working_dot_with_it() {
    let socket = ScratchSocket::new("poll");
    let home = scratch_dir("poll");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let (_, mut attachment) =
        open_and_attach(&client, script_in(home.path(), pane, "sleep 20")).await;
    let mut agent = std::process::Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let working = SessionStateReport {
        pane: Some(pane),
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

fn report_in(folder: &Path, state: ReportedState) -> SessionStateReport {
    SessionStateReport {
        working_directory: Some(folder.display().to_string()),
        ..SessionStateReport::new(state)
    }
}

async fn next_change(
    events: &mut UnboundedReceiver<WorktreeStateEvent>,
    what: &str,
) -> (PathBuf, Option<SessionState>) {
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

/// A client of a daemon with a helper's socket, the worktree events it is told, and a worktree
/// it does not watch yet.
struct WorktreeScene {
    socket: ScratchSocket,
    client: Client,
    events: UnboundedReceiver<WorktreeStateEvent>,
    folder: PathBuf,
    _worktree: TempDir,
}

impl WorktreeScene {
    async fn new(name: &str) -> WorktreeScene {
        let socket = ScratchSocket::new(name);
        let worktree = scratch_dir("worktree");
        let client = serving(&socket).await;
        WorktreeScene {
            events: client.worktree_state_events(),
            folder: worktree.path().to_owned(),
            _worktree: worktree,
            socket,
            client,
        }
    }

    async fn watching(name: &str) -> WorktreeScene {
        let scene = WorktreeScene::new(name).await;
        scene.watch().await;
        scene
    }

    /// Returns once the daemon has the order, as it answers in turn.
    async fn watch(&self) {
        self.client.watch_git(order_watching(&[&self.folder]));
        self.client.folder_kind(self.folder.clone()).await.unwrap();
    }

    async fn report(&self, state: ReportedState) {
        report(self.socket.path(), report_in(&self.folder, state)).await;
    }

    async fn next_state(&mut self, what: &str) -> Option<SessionState> {
        let (worktree, state) = next_change(&mut self.events, what).await;
        assert_eq!(worktree, self.folder);
        state
    }
}

#[tokio::test]
async fn a_report_naming_only_a_directory_marks_the_watched_worktree_holding_it() {
    let mut scene = WorktreeScene::watching("worktree").await;
    let nested = scene.folder.join("src");
    std::fs::create_dir_all(&nested).unwrap();

    let waiting = report_in(&nested, ReportedState::Attention);
    report(scene.socket.path(), waiting).await;

    let state = scene.next_state("marked waiting").await;
    assert_eq!(state, Some(SessionState::Waiting));
    let news = timeout(PATIENCE, scene.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        news,
        WorktreeStateEvent::News { worktree, news } if worktree == scene.folder && news.state == SessionState::Waiting
    ));
}

#[tokio::test]
async fn looking_at_a_worktree_clears_its_done_and_keeps_none_landing_while_it_is_seen() {
    let mut scene = WorktreeScene::watching("worktree-seen").await;

    scene.report(ReportedState::Running).await;
    let state = scene.next_state("marked working").await;
    assert_eq!(state, Some(SessionState::Running));
    scene.report(ReportedState::Done).await;
    let state = scene.next_state("marked done").await;
    assert_eq!(state, Some(SessionState::Done));

    let seen = Some(scene.folder.clone());
    scene.client.set_seen_worktree(seen).await.unwrap();
    assert_eq!(scene.next_state("cleared as it was seen").await, None);

    scene.report(ReportedState::Running).await;
    let state = scene.next_state("marked working again").await;
    assert_eq!(state, Some(SessionState::Running));
    scene.report(ReportedState::Done).await;
    assert_eq!(scene.next_state("cleared as it was done").await, None);
}

#[tokio::test]
async fn a_worktree_said_to_be_seen_before_the_watch_order_keeps_no_done() {
    let mut scene = WorktreeScene::new("worktree-seen-first").await;
    let seen = Some(scene.folder.clone());
    scene.client.set_seen_worktree(seen).await.unwrap();
    scene.watch().await;

    scene.report(ReportedState::Running).await;
    scene.report(ReportedState::Done).await;

    let state = scene.next_state("marked working").await;
    assert_eq!(state, Some(SessionState::Running));
    assert_eq!(scene.next_state("cleared as it was done").await, None);
}

#[tokio::test]
async fn whoever_takes_the_worktree_events_over_hears_the_states_that_already_stand() {
    let mut scene = WorktreeScene::watching("worktree-late").await;
    scene.report(ReportedState::Attention).await;
    scene.next_state("marked waiting").await;

    scene.events = scene.client.worktree_state_events();

    let state = scene.next_state("heard by the later taker").await;
    assert_eq!(state, Some(SessionState::Waiting));
}

#[tokio::test]
async fn a_watch_order_that_drops_a_worktree_clears_its_state() {
    let mut scene = WorktreeScene::watching("worktree-narrowed").await;
    scene.report(ReportedState::Attention).await;
    scene.next_state("marked waiting").await;

    scene.client.watch_git(order_watching(&[]));

    assert_eq!(scene.next_state("cleared").await, None);
}

#[tokio::test]
async fn a_report_sent_before_the_first_watch_order_marks_the_worktree_once_watched() {
    let mut scene = WorktreeScene::new("worktree-early").await;
    scene.report(ReportedState::Attention).await;

    scene.watch().await;

    let state = scene.next_state("marked once watched").await;
    assert_eq!(state, Some(SessionState::Waiting));
}

#[tokio::test]
async fn clearing_a_worktrees_own_dot_takes_its_state_and_tells_the_app() {
    let mut scene = WorktreeScene::watching("worktree-cleared").await;
    scene.report(ReportedState::Attention).await;
    scene.next_state("marked waiting").await;

    let folder = scene.folder.clone();
    scene.client.clear_worktree_state(folder).await.unwrap();

    assert_eq!(scene.next_state("cleared").await, None);
}
