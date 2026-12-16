//! Remove Worktree… from a row: what git says of the worktree, whether to
//! ask, and the question in Swift's words; see
//! Docs/design/worktrees/creating-and-removing.md.

use std::borrow::Cow;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use gpui::{App, AsyncApp, PromptButton, PromptLevel, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::worktrees::RemovalFacts;
use multishell_daemon::{BranchDeletion, MergeState};

use super::display_name;
use super::removal::{RemovalFailure, RemovalNotice, RemovalOrder, branch_notice, remove_worktree};
use crate::alert_words::AlertWords;
use crate::git_state::{self, is_certainly_merged, removal_note};
use crate::hosts::Hosts;
use crate::presentations::PresentationKind;
use crate::prompts::{Prompt, raise};
use crate::questions::{Confirmation, choose};
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// `git status` has no timeout, and on a dead mount the dialog never came up.
const FACTS_WAIT: Duration = Duration::from_secs(3);

/// What the decision reads of the worktree, the settings and git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalContext {
    pub(crate) name: String,
    /// `None` when detached.
    pub(crate) branch: Option<String>,
    /// By the project's setting, else main or master; git's own is in `facts`.
    pub(crate) is_trunk: bool,
    pub(crate) confirms: bool,
    pub(crate) always_deletes_branch: bool,
    pub(crate) moves_to_trash: bool,
    pub(crate) live_terminals: usize,
    /// `None` where git did not answer in time.
    pub(crate) facts: Option<RemovalFacts>,
    /// `None` until the watch has a verdict, or where the badge never applies.
    pub(crate) merge: Option<MergeState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RemovalDecision {
    Remove { deletes_branch: bool },
    Ask(RemovalQuestion),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalQuestion {
    pub(crate) title: String,
    pub(crate) message: String,
    /// Remove Worktree and Remove Worktree and Branch both, the branch
    /// being the one part the sidebar cannot undo.
    pub(crate) offers_both: bool,
    /// Removing the branch too comes first, for a merge proven rather than
    /// inferred.
    pub(crate) leads_with_branch: bool,
    pub(crate) deletes_branch: bool,
}

pub(crate) fn decide(context: &RemovalContext) -> RemovalDecision {
    let detected_default = context
        .facts
        .as_ref()
        .and_then(|facts| facts.default_branch.as_deref());
    let is_default = context.is_trunk || context.branch.as_deref() == detected_default;
    let has_branch = context.branch.is_some() && !is_default;
    let deletes_branch = has_branch && context.always_deletes_branch;
    let offers_both = has_branch && !context.always_deletes_branch;
    let commits = commits_on_no_branch(context);
    if !context.confirms && !offers_both && commits == Some(0) {
        return RemovalDecision::Remove { deletes_branch };
    }
    let mut notes = vec![if context.moves_to_trash {
        t!("worktree-removal-moves", name = context.name.clone())
    } else {
        t!("worktree-removal-deletes", name = context.name.clone())
    }];
    if let Some(branch) = &context.branch {
        let branch = branch.clone();
        notes.push(match (offers_both, deletes_branch) {
            (true, _) => t!("worktree-removal-branch-asked", branch = branch),
            (false, true) => t!("worktree-removal-branch-deleted", branch = branch),
            (false, false) => t!("worktree-removal-branch-kept", branch = branch),
        });
    }
    let merge = context.merge.as_ref();
    if let Some(note) = context
        .branch
        .as_deref()
        .and_then(|branch| removal_note(merge, branch))
    {
        notes.push(note);
    }
    if let Some(warning) = warning(context, commits) {
        notes.push(warning);
    }
    RemovalDecision::Ask(RemovalQuestion {
        title: t!("worktree-removal-title", name = context.name.clone()),
        message: notes.join("\n\n"),
        offers_both,
        leads_with_branch: offers_both && is_certainly_merged(merge),
        deletes_branch,
    })
}

/// Where the settings have answered everything and git could only be slow:
/// whether the branch goes too. The default branch has to be known, as it is
/// never deleted.
fn decided_without_git(context: &RemovalContext, knows_default_branch: bool) -> Option<bool> {
    match decide(context) {
        RemovalDecision::Remove { deletes_branch } if knows_default_branch => Some(deletes_branch),
        RemovalDecision::Remove { .. } | RemovalDecision::Ask(_) => None,
    }
}

/// `Some(0)` on a branch, where none can be lost.
fn commits_on_no_branch(context: &RemovalContext) -> Option<usize> {
    if context.branch.is_some() {
        return Some(0);
    }
    context.facts.as_ref()?.commits_on_no_branch
}

fn warning(context: &RemovalContext, commits: Option<usize>) -> Option<String> {
    let mut notes = Vec::new();
    match commits {
        Some(0) => {}
        None => notes.push(t!("removal-commits-on-no-branch-unread")),
        Some(count) => notes.push(t!("removal-commits-on-no-branch", count = count)),
    }
    match context.facts.as_ref().and_then(|facts| facts.changed_files) {
        None if context.moves_to_trash => notes.push(t!("removal-changes-unread")),
        None => notes.push(t!("removal-changes-unread-deleted")),
        Some(0) => {}
        Some(count) if context.moves_to_trash => {
            notes.push(t!("removal-changed-files", count = count));
        }
        Some(count) => notes.push(t!("removal-changed-files-deleted", count = count)),
    }
    if context.live_terminals > 0 {
        notes.push(t!(
            "removal-terminals-closed",
            count = context.live_terminals
        ));
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

/// Reads the worktree and asks, unless the settings leave nothing to ask, then
/// removes it, saying in an alert what went wrong.
pub(crate) fn ask_to_remove(
    worktree: WorktreeId,
    live_terminals: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let found = saved_workspace(cx).and_then(|workspace| {
        let listed = workspace.worktree(&worktree)?;
        let context = RemovalContext {
            name: display_name(workspace, listed),
            branch: listed.branch.clone(),
            is_trunk: super::is_on_trunk(listed, cx),
            confirms: workspace.confirms_worktree_removal,
            always_deletes_branch: workspace.deletes_branch_with_worktree,
            moves_to_trash: workspace.trashes_removed_worktrees,
            live_terminals,
            facts: None,
            merge: git_state::merge_state_of(listed, cx).map(Cow::into_owned),
        };
        let knows_default_branch = git_state::trunk_of(&listed.project_id, cx).is_some();
        let decided = decided_without_git(&context, knows_default_branch);
        Some((
            context,
            decided,
            listed.is_detached(),
            listed.project_id.clone(),
        ))
    });
    let Some((context, decided, is_detached, project)) = found else {
        return;
    };
    let Some(client) = Hosts::of_project(&project, cx) else {
        return;
    };
    let folder = worktree.clone();
    window
        .spawn(cx, async move |cx| {
            let settled = match decided {
                Some(deletes_branch) => Some(deletes_branch),
                None => {
                    let reading = client.removal_facts(folder, is_detached);
                    let facts = within(FACTS_WAIT, reading, cx).await.and_then(Result::ok);
                    match decide(&RemovalContext { facts, ..context }) {
                        RemovalDecision::Remove { deletes_branch } => Some(deletes_branch),
                        RemovalDecision::Ask(question) => ask(&worktree, &question, cx).await,
                    }
                }
            };
            let Some(deletes_branch) = settled else {
                return;
            };
            let order = RemovalOrder {
                worktree,
                deletes_branch: deletes_branch.then_some(BranchDeletion::Merged),
                force: true,
            };
            let Ok(removing) = cx.update(|_, cx| remove_worktree(order, cx)) else {
                return;
            };
            match removing.await {
                Ok(notices) => {
                    for notice in notices {
                        tell(notice, cx).await;
                    }
                }
                Err(failure) => tell_failure(failure, cx).await,
            }
        })
        .detach();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RemovalButton {
    Remove,
    RemoveWithBranch,
}

/// Left to right; removing the branch too leads for a proven merge.
fn removal_buttons(question: &RemovalQuestion) -> Vec<RemovalButton> {
    let mut buttons = vec![RemovalButton::Remove];
    if question.offers_both {
        buttons.push(RemovalButton::RemoveWithBranch);
    }
    if question.leads_with_branch {
        buttons.reverse();
    }
    buttons
}

/// `Some(whether the branch goes too)`, or `None` for Cancel.
async fn ask(
    worktree: &WorktreeId,
    question: &RemovalQuestion,
    cx: &mut gpui::AsyncWindowContext,
) -> Option<bool> {
    let buttons = removal_buttons(question);
    let labels = buttons
        .iter()
        .map(|button| match button {
            RemovalButton::Remove => PromptButton::new(t!("worktree-removal-remove")),
            RemovalButton::RemoveWithBranch => {
                PromptButton::new(t!("worktree-removal-remove-with-branch"))
            }
        })
        .collect();
    let removal = Confirmation::RemoveWorktree(worktree.clone());
    let answer = cx
        .update(|window, cx| {
            let (title, message) = (&question.title, &question.message);
            choose(removal, title, message, labels, window, cx)
        })
        .ok()?
        .await?;
    Some(match buttons.get(answer)? {
        RemovalButton::Remove => question.deletes_branch,
        RemovalButton::RemoveWithBranch => true,
    })
}

/// Force Deletion leads, so it takes Return, beside a Cancel on Escape.
fn notice_buttons(notice: &RemovalNotice) -> Vec<PromptButton> {
    match notice.force_deletion {
        Some(_) => vec![
            PromptButton::new(t!("removal-force-deletion")),
            PromptButton::cancel(t!("action-cancel")),
        ],
        None => vec![PromptButton::Ok(t!("action-ok").into())],
    }
}

async fn tell(notice: RemovalNotice, cx: &mut gpui::AsyncWindowContext) {
    let mut next = Some(notice);
    while let Some(notice) = next.take() {
        let buttons = notice_buttons(&notice);
        let alert = Prompt {
            kind: PresentationKind::Alert,
            level: PromptLevel::Critical,
            words: AlertWords {
                title: notice.title,
                message: notice.message,
            },
            buttons,
            is_destructive: notice.force_deletion.is_some(),
        };
        let Ok((_, answer)) = cx.update(|window, cx| raise(alert, window, cx)) else {
            return;
        };
        let chosen = answer.await;
        let Some(removal) = notice.force_deletion.filter(|_| chosen == Some(0)) else {
            return;
        };
        let Ok(Some(client)) = cx.update(|_, cx| Hosts::of_project(&removal.project, cx)) else {
            return;
        };
        let outcome = client.remove_branch(removal.clone()).await;
        next = branch_notice(removal, outcome.map_err(|error| error.to_string()));
    }
}

/// A veto or a git refusal stays on the worktree's pane until Dismiss, so
/// only what has no pane to show it gets an alert.
async fn tell_failure(failure: RemovalFailure, cx: &mut gpui::AsyncWindowContext) {
    let (title, message) = match failure {
        RemovalFailure::NotReady => (t!("error-worktree-not-removed"), t!("error-worktree-busy")),
        _ => return,
    };
    let notice = RemovalNotice {
        title,
        message,
        force_deletion: None,
    };
    tell(notice, cx).await;
}

/// `None` where `future` takes longer than `limit`.
async fn within<T>(limit: Duration, future: impl Future<Output = T>, cx: &AsyncApp) -> Option<T> {
    let mut timer = pin!(cx.background_executor().timer(limit));
    let mut future = pin!(future);
    poll_fn(|context| {
        if let Poll::Ready(value) = future.as_mut().poll(context) {
            return Poll::Ready(Some(value));
        }
        timer.as_mut().poll(context).map(|_| None)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(branch: Option<&str>) -> RemovalContext {
        RemovalContext {
            name: "feat".to_owned(),
            branch: branch.map(str::to_owned),
            is_trunk: false,
            confirms: false,
            always_deletes_branch: false,
            moves_to_trash: true,
            live_terminals: 0,
            facts: Some(RemovalFacts {
                changed_files: Some(0),
                commits_on_no_branch: Some(0),
                default_branch: Some("main".to_owned()),
            }),
            merge: None,
        }
    }

    #[test]
    fn a_branch_the_settings_do_not_always_delete_is_asked_about_with_both_buttons() {
        let RemovalDecision::Ask(question) = decide(&context(Some("feat"))) else {
            panic!("asked nothing");
        };
        assert!(question.offers_both);
        assert_eq!(question.title, "Remove worktree feat?");
        assert_eq!(
            question.message,
            "Moves feat to the Trash and removes it from git.\n\n\
             The branch feat is kept unless you remove it too."
        );
    }

    #[test]
    fn a_branch_proven_merged_leads_with_removing_it_and_says_where_it_landed() {
        let merged = RemovalContext {
            merge: Some(MergeState::Merged {
                evidence: multishell_daemon::MergeEvidence::Ancestor,
                into: "origin/main".to_owned(),
            }),
            ..context(Some("feat"))
        };
        let RemovalDecision::Ask(question) = decide(&merged) else {
            panic!("asked nothing");
        };
        assert!(question.leads_with_branch);
        assert!(
            question
                .message
                .ends_with("feat is merged into origin/main.")
        );
    }

    #[test]
    fn a_merged_pull_request_leads_with_removing_the_branch_and_still_warns_of_changed_files() {
        let merged = RemovalContext {
            merge: Some(MergeState::Merged {
                evidence: multishell_daemon::MergeEvidence::PullRequest { number: 9 },
                into: "origin/main".to_owned(),
            }),
            facts: Some(RemovalFacts {
                changed_files: Some(2),
                ..context(Some("feat")).facts.unwrap()
            }),
            ..context(Some("feat"))
        };
        let RemovalDecision::Ask(question) = decide(&merged) else {
            panic!("asked nothing");
        };
        assert!(question.leads_with_branch);
        assert!(question.message.ends_with(
            "feat is merged into origin/main.\n\n\
             It has 2 changed files, kept in the Trash with the directory."
        ));
    }

    #[test]
    fn a_branch_only_likely_squash_merged_keeps_removing_the_worktree_alone_first() {
        let squashed = RemovalContext {
            merge: Some(MergeState::Merged {
                evidence: multishell_daemon::MergeEvidence::UpstreamGone,
                into: "origin/main".to_owned(),
            }),
            ..context(Some("feat"))
        };
        let RemovalDecision::Ask(question) = decide(&squashed) else {
            panic!("asked nothing");
        };
        assert_eq!(
            removal_buttons(&question),
            [RemovalButton::Remove, RemovalButton::RemoveWithBranch]
        );
        assert!(question.message.contains("likely squash-merged"));
    }

    #[test]
    fn with_confirmation_off_and_the_branch_always_deleted_nothing_is_asked() {
        let always = RemovalContext {
            always_deletes_branch: true,
            ..context(Some("feat"))
        };
        assert_eq!(
            decide(&always),
            RemovalDecision::Remove {
                deletes_branch: true
            }
        );
        let trunk = RemovalContext {
            is_trunk: true,
            ..context(Some("main"))
        };
        assert_eq!(
            decide(&trunk),
            RemovalDecision::Remove {
                deletes_branch: false
            }
        );
    }

    #[test]
    fn a_removal_the_settings_have_answered_waits_for_git_only_to_spare_the_default_branch() {
        let unread = |branch| RemovalContext {
            always_deletes_branch: true,
            facts: None,
            ..context(branch)
        };
        let feat = unread(Some("feat"));
        assert_eq!(decided_without_git(&feat, true), Some(true));
        assert_eq!(decided_without_git(&feat, false), None);

        let trunk = RemovalContext {
            is_trunk: true,
            ..unread(Some("main"))
        };
        assert_eq!(decided_without_git(&trunk, true), Some(false));
        assert_eq!(decided_without_git(&unread(None), true), None);
        let confirmed = RemovalContext {
            confirms: true,
            ..feat
        };
        assert_eq!(decided_without_git(&confirmed, true), None);
    }

    #[test]
    fn force_deletion_takes_return_beside_a_cancel_and_any_other_notice_has_ok_alone() {
        let removal = multishell_daemon::worktrees::BranchRemoval {
            project: "/repos/widgets".into(),
            branch: "feat".to_owned(),
            deletion: BranchDeletion::Forced,
            force_only_at_tip: None,
        };
        let mut notice = RemovalNotice {
            title: String::new(),
            message: String::new(),
            force_deletion: Some(removal),
        };
        let buttons = |notice: &RemovalNotice| -> Vec<(String, bool)> {
            notice_buttons(notice)
                .iter()
                .map(|it| (it.label().to_string(), it.is_cancel()))
                .collect()
        };

        assert_eq!(
            buttons(&notice),
            [
                ("Force Deletion".to_owned(), false),
                ("Cancel".to_owned(), true)
            ]
        );
        notice.force_deletion = None;
        assert_eq!(buttons(&notice), [("OK".to_owned(), false)]);
    }

    #[test]
    fn the_branch_git_names_as_the_default_is_never_offered_for_deletion() {
        let mut develop = context(Some("develop"));
        develop.facts = Some(RemovalFacts {
            default_branch: Some("develop".to_owned()),
            ..RemovalFacts::default()
        });
        develop.always_deletes_branch = true;

        let deletes_branch = match decide(&develop) {
            RemovalDecision::Remove { deletes_branch } => deletes_branch,
            RemovalDecision::Ask(question) => question.offers_both || question.deletes_branch,
        };

        assert!(!deletes_branch);
    }

    #[test]
    fn a_detached_worktrees_commits_on_no_branch_are_asked_about_even_with_confirmation_off() {
        let mut detached = context(None);
        detached.facts = Some(RemovalFacts {
            changed_files: Some(2),
            commits_on_no_branch: Some(1),
            default_branch: Some("main".to_owned()),
        });
        detached.live_terminals = 3;
        let RemovalDecision::Ask(question) = decide(&detached) else {
            panic!("asked nothing");
        };
        assert!(!question.offers_both);
        assert_eq!(
            question.message,
            "Moves feat to the Trash and removes it from git.\n\n\
             It is on no branch and holds 1 commit no branch has, which is lost with it. \
             It has 2 changed files, kept in the Trash with the directory. \
             3 open terminals will be closed."
        );
    }

    #[test]
    fn facts_git_did_not_give_in_time_are_said_to_be_unread() {
        let unread = RemovalContext {
            confirms: true,
            moves_to_trash: false,
            facts: None,
            ..context(Some("feat"))
        };
        let RemovalDecision::Ask(question) = decide(&unread) else {
            panic!("asked nothing");
        };
        assert!(question.message.ends_with(
            "Its changes could not be read in time; any it has are deleted with the directory."
        ));
    }
}
