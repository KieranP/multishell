//! Whether a worktree's folder is there, asked of its host before the worktree
//! is shown or a shell starts in it. See Docs/design/worktrees/sidebar.md.

use std::collections::HashSet;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Global};
use multishell_core::model::worktree::{Worktree, WorktreeId};

use super::stage_of;
use crate::alert_words::AlertWords;
use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::saved_workspace;

const ANSWER_LIMIT: Duration = Duration::from_secs(1);

/// Answers whether the folder exists, as late as a dead mount lets it.
type FolderAnswer = Pin<Box<dyn Future<Output = bool>>>;
type AskHost = Rc<dyn Fn(&Worktree, &App) -> Option<FolderAnswer>>;

struct FolderChecks {
    ask_host: AskHost,
    /// Asked past the limit and still not answered, so not asked again.
    unanswered: HashSet<WorktreeId>,
}

impl Global for FolderChecks {}

impl Default for FolderChecks {
    fn default() -> FolderChecks {
        FolderChecks {
            ask_host: Rc::new(ask_host),
            unanswered: HashSet::new(),
        }
    }
}

/// `None` where the host is away, which its panes and project row say. One
/// that goes away before it answers has found nothing missing.
fn ask_host(worktree: &Worktree, cx: &App) -> Option<FolderAnswer> {
    let client = Hosts::of_project(&worktree.project_id, cx)?;
    let folder = worktree.folder().to_path_buf();
    Some(Box::pin(async move {
        client.has_folder(folder).await.unwrap_or(true)
    }))
}

/// `false` with an alert raised where the folder is refused.
pub(crate) fn require_folder(id: &Path, cx: &mut App) -> bool {
    let refusal = folder_refusal(id, cx);
    if let Some(words) = &refusal {
        alert_in_main_window(&words.title, &words.message, cx);
    }
    refusal.is_none()
}

/// Holds the window until the host answers, a second at most: why, where the
/// folder is missing or that second runs out.
pub(crate) fn folder_refusal(id: &Path, cx: &mut App) -> Option<AlertWords> {
    // A stage's pane needs no folder, and a removal's failure is read there.
    if stage_of(id, cx).is_some() {
        return None;
    }
    let worktree = saved_workspace(cx)?.worktree(id)?.clone();
    let checks = cx.default_global::<FolderChecks>();
    let answer = if checks.unanswered.contains(id) {
        None
    } else {
        let ask_host = checks.ask_host.clone();
        wait_for(id, ask_host(&worktree, cx)?, cx)
    };
    let path = worktree.folder().display().to_string();
    let (title, message) = match answer {
        Some(true) => return None,
        Some(false) => (
            t!("error-worktree-missing-title"),
            t!("error-worktree-missing-message", path = path),
        ),
        None => (
            t!("error-worktree-unanswered-title"),
            t!("error-worktree-unanswered-message", path = path),
        ),
    };
    Some(AlertWords { title, message })
}

fn wait_for(id: &Path, answer: FolderAnswer, cx: &mut App) -> Option<bool> {
    match cx
        .foreground_executor()
        .block_with_timeout(ANSWER_LIMIT, answer)
    {
        Ok(is_present) => Some(is_present),
        Err(late_answer) => {
            let id = id.to_path_buf();
            let checks = cx.default_global::<FolderChecks>();
            checks.unanswered.insert(id.clone());
            cx.spawn(async move |cx| {
                late_answer.await;
                cx.update(|cx| cx.default_global::<FolderChecks>().unanswered.remove(&id));
            })
            .detach();
            None
        }
    }
}

#[cfg(test)]
pub(crate) fn answer_folder_checks_for_test(
    answer: impl Fn(&Worktree) -> FolderAnswer + 'static,
    cx: &mut App,
) {
    cx.set_global(FolderChecks {
        ask_host: Rc::new(move |worktree, _| Some(answer(worktree))),
        unanswered: HashSet::new(),
    });
}

#[cfg(test)]
pub(crate) fn lose_folder_for_test(folder: &'static str, cx: &mut App) {
    answer_folder_checks_for_test(
        move |worktree| {
            let is_present = worktree.folder() != Path::new(folder);
            Box::pin(async move { is_present })
        },
        cx,
    );
}
