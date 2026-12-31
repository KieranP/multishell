//! What the daemons' watches report, kept as it is heard. See
//! docs/design/worktrees/watching-and-status-reads.md.
use std::time::Duration;

use gpui::{App, AsyncApp};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::GitStateEvent;
use multishell_git::WorktreeStatus;
use tokio::sync::mpsc::UnboundedReceiver;

use super::{FileMarksRead, GitState, KeptBranchScan, file_marks_of, status_of};
use crate::workspace_state::is_worktree_listed;
use crate::worktrees::{self, is_being_written};
use crate::{files, projects, services, shared_settings};

/// A project's statuses land one read at a time, and each draws the whole window.
const STATUS_GATHERING: Duration = Duration::from_millis(100);

pub(super) fn hear(mut events: UnboundedReceiver<GitStateEvent>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            let mut arrived = vec![event];
            while !arrived.is_empty() {
                let may_be_one_of_many = arrived.iter().any(|it| status_worktree(it).is_some());
                cx.update(|cx| {
                    for event in arrived {
                        // Its worktree may have gone from the list while it was held.
                        if status_worktree(&event).is_none_or(|it| is_worktree_listed(&it, cx)) {
                            take_event(event, cx);
                        }
                    }
                });
                arrived = match may_be_one_of_many {
                    true => gathered(&mut events, cx).await,
                    false => Vec::new(),
                };
            }
        }
    })
    .detach();
}

/// The statuses that come within a moment, for one redraw, and with them the
/// first event of another kind, which waits for no more.
async fn gathered(
    events: &mut UnboundedReceiver<GitStateEvent>,
    cx: &mut AsyncApp,
) -> Vec<GitStateEvent> {
    let mut gathered = Vec::new();
    let mut moment = cx.background_executor().timer(STATUS_GATHERING);
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            () = &mut moment => None,
        };
        let Some(event) = event else {
            return gathered;
        };
        let status_worktree = status_worktree(&event);
        let ends_the_wait = status_worktree.is_none();
        // Asked as it comes too: a writing that ends within the moment would let it through.
        let is_amid_a_writing =
            status_worktree.is_some_and(|it| cx.update(|cx| is_being_written(&it, cx)));
        if !is_amid_a_writing {
            gathered.push(event);
        }
        if ends_the_wait {
            return gathered;
        }
    }
}

/// The worktree a status is of; `None` for any other event.
fn status_worktree(event: &GitStateEvent) -> Option<WorktreeId> {
    match event {
        GitStateEvent::Status { worktree, .. } => Some(WorktreeId::new(worktree)),
        _ => None,
    }
}

pub(super) fn take_event(event: GitStateEvent, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    match event {
        GitStateEvent::Status { worktree, status } => {
            let worktree = WorktreeId::new(&worktree);
            // Read before the writing began or amid it; the order that follows
            // its end asks again.
            if is_being_written(&worktree, cx) || !keep_status(worktree, status, cx) {
                return;
            }
        }
        GitStateEvent::Branches {
            project,
            default_branch,
            detected_default_branch,
            last_commits,
            tips,
        } => {
            let branches = &mut cx.global_mut::<GitState>().branches;
            branches.entry(ProjectId::new(&project)).or_default().scan = Some(KeptBranchScan {
                default_branch,
                detected_default_branch,
                last_commits,
                tips,
            });
        }
        GitStateEvent::Merges { project, verdicts } => {
            let branches = &mut cx.global_mut::<GitState>().branches;
            branches.entry(ProjectId::new(&project)).or_default().merges = verdicts;
        }
        GitStateEvent::ProjectPresence {
            project,
            is_missing,
        } => {
            let project = ProjectId::new(&project);
            let came_back = projects::set_missing(&project, is_missing, cx);
            if came_back {
                worktrees::refresh_project(project, cx).detach();
            }
        }
        GitStateEvent::SharedSettings { project, reading } => {
            shared_settings::hear_reading(ProjectId::new(&project), reading, cx);
        }
        // The services say what it changed, once they have read.
        GitStateEvent::ServiceBranches {
            project,
            branches,
            follows_fetch,
        } => {
            if let Some(services) = services::connection(cx) {
                services.scanned(project, branches, follows_fetch);
            }
            return;
        }
        GitStateEvent::WorktreesChanged { project } => {
            worktrees::refresh_project(ProjectId::new(&project), cx).detach();
        }
        // File tabs redraw themselves; the rest of the window has nothing new.
        GitStateEvent::FilesChanged { worktree, paths } => {
            let worktree = WorktreeId::new(&worktree);
            files::hear_files_changed(files::FilesChanged::new(worktree, paths), cx);
            return;
        }
    }
    cx.refresh_windows();
}

/// Whether the status moved, its marks aside, so the window draws it again.
pub(super) fn keep_status(worktree: WorktreeId, mut status: WorktreeStatus, cx: &mut App) -> bool {
    let marks = std::mem::take(&mut status.marks);
    if file_marks_of(&worktree, cx) != Some(marks) {
        let read = cx.default_global::<FileMarksRead>();
        read.0.insert(worktree.clone(), marks);
    }
    let is_moved = status_of(&worktree, cx) != Some(&status);
    if is_moved {
        let state = cx.global_mut::<GitState>();
        state.statuses.insert(worktree, status);
    }
    is_moved
}
