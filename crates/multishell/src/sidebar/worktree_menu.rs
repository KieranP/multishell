//! A worktree row's context menu. See docs/design/worktrees/sidebar.md.

use gpui::{App, Context, Entity};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use multishell_git::UpdateMethod;
use multishell_ui::clipboard::copy_text;
use multishell_ui::components::context_menu::{ContextMenuItem, ViewAction};

use super::{Sidebar, SidebarEvent, menu_action};
use crate::agent_launch::{open_preferred_agent_tab, preferred_agent_of_project};
use crate::dialogs::alerts::show_alert;
use crate::editor_launch::open_worktree_in_editor;
use crate::file_actions::{copy_path, reveal_in_file_browser_label};
use crate::handoff::recipients::{ListedRecipient, handoff_recipients};
use crate::services::{self, PullRequestOffer};
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{self, AutoRenameRefusal, UpdateStop, select_or_alert_with_no_first_tab};

/// What a worktree's menu offers, the separators included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorktreeMenuEntry {
    Rename,
    AutoRename {
        is_enabled: bool,
    },
    UseBranchName,
    Hide,
    Show,
    OpenInEditor,
    RevealInFileBrowser,
    CopyPath,
    CopyBranch,
    OpenPullRequest {
        number: u64,
    },
    CreatePullRequest {
        is_enabled: bool,
    },
    OpenCiRun,
    UpdateFromBase {
        method: UpdateMethod,
        is_enabled: bool,
    },
    SendConflicts {
        is_enabled: bool,
    },
    AbortUpdate {
        method: UpdateMethod,
        is_enabled: bool,
    },
    NewShellTab {
        is_enabled: bool,
    },
    NewAgentTab {
        is_enabled: bool,
    },
    ClearStatus,
    Remove {
        is_enabled: bool,
    },
    Separator,
}

/// What a worktree is, for its menu.
#[derive(Clone, Copy, Debug, Default)]
struct WorktreeMenuFacts {
    can_auto_rename: bool,
    has_custom_name: bool,
    is_hideable: bool,
    is_hidden: bool,
    is_on_this_machine: bool,
    pull_request: Option<PullRequestOffer>,
    has_ci_run: bool,
    stopped_update: Option<UpdateStop>,
    has_updatable_base: bool,
    can_update_now: bool,
    has_stage: bool,
    has_agent: bool,
    has_state: bool,
    is_removable: bool,
    can_remove_now: bool,
}

fn worktree_menu_entries(facts: WorktreeMenuFacts) -> Vec<WorktreeMenuEntry> {
    use WorktreeMenuEntry::*;
    let mut entries = vec![
        Rename,
        AutoRename {
            is_enabled: facts.can_auto_rename,
        },
    ];
    if facts.has_custom_name {
        entries.push(UseBranchName);
    }
    if facts.is_hideable {
        entries.push(if facts.is_hidden { Show } else { Hide });
    }
    entries.push(Separator);
    if facts.is_on_this_machine {
        entries.extend([OpenInEditor, RevealInFileBrowser]);
    }
    entries.extend([CopyPath, CopyBranch, Separator]);
    match facts.pull_request {
        Some(PullRequestOffer::Open { number }) => entries.push(OpenPullRequest { number }),
        Some(PullRequestOffer::Create { is_under_way }) => entries.push(CreatePullRequest {
            is_enabled: !is_under_way,
        }),
        None => {}
    }
    if facts.has_ci_run {
        entries.push(OpenCiRun);
    }
    if !matches!(entries.last(), Some(Separator)) {
        entries.push(Separator);
    }
    let is_enabled = facts.can_update_now;
    if let Some(UpdateStop { method, conflicts }) = facts.stopped_update {
        if conflicts > 0 {
            entries.push(SendConflicts { is_enabled });
        }
        entries.extend([AbortUpdate { method, is_enabled }, Separator]);
    } else if facts.has_updatable_base {
        entries.extend(
            UpdateMethod::ALL
                .iter()
                .map(|&method| UpdateFromBase { method, is_enabled }),
        );
        entries.push(Separator);
    }
    entries.push(NewShellTab {
        is_enabled: !facts.has_stage,
    });
    if facts.has_agent {
        entries.push(NewAgentTab {
            is_enabled: !facts.has_stage,
        });
    }
    if facts.has_state {
        entries.extend([Separator, ClearStatus]);
    }
    if facts.is_removable {
        entries.push(Separator);
        entries.push(Remove {
            is_enabled: facts.can_remove_now,
        });
    }
    entries
}

