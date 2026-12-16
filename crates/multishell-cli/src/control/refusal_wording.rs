//! Each refusal in the words the helper exits with, as the Swift helper said them.

use multishell_core::shared::agents::startable_ids;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::ControlRefusal;
use multishell_daemon::control::wire_uuid::text;
use multishell_daemon::worktrees::LISTED_CHANGES;

pub(crate) fn wording(refusal: &ControlRefusal) -> String {
    match refusal {
        ControlRefusal::ActionNotFound { name } => {
            format!("no action {name} here; `multishell actions list WORKTREE_ID` names them")
        }
        ControlRefusal::ActionNotTrusted { name } => format!(
            "{name} is .multishell.json's, which has not been trusted; its project's Actions \
             settings page trusts it"
        ),
        ControlRefusal::ActionTabOccupied { name } => format!(
            "something still runs in {name}'s tab; --restart stops it and runs {name} again"
        ),
        ControlRefusal::AgentNotInstalled { id } => {
            format!("{id} is not on the login shell's PATH")
        }
        ControlRefusal::AgentWorking {} => {
            "an agent is working there; --force goes ahead anyway".to_owned()
        }
        ControlRefusal::Alert { title, message } => format!("{title} {message}"),
        ControlRefusal::AutoRenameUnavailable { id } => {
            format!("Auto Rename is greyed out for worktree {id}")
        }
        ControlRefusal::BaseUpdateUnavailable { id } => format!(
            "worktree {id} has no base to update from: it is detached, bare, on the default \
             branch itself, or its project has none"
        ),
        ControlRefusal::CommitsOnNoBranch {
            id,
            count: Some(count),
        } => format!(
            "worktree {id} holds {count} commit(s) on no branch, which removing it would lose; \
             --force goes ahead anyway"
        ),
        ControlRefusal::CommitsOnNoBranch { id, count: None } => format!(
            "worktree {id}'s commits on no branch could not be counted; --force goes ahead anyway"
        ),
        ControlRefusal::FileNotOpenable { path } => {
            format!("{path} is not a file of the worktree that opens as text or an image")
        }
        ControlRefusal::FileTabNotRead { id } => {
            format!(
                "tab {} is still being read; ask again once it is",
                text(*id)
            )
        }
        ControlRefusal::FileTabShowsImage { id } => {
            format!("tab {} shows an image, which has no lines", text(*id))
        }
        ControlRefusal::FileTabShowsNotice { id } => format!(
            "tab {} shows a notice, its file too large, binary, missing or unreadable",
            text(*id)
        ),
        ControlRefusal::FileTabShowsRenderedPage { id } => format!(
            "tab {} is shown Rendered, which draws none of its changes",
            text(*id)
        ),
        ControlRefusal::FilesPanelListsNoFiles {} => "the Files panel is shut, or open on a page \
             with no files: `multishell ui menu \"View > Files Pane\"` opens it on its list"
            .to_owned(),
        ControlRefusal::DebugToolsOff {} => {
            "debug tools are off; `multishell debug tools on` turns them on".to_owned()
        }
        ControlRefusal::GitNotFound {} => {
            "git is not on the login shell's PATH, so nothing is read from it".to_owned()
        }
        ControlRefusal::NoFilesFolder { path } => format!(
            "the Files panel lists no folder {path}; `multishell files list` names its rows"
        ),
        ControlRefusal::MenuItemDisabled { path } => {
            format!("{path} is greyed out in the menu now")
        }
        ControlRefusal::NoMenuItem { path } => {
            format!("no menu item {path}; `multishell ui menu` lists them")
        }
        ControlRefusal::SearchCancelled {} => {
            "the search was cleared, or its worktree gone, before git answered".to_owned()
        }
        ControlRefusal::InvalidBranchName { name } => {
            format!("git would refuse the branch name {name}")
        }
        ControlRefusal::InvalidValue { key, value } => format!("{key} takes no value \"{value}\""),
        ControlRefusal::NoAgent { id } => format!(
            "no agent {id}; the agents are {}",
            startable_ids().collect::<Vec<_>>().join(", ")
        ),
        ControlRefusal::NoAgentChosen {} => {
            "the project prefers no agent; name one with --agent".to_owned()
        }
        ControlRefusal::NoChangeThatWay { id } => {
            format!("tab {} has no change that way", text(*id))
        }
        ControlRefusal::NoFindBar { id } => {
            let id = text(*id);
            format!(
                "{id} has no find bar up; `multishell panes find {id} TEXT` opens a pane's, \
                 `multishell tabs find {id} TEXT` a file or All changes tab's"
            )
        }
        ControlRefusal::NoFindText { id } => {
            let id = text(*id);
            format!(
                "{id} has no find text; `multishell panes find {id} TEXT` sets a pane's, \
                 `multishell tabs find {id} TEXT` a file or All changes tab's"
            )
        }
        ControlRefusal::NoGroups { id } => format!(
            "worktree {id} has no tabs, so no groups; `multishell tabs open {id}` opens one"
        ),
        ControlRefusal::NoServicePage { page, id } => format!(
            "worktree {id} has no {} to show",
            match page {
                ServicePage::CiRuns => "CI run",
                ServicePage::PullRequest => "pull request",
            }
        ),
        ControlRefusal::ServiceStandInUnreadable { reason } => {
            format!("the stand-in was not read: {reason}")
        }
        ControlRefusal::NoSplit { id, path } => format!(
            "tab {} has no split at [{}]; `multishell tabs show {}` prints its layout",
            text(*id),
            path.iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(","),
            text(*id)
        ),
        ControlRefusal::NoRecipient { id } => format!(
            "worktree {id} has no pane with an agent to send to, or not the one named; \
             `multishell tabs list` names its panes"
        ),
        ControlRefusal::NoRemovedLines { path } => format!(
            "those lines of {path} hold no removed line; leave out --removed to comment on the \
             file on disk"
        ),
        ControlRefusal::NoReviewLines { path } => {
            format!("the tab of {path} holds no such lines on that side")
        }
        ControlRefusal::NoReviewTab { path } => format!(
            "no file tab of the worktree shows {path}; `multishell tabs open-file` opens one"
        ),
        ControlRefusal::NothingToSend { id } => {
            format!("worktree {id} has no review comment waiting to be sent")
        }
        ControlRefusal::NothingToHandoff {
            page: ServicePage::CiRuns,
            id,
        } => format!(
            "worktree {id}'s CI page has no failure checked and not sent already; it reads the \
             newest run's jobs only while shown: `multishell ui show ci {id}`"
        ),
        ControlRefusal::NothingToHandoff {
            page: ServicePage::PullRequest,
            id,
        } => format!(
            "worktree {id}'s pull request has no failing check or unresolved thread checked and \
             not sent already"
        ),
        ControlRefusal::HandoffUnderWay { id } => format!(
            "worktree {id}'s pull request page has a Send under way; ask again once it has sent"
        ),
        ControlRefusal::ChecksNotRead { id, reason } => {
            format!("worktree {id}'s checks could not be read, so nothing was sent: {reason}")
        }
        ControlRefusal::ThreadsNotRead { id, reason } => format!(
            "worktree {id}'s review threads could not be read, so nothing was sent: {reason}"
        ),
        ControlRefusal::NothingInView {} => "no worktree's tabs are on screen".to_owned(),
        ControlRefusal::OnlyTabInGroup { id } => {
            format!("tab {} is its group's only tab", text(*id))
        }
        ControlRefusal::ShareBelowMinimum { points } => format!(
            "a side would be smaller than the {} points a drag leaves it",
            *points as i64
        ),
        ControlRefusal::TabAlreadyThere { id } => {
            format!("tab {} is in that worktree already", text(*id))
        }
        ControlRefusal::TabInAnotherWorktree { id } => {
            format!("tab {} is in another worktree", text(*id))
        }
        ControlRefusal::TabNotMoved { id } => format!("tab {} was not moved", text(*id)),
        ControlRefusal::TabNotShown { id } => format!(
            "tab {} is not on screen; `multishell tabs select {}` shows it",
            text(*id),
            text(*id)
        ),
        ControlRefusal::TabShowsAFile { id } => format!(
            "tab {} shows a file; only a terminal tab takes that",
            text(*id)
        ),
        ControlRefusal::TabShowsAllChanges { id } => format!(
            "tab {} shows all changes, with no panes and no one file's bar",
            text(*id)
        ),
        ControlRefusal::TabShowsNoFile { id } => {
            format!("tab {} is a terminal's, with no file's bar", text(*id))
        }
        ControlRefusal::StepNotYetTaken { id } => format!(
            "tab {} has not yet taken its last step; ask again once it has drawn",
            text(*id)
        ),
        ControlRefusal::WrongShareCount { expected } => {
            format!("that takes {expected} shares, one a side")
        }
        ControlRefusal::NoKey { name } => {
            format!("no key {name}; `multishell help panes` names them")
        }
        ControlRefusal::NoPane { id } => {
            format!("no pane {}; `multishell tabs list` names them", text(*id))
        }
        ControlRefusal::NoProject { id } => {
            format!("no project {id}; `multishell projects list` names them")
        }
        ControlRefusal::NoProjectChosen {} => {
            "no project is selected to show the settings of; name one with its PROJECT_ID"
                .to_owned()
        }
        ControlRefusal::NoSettingsPage { page, pages } => format!(
            "no {} page in the settings asked for, whose pages are {}",
            page.word(),
            pages
                .iter()
                .map(|page| page.word())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ControlRefusal::NoProjectHolding { path } => format!(
            "no project holds {path}; name a PROJECT_ID, or add it with `multishell projects add`"
        ),
        ControlRefusal::NoSetting { key } => format!(
            "no setting {key}; `multishell config global list` and \
             `multishell config project PROJECT_ID list` name the keys"
        ),
        ControlRefusal::NoTab { id } => {
            format!("no tab {}; `multishell tabs list` names them", text(*id))
        }
        ControlRefusal::NoSwitcherRow {} => "the quick switcher lists no row to choose".to_owned(),
        ControlRefusal::NoSwitcherScope { name, scopes } => format!(
            "the quick switcher has no scope {name}; its scopes are {}",
            scopes.join(", ")
        ),
        ControlRefusal::NothingPresented {} => {
            "no alert, dialog, sheet, quick switcher or name field is up".to_owned()
        }
        ControlRefusal::NoHiddenWorktrees { id } => format!(
            "project {id} has no hidden worktrees; `multishell worktrees hide WORKTREE_ID` hides one"
        ),
        ControlRefusal::ProjectBesideItself { id } => {
            format!("project {id} moves beside another project, not itself")
        }
        ControlRefusal::ProjectFolderMissing { id } => format!("project {id}'s folder is gone"),
        ControlRefusal::ProjectWithNoWorktree { id } => {
            format!("project {id} has no worktree to show")
        }
        ControlRefusal::QuickSwitcherClosed {} => {
            "the quick switcher closed before a row was chosen".to_owned()
        }
        ControlRefusal::SwitcherRowGone {} => {
            "the row chosen leads nowhere now; its worktree, tab or pane has gone".to_owned()
        }
        ControlRefusal::NoWindow {} => "the main window is closed".to_owned(),
        ControlRefusal::NoWorktree { id } => {
            format!("no worktree {id}; `multishell worktrees list` names them")
        }
        ControlRefusal::PaneNotLive { id } => format!(
            "pane {} has no shell yet; `multishell worktrees select WORKTREE_ID` starts its worktree's",
            text(*id)
        ),
        ControlRefusal::PickingCommits { id } => format!(
            "worktree {id} has a cherry-pick, revert or git am stopped partway; finish it with \
             its own --continue, or abort it, first"
        ),
        ControlRefusal::ProjectNotAdded { path } => format!("{path} was not added as a project"),
        ControlRefusal::RemovalVetoed { id, message } => {
            format!("worktree {id} was not removed: {message}")
        }
        ControlRefusal::ReplyNotEncoded {} => "Multishell could not write its answer".to_owned(),
        ControlRefusal::RewritesPushedBranch { id } => format!(
            "worktree {id}'s branch is on its remote, so after a rebase its next push needs \
             --force-with-lease; --rewrite-pushed rebases anyway"
        ),
        ControlRefusal::ScreenshotFailed {} => {
            "nothing was drawn to capture; the window or pane is off screen".to_owned()
        }
        ControlRefusal::UncommittedChanges { id, changes } => format!(
            "worktree {id} has uncommitted changes, which are never stashed; commit them \
             first:\n{}",
            listed_changes(changes)
        ),
        ControlRefusal::UnfinishedUpdate { id, method } => format!(
            "worktree {id} is partway through a {}; `{}` finishes it and `{} --abort` undoes it",
            method.subcommand(),
            method.continue_command(),
            method.command()
        ),
        ControlRefusal::UpdateUnderWay { id } => format!(
            "worktree {id} is busy with its base: a check, the fetch, the merge or rebase, or an \
             Abort is under way"
        ),
        ControlRefusal::WidthOutOfRange { minimum, maximum } => format!(
            "the width takes {} to {} points",
            *minimum as i64, *maximum as i64
        ),
        ControlRefusal::WindowCovered {} => {
            "the main window is covered or on another Space; bring it forward".to_owned()
        }
        ControlRefusal::WindowInFullScreen {} => {
            "the main window is in full screen; `multishell window full-screen off` takes it out"
                .to_owned()
        }
        ControlRefusal::WindowMinimized {} => {
            "the main window is minimized; bring it back from the Dock".to_owned()
        }
        ControlRefusal::WorktreeNotCreated {} => "the worktree was not created".to_owned(),
        ControlRefusal::WorktreeNotHideable { id } => {
            format!("worktree {id} is the project's own checkout, never hidden")
        }
        ControlRefusal::WorktreeNotReady { id } => format!(
            "worktree {id} is being created or removed, shows a failed stage until its pane's \
             Dismiss, or its directory is missing"
        ),
        ControlRefusal::WorktreeNotRemovable { id } => format!(
            "worktree {id} is the project's own checkout; \
             `multishell projects remove PROJECT_ID` takes it away"
        ),
        ControlRefusal::WorktreeNotRemoved { id } => format!("worktree {id} was not removed"),
    }
}

fn listed_changes(changes: &[String]) -> String {
    let mut lines: Vec<String> = changes
        .iter()
        .take(LISTED_CHANGES)
        .map(|change| format!("  {change}"))
        .collect();
    let unlisted = changes.len() - lines.len();
    if unlisted > 0 {
        lines.push(format!("  and {unlisted} more"));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use multishell_daemon::worktrees::UpdateMethod;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_worktree_refusal_is_worded_as_the_swift_helper_worded_it() {
        assert_eq!(
            wording(&ControlRefusal::UpdateUnderWay {
                id: "w-1".to_owned()
            }),
            "worktree w-1 is busy with its base: a check, the fetch, the merge or rebase, or an \
             Abort is under way"
        );
        assert_eq!(
            wording(&ControlRefusal::CommitsOnNoBranch {
                id: "w-1".to_owned(),
                count: Some(2)
            }),
            "worktree w-1 holds 2 commit(s) on no branch, which removing it would lose; \
             --force goes ahead anyway"
        );
        assert_eq!(
            wording(&ControlRefusal::InvalidBranchName {
                name: "a..b".to_owned()
            }),
            "git would refuse the branch name a..b"
        );
        assert_eq!(
            wording(&ControlRefusal::RemovalVetoed {
                id: "w-1".to_owned(),
                message: "tests failed".to_owned()
            }),
            "worktree w-1 was not removed: tests failed"
        );
    }

    #[test]
    fn an_update_refusal_is_worded_as_the_swift_helper_worded_it() {
        let id = || "w-1".to_owned();
        assert_eq!(
            wording(&ControlRefusal::BaseUpdateUnavailable { id: id() }),
            "worktree w-1 has no base to update from: it is detached, bare, on the default \
             branch itself, or its project has none"
        );
        assert_eq!(
            wording(&ControlRefusal::PickingCommits { id: id() }),
            "worktree w-1 has a cherry-pick, revert or git am stopped partway; finish it with \
             its own --continue, or abort it, first"
        );
        assert_eq!(
            wording(&ControlRefusal::RewritesPushedBranch { id: id() }),
            "worktree w-1's branch is on its remote, so after a rebase its next push needs \
             --force-with-lease; --rewrite-pushed rebases anyway"
        );
        assert_eq!(
            wording(&ControlRefusal::UnfinishedUpdate {
                id: id(),
                method: UpdateMethod::Rebase,
            }),
            "worktree w-1 is partway through a rebase; `git rebase --continue` finishes it and \
             `git rebase --abort` undoes it"
        );
    }

    #[test]
    fn uncommitted_changes_are_listed_a_line_each_up_to_twelve_and_the_rest_counted() {
        let refused = |count: usize| {
            wording(&ControlRefusal::UncommittedChanges {
                id: "w-1".to_owned(),
                changes: (1..=count).map(|it| format!("M {it}.txt")).collect(),
            })
        };

        assert_eq!(
            refused(2),
            "worktree w-1 has uncommitted changes, which are never stashed; commit them first:\n  \
             M 1.txt\n  M 2.txt"
        );
        assert!(refused(12).ends_with("\n  M 12.txt"));
        assert!(refused(14).ends_with("\n  M 12.txt\n  and 2 more"));
    }

    #[test]
    fn an_action_refusal_is_worded_as_the_swift_helper_worded_it() {
        let name = || "Serve".to_owned();
        assert_eq!(
            wording(&ControlRefusal::ActionNotFound { name: name() }),
            "no action Serve here; `multishell actions list WORKTREE_ID` names them"
        );
        assert_eq!(
            wording(&ControlRefusal::ActionNotTrusted { name: name() }),
            "Serve is .multishell.json's, which has not been trusted; its project's Actions \
             settings page trusts it"
        );
        assert_eq!(
            wording(&ControlRefusal::ActionTabOccupied { name: name() }),
            "something still runs in Serve's tab; --restart stops it and runs Serve again"
        );
    }

    #[test]
    fn a_quick_switcher_refusal_is_worded_as_the_swift_helper_worded_it() {
        assert_eq!(
            wording(&ControlRefusal::NoSwitcherScope {
                name: "panes".to_owned(),
                scopes: vec!["all".to_owned(), "files".to_owned()],
            }),
            "the quick switcher has no scope panes; its scopes are all, files"
        );
        assert_eq!(
            wording(&ControlRefusal::ProjectWithNoWorktree {
                id: "p-1".to_owned()
            }),
            "project p-1 has no worktree to show"
        );
    }

    #[test]
    fn a_refusal_naming_a_tab_or_pane_spells_its_id_as_tabs_list_does() {
        let id = Uuid::from_u128(0xABCD);
        assert_eq!(
            wording(&ControlRefusal::NoTab { id }),
            "no tab 00000000-0000-0000-0000-00000000ABCD; `multishell tabs list` names them"
        );
        assert!(wording(&ControlRefusal::NoPane { id }).starts_with("no pane 00000000-"));
        assert!(
            wording(&ControlRefusal::PaneNotLive { id })
                .starts_with("pane 00000000-0000-0000-0000-00000000ABCD has no shell yet")
        );
    }

    #[test]
    fn a_folder_refused_as_a_project_is_named_by_the_path_sent() {
        let refusal = ControlRefusal::ProjectNotAdded {
            path: "/tmp/notes".to_owned(),
        };
        assert_eq!(wording(&refusal), "/tmp/notes was not added as a project");
    }

    #[test]
    fn a_step_refusal_is_worded_as_the_swift_helper_worded_it() {
        let id = Uuid::from_u128(0xABCD);
        let tab = "00000000-0000-0000-0000-00000000ABCD";
        assert_eq!(
            wording(&ControlRefusal::TabNotShown { id }),
            format!("tab {tab} is not on screen; `multishell tabs select {tab}` shows it")
        );
        assert_eq!(
            wording(&ControlRefusal::TabShowsAFile { id }),
            format!("tab {tab} shows a file; only a terminal tab takes that")
        );
        assert_eq!(
            wording(&ControlRefusal::TabShowsAllChanges { id }),
            format!("tab {tab} shows all changes, with no panes and no one file's bar")
        );
        assert_eq!(
            wording(&ControlRefusal::NoChangeThatWay { id }),
            format!("tab {tab} has no change that way")
        );
        assert_eq!(
            wording(&ControlRefusal::StepNotYetTaken { id }),
            format!("tab {tab} has not yet taken its last step; ask again once it has drawn")
        );
    }

    #[test]
    fn a_find_refusal_is_worded_as_the_swift_helper_worded_it() {
        let id = Uuid::from_u128(0xABCD);
        let tab = "00000000-0000-0000-0000-00000000ABCD";
        assert_eq!(
            wording(&ControlRefusal::NoFindBar { id }),
            format!(
                "{tab} has no find bar up; `multishell panes find {tab} TEXT` opens a pane's, \
                 `multishell tabs find {tab} TEXT` a file or All changes tab's"
            )
        );
        assert_eq!(
            wording(&ControlRefusal::NoFindText { id }),
            format!(
                "{tab} has no find text; `multishell panes find {tab} TEXT` sets a pane's, \
                 `multishell tabs find {tab} TEXT` a file or All changes tab's"
            )
        );
    }

    #[test]
    fn a_review_refusal_is_worded_as_the_swift_helper_worded_it() {
        let path = || "a.swift".to_owned();
        let id = || "w-89abcdef".to_owned();
        let worded = [
            (
                ControlRefusal::NoReviewTab { path: path() },
                "no file tab of the worktree shows a.swift; `multishell tabs open-file` opens one",
            ),
            (
                ControlRefusal::NoReviewLines { path: path() },
                "the tab of a.swift holds no such lines on that side",
            ),
            (
                ControlRefusal::NoRemovedLines { path: path() },
                "those lines of a.swift hold no removed line; leave out --removed to comment on \
                 the file on disk",
            ),
            (
                ControlRefusal::NoServicePage {
                    page: ServicePage::CiRuns,
                    id: id(),
                },
                "worktree w-89abcdef has no CI run to show",
            ),
            (
                ControlRefusal::NoServicePage {
                    page: ServicePage::PullRequest,
                    id: id(),
                },
                "worktree w-89abcdef has no pull request to show",
            ),
            (
                ControlRefusal::ServiceStandInUnreadable {
                    reason: "at ciRuns.0: expected an object".to_owned(),
                },
                "the stand-in was not read: at ciRuns.0: expected an object",
            ),
            (
                ControlRefusal::NoRecipient { id: id() },
                "worktree w-89abcdef has no pane with an agent to send to, or not the one named; \
                 `multishell tabs list` names its panes",
            ),
            (
                ControlRefusal::NothingToSend { id: id() },
                "worktree w-89abcdef has no review comment waiting to be sent",
            ),
        ];
        for (refusal, words) in worded {
            assert_eq!(wording(&refusal), words);
        }
    }

    #[test]
    fn a_pages_send_is_refused_in_the_swift_helpers_words() {
        let id = || "w-89abcdef".to_owned();
        let nothing_on = |page| ControlRefusal::NothingToHandoff { page, id: id() };
        let reason = || "gh: not found".to_owned();
        let worded = [
            (
                nothing_on(ServicePage::CiRuns),
                "worktree w-89abcdef's CI page has no failure checked and not sent already; it \
                 reads the newest run's jobs only while shown: `multishell ui show ci w-89abcdef`",
            ),
            (
                nothing_on(ServicePage::PullRequest),
                "worktree w-89abcdef's pull request has no failing check or unresolved thread \
                 checked and not sent already",
            ),
            (
                ControlRefusal::HandoffUnderWay { id: id() },
                "worktree w-89abcdef's pull request page has a Send under way; ask again once it \
                 has sent",
            ),
            (
                ControlRefusal::ChecksNotRead {
                    id: id(),
                    reason: reason(),
                },
                "worktree w-89abcdef's checks could not be read, so nothing was sent: gh: not \
                 found",
            ),
            (
                ControlRefusal::ThreadsNotRead {
                    id: id(),
                    reason: reason(),
                },
                "worktree w-89abcdef's review threads could not be read, so nothing was sent: \
                 gh: not found",
            ),
        ];
        for (refusal, words) in worded {
            assert_eq!(wording(&refusal), words);
        }
    }

    #[test]
    fn a_file_refused_a_tab_is_named_by_the_path_sent() {
        let refusal = ControlRefusal::FileNotOpenable {
            path: "docs/a.pdf".to_owned(),
        };
        assert_eq!(
            wording(&refusal),
            "docs/a.pdf is not a file of the worktree that opens as text or an image"
        );
    }

    #[test]
    fn a_value_refused_is_quoted_and_a_setting_refused_says_where_keys_are_listed() {
        let invalid = ControlRefusal::InvalidValue {
            key: "themeID".to_owned(),
            value: "nope".to_owned(),
        };
        assert_eq!(wording(&invalid), "themeID takes no value \"nope\"");
        let no_setting = ControlRefusal::NoSetting {
            key: "bogus".to_owned(),
        };
        assert!(
            wording(&no_setting).starts_with("no setting bogus; `multishell config global list`")
        );
    }

    #[test]
    fn a_covered_window_says_to_bring_it_forward() {
        assert_eq!(
            wording(&ControlRefusal::WindowCovered {}),
            "the main window is covered or on another Space; bring it forward"
        );
    }

    #[test]
    fn a_minimized_window_says_to_bring_it_back_from_the_dock() {
        assert_eq!(
            wording(&ControlRefusal::WindowMinimized {}),
            "the main window is minimized; bring it back from the Dock"
        );
    }

    #[test]
    fn a_share_below_the_minimum_names_the_whole_points_as_swift_truncated_them() {
        let refusal = ControlRefusal::ShareBelowMinimum { points: 60.7 };

        assert_eq!(
            wording(&refusal),
            "a side would be smaller than the 60 points a drag leaves it"
        );
    }

    #[test]
    fn a_width_out_of_range_names_its_whole_points_as_swift_truncated_them() {
        let refusal = ControlRefusal::WidthOutOfRange {
            minimum: 180.0,
            maximum: 640.9,
        };

        assert_eq!(wording(&refusal), "the width takes 180 to 640 points");
    }

    #[test]
    fn an_empty_value_refused_still_shows_between_its_quotes() {
        let invalid = ControlRefusal::InvalidValue {
            key: "themeID".to_owned(),
            value: String::new(),
        };
        assert_eq!(wording(&invalid), "themeID takes no value \"\"");
    }
}
