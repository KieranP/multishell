//! Remove Worktree… from a row: what git says of the worktree, whether to ask, and the
//! question's words; see docs/design/worktrees/removing.md.

use std::borrow::Cow;

use gpui::{App, AsyncApp, AsyncWindowContext, Entity, PromptButton, PromptLevel, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::worktrees::RemovalFacts;
use multishell_git::{BranchDeletion, MergeState};

use super::display_name;
use super::removal::{
    RemovalFailure, RemovalNotice, RemovalOrder, branch_notice, can_remove, remove_worktree,
};
use super::removal_requests::{begin_read, end_read, facts_in_time};
use crate::alert_words::AlertWords;
use crate::alerts::show_alert;
use crate::ask_failure::client_or_alert;
use crate::git_state::{self, is_certainly_merged, removal_note};
use crate::hosts::Hosts;
use crate::presentations::PresentationKind;
use crate::prompts::{Prompt, raise};
use crate::questions::{Confirmation, choose, is_question_standing};
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace_state::saved_workspace;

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

/// Where the settings have answered everything and git could only be slow: whether the branch goes
/// too. The default branch has to be known, as it is never deleted.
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
    panes: Entity<OpenPanes>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(context) = removal_context(&worktree, &panes, cx) else {
        return;
    };
    let Some(project) = saved_workspace(cx).and_then(|it| it.project_of(&worktree)) else {
        return;
    };
    let (project, host) = (project.id().clone(), project.host.clone());
    let client = match client_or_alert(host.as_deref(), cx) {
        Ok(client) => client,
        Err(words) => return drop(show_alert(&words, window, cx)),
    };
    let knows_default_branch = git_state::trunk_of(&project, cx).is_some();
    let decided = decided_without_git(&context, knows_default_branch);
    if decided.is_none() && !begin_read(&worktree, cx) {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            let settled = match decided {
                Some(deletes_branch) => Some((context, deletes_branch)),
                None => {
                    let (folder, is_detached) = (worktree.clone(), context.branch.is_none());
                    let read = async move {
                        client
                            .removal_facts(folder.to_path_buf(), is_detached)
                            .await
                            .ok()
                    };
                    let facts = facts_in_time(&worktree, read, cx).await;
                    settle_once_read(&worktree, &panes, facts, cx).await
                }
            };
            let Some((context, deletes_branch)) = settled else {
                return;
            };
            let order = RemovalOrder {
                worktree,
                branch: context.branch,
                deletes_branch: deletes_branch.then_some(BranchDeletion::Merged),
                moves_to_trash: context.moves_to_trash,
            };
            if let Some(host) = &host {
                AsyncApp::update(cx, |cx| Hosts::begin_work_on(host, cx));
            }
            remove_and_tell(order, host.as_deref(), cx).await;
            if let Some(host) = &host {
                AsyncApp::update(cx, |cx| Hosts::end_work_on(host, cx));
            }
        })
        .detach();
}

async fn remove_and_tell(order: RemovalOrder, host: Option<&str>, cx: &mut AsyncWindowContext) {
    let Ok(removing) = cx.update(|_, cx| remove_worktree(order, cx)) else {
        return;
    };
    match removing.await {
        Ok(notices) => {
            for notice in notices {
                tell(notice, host, cx).await;
            }
        }
        Err(failure) => tell_failure(failure, host, cx).await,
    }
}

/// The worktree and settings as they are now; `None` where its removal cannot start.
fn removal_context(
    worktree: &WorktreeId,
    panes: &Entity<OpenPanes>,
    cx: &App,
) -> Option<RemovalContext> {
    let workspace = saved_workspace(cx)?;
    let listed = workspace
        .worktree(worktree)
        .filter(|it| can_remove(it, cx))?;
    Some(RemovalContext {
        name: display_name(workspace, listed),
        branch: listed.branch.clone(),
        is_trunk: super::is_on_trunk(listed, cx),
        confirms: workspace.confirms_worktree_removal,
        always_deletes_branch: workspace.deletes_branch_with_worktree,
        moves_to_trash: workspace.trashes_removed_worktrees,
        live_terminals: panes.read(cx).live_terminals_in(worktree, cx),
        facts: None,
        merge: git_state::merge_state_of(listed, cx).map(Cow::into_owned),
    })
}

/// What to remove and whether its branch goes, `None` where it stays. Built from the worktree
/// again, as it may have moved to another branch or gone during the read.
async fn settle_once_read(
    worktree: &WorktreeId,
    panes: &Entity<OpenPanes>,
    facts: Option<RemovalFacts>,
    cx: &mut AsyncWindowContext,
) -> Option<(RemovalContext, bool)> {
    let app: &mut AsyncApp = cx;
    let (may_ask, context) = app.update(|cx| {
        let may_ask = end_read(worktree, cx) && !is_question_standing(cx);
        (may_ask, removal_context(worktree, panes, cx))
    });
    let context = RemovalContext { facts, ..context? };
    let deletes_branch = match decide(&context) {
        RemovalDecision::Remove { deletes_branch } => deletes_branch,
        RemovalDecision::Ask(question) if may_ask => ask(worktree, &question, cx).await?,
        RemovalDecision::Ask(_) => return None,
    };
    Some((context, deletes_branch))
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
    cx: &mut AsyncWindowContext,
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

/// `host` as the removal began, since the project may be off the list by the answer.
async fn tell(notice: RemovalNotice, host: Option<&str>, cx: &mut AsyncWindowContext) {
    let mut next = Some(notice);
    while let Some(notice) = next.take() {
        let buttons = notice_buttons(&notice);
        let alert = Prompt {
            kind: PresentationKind::Alert,
            level: PromptLevel::Warning,
            words: notice.words,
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
        let Ok(client) = cx.update(|_, cx| client_or_alert(host, cx)) else {
            return;
        };
        next = match client {
            Ok(client) => {
                let outcome = client.remove_branch(removal.clone()).await;
                branch_notice(removal, outcome, host)
            }
            Err(words) => Some(RemovalNotice {
                words,
                force_deletion: Some(removal),
            }),
        };
    }
}

/// Only a veto stays on the worktree's pane until Dismiss. What git or the disk
/// refused is told over whichever worktree is in view by then.
async fn tell_failure(failure: RemovalFailure, host: Option<&str>, cx: &mut AsyncWindowContext) {
    let words = match failure {
        RemovalFailure::NotReady => {
            AlertWords::new(t!("error-worktree-not-removed"), t!("error-worktree-busy"))
        }
        RemovalFailure::Refused(words) => words,
        _ => return,
    };
    let notice = RemovalNotice {
        words,
        force_deletion: None,
    };
    tell(notice, host, cx).await;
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
                evidence: multishell_git::MergeEvidence::Ancestor,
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
                evidence: multishell_git::MergeEvidence::PullRequest { number: 9 },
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
                evidence: multishell_git::MergeEvidence::UpstreamGone,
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
            deletion: multishell_daemon::worktrees::AskedDeletion::Forced,
        };
        let mut notice = RemovalNotice {
            words: AlertWords::new(String::new(), String::new()),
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