impl Sidebar {
    /// The detail header's and a board card's, which show a worktree as its first
    /// project lists it. `sidebar` is this view, where Rename opens its field.
    pub(crate) fn worktree_menu_items(
        &self,
        sidebar: &Entity<Sidebar>,
        id: &WorktreeId,
        cx: &App,
    ) -> Option<Vec<ContextMenuItem>> {
        let row = saved_workspace(cx)?.worktree(id)?.row_id();
        self.row_menu_items(sidebar, &row, cx)
    }

    /// Acts for the row's own project, though another may list the folder too.
    pub(super) fn row_menu_items(
        &self,
        sidebar: &Entity<Sidebar>,
        row: &WorktreeRowId,
        cx: &App,
    ) -> Option<Vec<ContextMenuItem>> {
        let id = &row.worktree;
        let workspace = saved_workspace(cx)?;
        let worktree = workspace.worktree_in_row(row)?;
        let tabs = self.worktree_tabs.get(id).copied().unwrap_or_default();
        let base = worktrees::updatable_base(worktree, cx).map(|base| base.short_name.as_str());
        let facts = WorktreeMenuFacts {
            can_auto_rename: worktrees::can_auto_rename(row, cx),
            has_custom_name: workspace.custom_name_of(id).is_some(),
            is_hideable: worktree.is_hideable(),
            is_hidden: workspace.is_hidden(worktree),
            is_on_this_machine: crate::hosts::is_on_this_machine(id, cx),
            pull_request: services::pull_request_offer(worktree, cx),
            has_ci_run: services::marks_of(worktree, cx).ci_run.is_some(),
            stopped_update: worktrees::update_stop(id, cx),
            has_updatable_base: base.is_some(),
            can_update_now: worktrees::can_update(id, cx),
            has_stage: worktrees::has_stage(id, cx),
            has_agent: preferred_agent_of_project(&row.project, cx).is_some(),
            has_state: tabs.state.is_some(),
            is_removable: worktree.is_removable(),
            can_remove_now: worktrees::can_remove(worktree, cx),
        };
        let has_conflicts = facts.stopped_update.is_some_and(|stop| stop.conflicts > 0);
        let menu = WorktreeMenu {
            sidebar,
            row,
            branch: worktree.name(),
            base: base.unwrap_or_default(),
            panes: &self.panes,
            recipients: match has_conflicts {
                true => handoff_recipients(id, self.panes.read(cx), cx),
                false => Vec::new(),
            },
            has_agent: facts.has_agent,
        };
        let entries = worktree_menu_entries(facts).into_iter();
        Some(entries.map(|entry| menu.item(entry)).collect())
    }

    /// Into the project's Hidden section or back out. Hiding takes down the row's
    /// name field, and a section the first hidden row makes starts collapsed.
    pub(crate) fn set_hidden(
        &mut self,
        id: &WorktreeId,
        is_hidden: bool,
        cx: &mut Context<Sidebar>,
    ) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let worktree = workspace.worktree(id);
        if worktree.is_some_and(|it| workspace.is_hidden(it)) == is_hidden {
            return;
        }
        let project = worktree.map(|it| it.project_id.clone());
        let is_first_hidden = project.as_ref().is_some_and(|project| {
            !workspace
                .worktrees_of(project)
                .any(|it| workspace.is_hidden(it))
        });
        if is_hidden {
            self.close_name_field_of(id, cx);
        }
        if is_hidden
            && is_first_hidden
            && let Some(project) = &project
        {
            self.listing.expanded_hidden_sections.remove(project);
        }
        change(cx, |store| store.set_hidden(id, is_hidden));
        self.listing_changed(cx);
    }
}

/// What a worktree's menu items say and act on.
struct WorktreeMenu<'a> {
    sidebar: &'a Entity<Sidebar>,
    row: &'a WorktreeRowId,
    branch: String,
    base: &'a str,
    panes: &'a Entity<OpenPanes>,
    /// The agents its conflicts can go to, read only where it has some.
    recipients: Vec<ListedRecipient>,
    has_agent: bool,
}

