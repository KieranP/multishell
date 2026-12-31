use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use multishell_daemon::GitStateEvent;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::*;
use crate::git_state::{hear_events_for_test, status_of};
use crate::worktrees::{Stage, begin_stage_for_test, dismiss_stage_for_test};

const WORKTREES: usize = 150;

fn added_worktree(number: usize) -> WorktreeId {
    WorktreeId::new(format!("/repos/feature-{number}"))
}

/// A window whose app hears the git state events the test sends.
struct Hearing {
    _folder: TempDir,
    cx: TestAppContext,
    window: WindowHandle<Workspace>,
    sender: UnboundedSender<GitStateEvent>,
}

impl Hearing {
    fn over((folder, store): (TempDir, WorkspaceStore)) -> Hearing {
        let (cx, window) = window_over(store);
        let (sender, events) = unbounded_channel();
        cx.update(|cx| hear_events_for_test(events, cx));
        Hearing {
            _folder: folder,
            cx,
            window,
            sender,
        }
    }

    fn send_status(&self, worktree: impl AsRef<Path>) {
        let status = GitStateEvent::Status {
            worktree: worktree.as_ref().to_owned(),
            status: status_with_insertions(1),
        };
        self.sender.send(status).unwrap();
    }
}

#[test]
fn the_statuses_of_150_worktrees_added_at_once_build_the_board_a_few_times() {
    let (folder, mut store) = store_with_one_project();
    let added = (0..WORKTREES).map(|number| {
        let repository = ProjectId::new(REPOSITORY);
        Worktree::new(&added_worktree(number), repository, "a".to_owned())
    });
    let listed = listed(false).into_iter().chain(added).collect();
    store.replace_worktrees(listed, &ProjectId::new(REPOSITORY), &BTreeSet::new());
    let mut hearing = Hearing::over((folder, store));
    let board = hearing
        .window
        .update(&mut hearing.cx, |workspace, _, _| workspace.board.clone())
        .unwrap();
    let cx = &hearing.cx;
    cx.run_until_parked();
    let builds = Rc::new(Cell::new(0));
    let counted = builds.clone();
    let _counting = cx.update(|cx| cx.observe(&board, move |_, _| counted.set(counted.get() + 1)));

    hearing.send_status(added_worktree(0));
    cx.run_until_parked();
    let is_first_shown_at_once = cx.read(|cx| status_of(&added_worktree(0), cx).is_some());
    for number in 1..WORKTREES {
        hearing.send_status(added_worktree(number));
        cx.executor().advance_clock(Duration::from_millis(5));
        cx.run_until_parked();
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    assert!(is_first_shown_at_once);
    let read = |cx: &App| {
        let read = |number: &usize| status_of(&added_worktree(*number), cx).is_some();
        (0..WORKTREES).filter(read).count()
    };
    assert_eq!(cx.read(read), WORKTREES);
    assert!(builds.get() <= 10, "{}", builds.get());
}

#[test]
fn another_event_after_a_status_is_taken_at_once_with_the_statuses_before_it() {
    let hearing = Hearing::over(store_with_one_project());
    let cx = &hearing.cx;
    let project = ProjectId::new(REPOSITORY);

    hearing.send_status(REPOSITORY);
    cx.run_until_parked();
    hearing.send_status(FEATURE);
    hearing
        .sender
        .send(GitStateEvent::Branches {
            project: project.to_path_buf(),
            default_branch: Some(git_state::default_branch_for_test("origin/main")),
            detected_default_branch: None,
            last_commits: Default::default(),
            tips: Default::default(),
        })
        .unwrap();
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(FEATURE), cx).is_some());
        assert!(git_state::default_branch_of(&project, cx).is_some());
    });
}

#[test]
fn a_status_of_a_worktree_that_goes_while_it_is_held_back_is_dropped() {
    let hearing = Hearing::over(store_with_one_project());
    let cx = &hearing.cx;
    hearing.send_status(REPOSITORY);
    hearing.send_status(FEATURE);
    cx.run_until_parked();

    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new())
        });
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(REPOSITORY), cx).is_some());
        assert!(status_of(&WorktreeId::new(FEATURE), cx).is_none());
    });
}

#[test]
fn a_status_read_amid_a_writing_is_dropped_though_the_writing_ends_while_it_is_held() {
    let hearing = Hearing::over(store_with_one_project());
    let cx = &hearing.cx;
    let feature = WorktreeId::new(FEATURE);
    cx.update(|cx| {
        begin_stage_for_test(
            &feature,
            &ProjectId::new(REPOSITORY),
            Stage::PreDeleteHook,
            cx,
        );
    });
    hearing.send_status(REPOSITORY);
    hearing.send_status(FEATURE);
    cx.run_until_parked();

    cx.update(|cx| dismiss_stage_for_test(&feature, cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(REPOSITORY), cx).is_some());
        assert!(status_of(&feature, cx).is_none());
    });
}