impl WorktreeMenu<'_> {
    fn action(&self, label: String, act: ViewAction<Sidebar>) -> ContextMenuItem {
        menu_action(self.sidebar, label, act)
    }

    /// The agents in the worktree, then a new tab for the project's own.
    fn send_conflicts_submenu(&self) -> ContextMenuItem {
        let to_agent = |listed: &ListedRecipient| {
            let recipient = listed.recipient.clone();
            let label = t!(
                "action-conflicts-recipient",
                tab = listed.tab_title.as_str(),
                agent = recipient.agent_name.as_str()
            );
            let send: ViewAction<Sidebar> = Box::new(move |_, _, cx| {
                cx.emit(SidebarEvent::SendConflicts(recipient.clone()));
            });
            self.action(label, send)
        };
        let mut items: Vec<ContextMenuItem> = self.recipients.iter().map(to_agent).collect();
        if !items.is_empty() {
            items.push(ContextMenuItem::Separator);
        }
        let row = self.row.clone();
        let new_tab = self.action(
            t!("menu-new-agent-tab"),
            Box::new(move |_, _, cx| worktrees::send_conflicts_to_new_agent_tab(&row, cx)),
        );
        items.push(new_tab.disabled(!self.has_agent));
        ContextMenuItem::submenu(t!("action-send-conflicts-to"), items)
    }

    fn item(&self, entry: WorktreeMenuEntry) -> ContextMenuItem {
        let row = self.row.clone();
        let id = row.worktree.clone();
        let item = |label, act| self.action(label, act);
        match entry {
            WorktreeMenuEntry::Separator => ContextMenuItem::Separator,
            WorktreeMenuEntry::SendConflicts { is_enabled } => {
                self.send_conflicts_submenu().disabled(!is_enabled)
            }
            WorktreeMenuEntry::Rename => item(
                t!("action-rename"),
                Box::new(move |sidebar, window, cx| sidebar.begin_renaming(&id, window, cx)),
            ),
            WorktreeMenuEntry::AutoRename { is_enabled } => item(
                t!("action-auto-rename"),
                Box::new(move |_, window, cx| {
                    if let Err(AutoRenameRefusal::HostAway(words)) =
                        worktrees::auto_rename(&row, cx)
                    {
                        drop(show_alert(&words, window, cx));
                    }
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::UseBranchName => item(
                t!("action-use-branch-name"),
                Box::new(move |sidebar, _, cx| {
                    sidebar.close_name_field_of(&id, cx);
                    change(cx, |store| store.set_custom_name(&id, None));
                }),
            ),
            WorktreeMenuEntry::Hide | WorktreeMenuEntry::Show => {
                let hides = entry == WorktreeMenuEntry::Hide;
                let label = if hides {
                    t!("action-hide-worktree")
                } else {
                    t!("action-show-worktree")
                };
                item(
                    label,
                    Box::new(move |sidebar, _, cx| sidebar.set_hidden(&id, hides, cx)),
                )
            }
            WorktreeMenuEntry::OpenInEditor => item(
                t!("action-open-in-editor"),
                Box::new(move |_, _, cx| open_worktree_in_editor(&id, cx)),
            ),
            WorktreeMenuEntry::RevealInFileBrowser => item(
                reveal_in_file_browser_label(),
                Box::new(move |_, _, cx| multishell_platform::reveal_in_file_browser(&id, cx)),
            ),
            WorktreeMenuEntry::CopyPath => item(
                t!("action-copy-path"),
                Box::new(move |_, _, cx| copy_path(&id, cx)),
            ),
            WorktreeMenuEntry::CopyBranch => {
                let branch = self.branch.clone();
                item(
                    t!("action-copy-branch"),
                    Box::new(move |_, _, cx| {
                        copy_text(branch.clone(), cx);
                    }),
                )
            }
            WorktreeMenuEntry::OpenPullRequest { number } => item(
                t!("action-open-pull-request", number = number.to_string()),
                Box::new(move |_, _, cx| services::open_pull_request(&row, cx)),
            ),
            WorktreeMenuEntry::CreatePullRequest { is_enabled } => item(
                t!("action-create-pull-request"),
                Box::new(move |_, window, cx| {
                    services::create_pull_request(&row, window.window_handle(), cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::OpenCiRun => item(
                t!(
                    "action-open-ci",
                    service = services::service_name(ServiceIntegration::CircleCi)
                ),
                Box::new(move |_, _, cx| services::open_ci_run(&row, cx)),
            ),
            WorktreeMenuEntry::UpdateFromBase { method, is_enabled } => item(
                match method {
                    UpdateMethod::Merge => t!("action-merge-from-base", base = self.base),
                    UpdateMethod::Rebase => t!("action-rebase-onto-base", base = self.base),
                },
                Box::new(move |_, window, cx| {
                    worktrees::ask_to_update(&row, method, window.window_handle(), cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::AbortUpdate { method, is_enabled } => item(
                worktrees::abort_label(method),
                Box::new(move |_, window, cx| {
                    worktrees::ask_to_abort(&row, method, window.window_handle(), cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::NewShellTab { is_enabled } => item(
                t!("menu-new-shell-tab"),
                Box::new(move |_, _, cx| open_shell_tab(&id, cx)),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::NewAgentTab { is_enabled } => item(
                t!("menu-new-agent-tab"),
                Box::new(move |_, _, cx| {
                    if select_or_alert_with_no_first_tab(&row.worktree, cx) {
                        open_preferred_agent_tab(&row, cx);
                    }
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::ClearStatus => item(
                t!("action-clear-status"),
                Box::new(move |_, _, cx| cx.emit(SidebarEvent::ClearWorktreeState(id.clone()))),
            ),
            WorktreeMenuEntry::Remove { is_enabled } => {
                let panes = self.panes.clone();
                item(
                    t!("menu-remove-worktree"),
                    Box::new(move |_, window, cx| {
                        worktrees::ask_to_remove(row.clone(), panes.clone(), window, cx);
                    }),
                )
                .disabled(!is_enabled)
            }
        }
    }
}

/// Brings the worktree into view, past the board, with a new shell there.
fn open_shell_tab(worktree: &WorktreeId, cx: &mut App) {
    if select_or_alert_with_no_first_tab(worktree, cx) {
        change(cx, |store| store.open_tab(worktree, None, None));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use WorktreeMenuEntry::*;
    use gpui::TestAppContext;

    use super::*;
    use crate::agents;

    #[test]
    fn the_menus_new_shell_tab_takes_the_board_down_to_show_its_tab() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        let repository = Path::new("/repos/demo");
        crate::workspace_state::add_project_for_test(&mut store, repository, None, &[]);
        let cx = TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            agents::set_board_shown(true, cx);
            open_shell_tab(&WorktreeId::new(repository), cx);
        });

        cx.update(|cx| {
            assert!(!agents::is_board_shown(cx));
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.tabs_in(&WorktreeId::new(repository)).count(), 1);
        });
    }

    #[test]
    fn a_plain_local_worktree_offers_rename_copying_tabs_and_removal() {
        let facts = WorktreeMenuFacts {
            is_on_this_machine: true,
            is_removable: true,
            can_remove_now: true,
            ..WorktreeMenuFacts::default()
        };
        assert_eq!(
            worktree_menu_entries(facts),
            [
                Rename,
                AutoRename { is_enabled: false },
                Separator,
                OpenInEditor,
                RevealInFileBrowser,
                CopyPath,
                CopyBranch,
                Separator,
                NewShellTab { is_enabled: true },
                Separator,
                Remove { is_enabled: true },
            ]
        );
    }

    #[test]
    fn a_worktree_off_its_base_offers_both_updates_under_the_copies_greyed_while_one_runs() {
        for can_update_now in [true, false] {
            let facts = WorktreeMenuFacts {
                has_updatable_base: true,
                can_update_now,
                ..WorktreeMenuFacts::default()
            };

            let entries = worktree_menu_entries(facts);

            let update = |method| UpdateFromBase {
                method,
                is_enabled: can_update_now,
            };
            let expected = [
                CopyBranch,
                Separator,
                update(UpdateMethod::Merge),
                update(UpdateMethod::Rebase),
                Separator,
                NewShellTab { is_enabled: true },
            ];
            assert!(entries.ends_with(&expected), "{entries:?}");
        }
    }

    #[test]
    fn a_pull_request_and_a_run_open_from_a_section_of_their_own_under_the_copies() {
        let entries = |pull_request, has_ci_run| {
            worktree_menu_entries(WorktreeMenuFacts {
                pull_request,
                has_ci_run,
                ..WorktreeMenuFacts::default()
            })
        };
        let new_shell = NewShellTab { is_enabled: true };
        let opens = OpenPullRequest { number: 44 };

        let open = Some(PullRequestOffer::Open { number: 44 });
        assert!(entries(open, true).ends_with(&[
            CopyBranch, Separator, opens, OpenCiRun, Separator, new_shell
        ]));
        for is_under_way in [false, true] {
            let creates = CreatePullRequest {
                is_enabled: !is_under_way,
            };
            let create = Some(PullRequestOffer::Create { is_under_way });
            assert!(entries(create, true).ends_with(&[
                CopyBranch, Separator, creates, OpenCiRun, Separator, new_shell
            ]));
        }
        assert!(
            entries(None, true)
                .ends_with(&[CopyBranch, Separator, OpenCiRun, Separator, new_shell])
        );
        assert!(entries(None, false).ends_with(&[CopyBranch, Separator, new_shell]));
    }

    #[test]
    fn a_stop_offers_its_abort_in_place_of_the_updates_greyed_while_a_step_runs() {
        for can_update_now in [true, false] {
            let facts = WorktreeMenuFacts {
                stopped_update: Some(UpdateStop {
                    method: UpdateMethod::Rebase,
                    conflicts: 0,
                }),
                has_updatable_base: true,
                can_update_now,
                ..WorktreeMenuFacts::default()
            };

            let entries = worktree_menu_entries(facts);

            let expected = [
                CopyBranch,
                Separator,
                AbortUpdate {
                    method: UpdateMethod::Rebase,
                    is_enabled: can_update_now,
                },
                Separator,
                NewShellTab { is_enabled: true },
            ];
            assert!(entries.ends_with(&expected), "{entries:?}");
        }
    }

    #[test]
    fn a_stop_with_conflicts_offers_to_send_them_above_its_abort() {
        for can_update_now in [true, false] {
            let facts = WorktreeMenuFacts {
                stopped_update: Some(UpdateStop {
                    method: UpdateMethod::Merge,
                    conflicts: 2,
                }),
                can_update_now,
                ..WorktreeMenuFacts::default()
            };

            let entries = worktree_menu_entries(facts);

            let is_enabled = can_update_now;
            let expected = [
                Separator,
                SendConflicts { is_enabled },
                AbortUpdate {
                    method: UpdateMethod::Merge,
                    is_enabled,
                },
                Separator,
                NewShellTab { is_enabled: true },
            ];
            assert!(entries.ends_with(&expected), "{entries:?}");
        }
    }

    #[test]
    fn a_busy_worktree_on_this_machine_greys_its_new_tabs_and_not_open_in_editor() {
        let facts = WorktreeMenuFacts {
            is_on_this_machine: true,
            has_stage: true,
            has_agent: true,
            ..WorktreeMenuFacts::default()
        };

        let entries = worktree_menu_entries(facts);

        assert!(entries.contains(&OpenInEditor));
        for greyed in [
            NewShellTab { is_enabled: false },
            NewAgentTab { is_enabled: false },
        ] {
            assert!(entries.contains(&greyed), "{greyed:?}");
        }
    }

    #[test]
    fn a_renamed_hidden_busy_worktree_with_a_state_offers_its_name_back_show_and_clear() {
        let facts = WorktreeMenuFacts {
            can_auto_rename: true,
            has_custom_name: true,
            is_hideable: true,
            is_hidden: true,
            has_stage: true,
            has_agent: true,
            has_state: true,
            is_removable: true,
            ..WorktreeMenuFacts::default()
        };
        assert_eq!(
            worktree_menu_entries(facts),
            [
                Rename,
                AutoRename { is_enabled: true },
                UseBranchName,
                Show,
                Separator,
                CopyPath,
                CopyBranch,
                Separator,
                NewShellTab { is_enabled: false },
                NewAgentTab { is_enabled: false },
                Separator,
                ClearStatus,
                Separator,
                Remove { is_enabled: false },
            ]
        );
    }
}
