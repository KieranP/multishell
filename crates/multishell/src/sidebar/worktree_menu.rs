//! A worktree row's context menu, and the name field its Rename opens in
//! place of the row's names. See Docs/design/worktrees/sidebar.md.

use gpui::{App, ClipboardItem, Context, Entity, Focusable, Subscription, Window, prelude::*};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::worktrees::UpdateMethod;

use super::{Sidebar, SidebarEvent, field_colors, show_worktree};
use crate::agent_launch::{open_preferred_agent_tab, preferred_agent};
use crate::appearance::Appearance;
use crate::components::context_menu::{ContextMenuItem, ViewAction};
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::editor_launch::open_worktree_in_editor;
use crate::file_actions::copy_path;
use crate::handoff::recipients::{ListedRecipient, handoff_recipients};
use crate::platform;
use crate::projects;
use crate::services::{self, PullRequestOffer};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{self, UpdateStop};

/// The row whose names a field stands in for.
pub(super) struct WorktreeNaming {
    pub(super) worktree: WorktreeId,
    pub(super) field: Entity<TextField>,
    _events: Subscription,
}

/// What a worktree's menu offers, as Swift's did, the separators included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorktreeMenuEntry {
    Rename,
    AutoRename {
        is_enabled: bool,
    },
    UseBranchName,
    Hide,
    Show,
    OpenInEditor {
        is_enabled: bool,
    },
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
    is_busy: bool,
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
        entries.push(OpenInEditor {
            is_enabled: !facts.is_busy,
        });
        entries.push(RevealInFileBrowser);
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
            [UpdateMethod::Merge, UpdateMethod::Rebase]
                .map(|method| UpdateFromBase { method, is_enabled }),
        );
        entries.push(Separator);
    }
    entries.push(NewShellTab {
        is_enabled: !facts.is_busy,
    });
    if facts.has_agent {
        entries.push(NewAgentTab {
            is_enabled: !facts.is_busy,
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
    /// For every menu that acts on a worktree: its row's, the detail header's
    /// and a board card's. `sidebar` is this view, where Rename opens its field.
    pub(crate) fn worktree_menu_items(
        &self,
        sidebar: &Entity<Sidebar>,
        id: &WorktreeId,
        cx: &App,
    ) -> Option<Vec<ContextMenuItem>> {
        let workspace = saved_workspace(cx)?;
        let worktree = workspace.worktree(id)?;
        let tabs = self.worktree_tabs.get(id).copied().unwrap_or_default();
        let base = worktrees::updatable_base(worktree, cx).map(|base| base.short_name.as_str());
        let facts = WorktreeMenuFacts {
            can_auto_rename: worktrees::can_auto_rename(id, cx),
            has_custom_name: workspace.custom_worktree_names.contains_key(id),
            is_hideable: worktree.is_hideable(),
            is_hidden: workspace.hidden_worktree_ids.contains(id),
            is_on_this_machine: crate::hosts::host_of_project(&worktree.project_id, cx).is_none(),
            pull_request: services::pull_request_offer(worktree, cx),
            has_ci_run: services::marks_of(worktree, cx).ci_run.is_some(),
            stopped_update: worktrees::update_stop(id, cx),
            has_updatable_base: base.is_some(),
            can_update_now: worktrees::can_update(id, cx),
            is_busy: worktrees::stage_of(id, cx).is_some(),
            has_agent: preferred_agent(id, cx).is_some(),
            has_state: tabs.state.is_some(),
            is_removable: worktree.is_removable(),
            can_remove_now: worktrees::can_remove(worktree, cx),
        };
        let has_conflicts = facts.stopped_update.is_some_and(|stop| stop.conflicts > 0);
        let menu = WorktreeMenu {
            sidebar,
            id,
            branch: worktree.name(),
            base: base.unwrap_or_default(),
            live_terminals: tabs.terminal_count,
            recipients: match has_conflicts {
                true => handoff_recipients(id, self.panes.read(cx), cx),
                false => Vec::new(),
            },
            has_agent: facts.has_agent,
        };
        let entries = worktree_menu_entries(facts).into_iter();
        Some(entries.map(|entry| menu.item(entry)).collect())
    }

    /// The row's names swap for a field holding its custom name, empty for none.
    /// Another view's menu may ask it of a row out of sight.
    pub(super) fn begin_naming(
        &mut self,
        id: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        if let Some(project) = saved_workspace(cx)
            .and_then(|workspace| workspace.worktree(id))
            .map(|worktree| worktree.project_id.clone())
        {
            projects::set_expanded(&project, true, cx);
        }
        self.reveal(id, cx);
        let initial = saved_workspace(cx)
            .and_then(|workspace| workspace.custom_worktree_names.get(id).cloned())
            .unwrap_or_default();
        let colors = field_colors(cx.global::<Appearance>().theme);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_text(&initial)
                .with_placeholder(t!("sidebar-name-prompt").into())
                .commits_when_left()
        });
        window.focus(&field.focus_handle(cx), cx);
        let worktree = id.clone();
        let events = cx.subscribe_in(&field, window, move |sidebar, _, event, _, cx| {
            sidebar.end_naming(&worktree, event, cx);
        });
        worktrees::set_name_field_open(Some(id), cx);
        self.naming = Some(WorktreeNaming {
            worktree: id.clone(),
            field,
            _events: events,
        });
        cx.notify();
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
        if workspace.hidden_worktree_ids.contains(id) == is_hidden {
            return;
        }
        let project = workspace.worktree(id).map(|it| it.project_id.clone());
        let is_first_hidden = project.as_ref().is_some_and(|project| {
            !workspace
                .worktrees_of(project)
                .any(|it| workspace.hidden_worktree_ids.contains(it.id()))
        });
        if is_hidden && self.naming.as_ref().map(|it| &it.worktree) == Some(id) {
            self.naming = None;
            worktrees::set_name_field_open(None, cx);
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

    /// The name field's Escape, where one is open.
    pub(crate) fn cancel_naming(&mut self, cx: &mut Context<Sidebar>) {
        if let Some(id) = self.worktree_being_named().cloned() {
            self.end_naming(&id, &TextFieldEvent::Cancel, cx);
        }
    }

    /// An empty name clears the custom one. Ignored once the edit has ended,
    /// so the blur an Escape causes does not commit what it threw away.
    fn end_naming(&mut self, id: &WorktreeId, event: &TextFieldEvent, cx: &mut Context<Sidebar>) {
        if matches!(event, TextFieldEvent::Changed(_))
            || self.naming.as_ref().map(|it| &it.worktree) != Some(id)
        {
            return;
        }
        self.naming = None;
        worktrees::set_name_field_open(None, cx);
        if let TextFieldEvent::Commit(name) = event {
            change(cx, |store| store.set_custom_name(id, Some(name)));
        }
        cx.notify();
    }
}

/// What a worktree's menu items say and act on.
struct WorktreeMenu<'a> {
    sidebar: &'a Entity<Sidebar>,
    id: &'a WorktreeId,
    branch: String,
    base: &'a str,
    live_terminals: usize,
    /// The agents its conflicts can go to, read only where it has some.
    recipients: Vec<ListedRecipient>,
    has_agent: bool,
}

impl WorktreeMenu<'_> {
    fn action(&self, label: String, act: ViewAction<Sidebar>) -> ContextMenuItem {
        let sidebar = self.sidebar.clone();
        ContextMenuItem::new(label, move |_, window, cx| {
            sidebar.update(cx, |sidebar, cx| {
                sidebar.menu = None;
                act(sidebar, window, cx);
                cx.notify();
            });
        })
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
        let worktree = self.id.clone();
        let new_tab = self.action(
            t!("menu-new-agent-tab"),
            Box::new(move |_, _, cx| worktrees::send_conflicts_to_new_agent_tab(&worktree, cx)),
        );
        items.push(new_tab.disabled(!self.has_agent));
        ContextMenuItem::submenu(t!("action-send-conflicts-to"), items)
    }

    fn item(&self, entry: WorktreeMenuEntry) -> ContextMenuItem {
        let id = self.id.clone();
        let item = |label, act| self.action(label, act);
        match entry {
            WorktreeMenuEntry::Separator => ContextMenuItem::Separator,
            WorktreeMenuEntry::SendConflicts { is_enabled } => {
                self.send_conflicts_submenu().disabled(!is_enabled)
            }
            WorktreeMenuEntry::Rename => item(
                t!("action-rename"),
                Box::new(move |sidebar, window, cx| sidebar.begin_naming(&id, window, cx)),
            ),
            WorktreeMenuEntry::AutoRename { is_enabled } => item(
                t!("action-auto-rename"),
                Box::new(move |_, _, cx| {
                    worktrees::auto_rename(&id, cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::UseBranchName => item(
                t!("action-use-branch-name"),
                Box::new(move |_, _, cx| {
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
            WorktreeMenuEntry::OpenInEditor { is_enabled } => item(
                t!("action-open-in-editor"),
                Box::new(move |_, _, cx| open_worktree_in_editor(&id, cx)),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::RevealInFileBrowser => item(
                platform::reveal_in_file_browser_label(),
                Box::new(move |_, _, cx| platform::reveal_in_file_browser(&id, cx)),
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
                        cx.write_to_clipboard(ClipboardItem::new_string(branch.clone()));
                    }),
                )
            }
            WorktreeMenuEntry::OpenPullRequest { number } => item(
                t!("action-open-pull-request", number = number.to_string()),
                Box::new(move |_, _, cx| services::open_pull_request(&id, cx)),
            ),
            WorktreeMenuEntry::CreatePullRequest { is_enabled } => item(
                t!("action-create-pull-request"),
                Box::new(move |_, window, cx| {
                    services::create_pull_request(&id, window.window_handle(), cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::OpenCiRun => item(
                t!(
                    "action-open-ci",
                    service = services::service_name(ServiceIntegration::CircleCi)
                ),
                Box::new(move |_, _, cx| services::open_ci_run(&id, cx)),
            ),
            WorktreeMenuEntry::UpdateFromBase { method, is_enabled } => item(
                match method {
                    UpdateMethod::Merge => t!("action-merge-from-base", base = self.base),
                    UpdateMethod::Rebase => t!("action-rebase-onto-base", base = self.base),
                },
                Box::new(move |_, window, cx| {
                    worktrees::ask_to_update(&id, method, window.window_handle(), cx);
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::AbortUpdate { method, is_enabled } => item(
                worktrees::abort_label(method),
                Box::new(move |_, window, cx| {
                    worktrees::ask_to_abort(&id, method, window.window_handle(), cx);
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
                    if show_worktree(&id, cx) {
                        open_preferred_agent_tab(&id, cx);
                    }
                }),
            )
            .disabled(!is_enabled),
            WorktreeMenuEntry::ClearStatus => item(
                t!("action-clear-status"),
                Box::new(move |_, _, cx| cx.emit(SidebarEvent::ClearWorktreeState(id.clone()))),
            ),
            WorktreeMenuEntry::Remove { is_enabled } => {
                let live_terminals = self.live_terminals;
                item(
                    t!("menu-remove-worktree"),
                    Box::new(move |_, window, cx| {
                        worktrees::ask_to_remove(id.clone(), live_terminals, window, cx);
                    }),
                )
                .disabled(!is_enabled)
            }
        }
    }
}

/// Brings the worktree into view, past the board or a creation, with a new shell there.
fn open_shell_tab(worktree: &WorktreeId, cx: &mut App) {
    if show_worktree(worktree, cx) {
        change(cx, |store| store.open_tab(worktree, None, None));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;
    use crate::agents;
    use WorktreeMenuEntry::*;

    #[test]
    fn the_menus_new_shell_tab_takes_the_board_down_to_show_its_tab() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new("/repos/demo");
        store.add_project(repository, None);
        let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
        let cx = TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            agents::set_board_shown(true, cx);
            open_shell_tab(&repository.to_path_buf(), cx);
        });

        cx.update(|cx| {
            assert!(!agents::is_board_shown(cx));
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.tabs_in(repository).count(), 1);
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
                OpenInEditor { is_enabled: true },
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
    fn a_busy_worktree_on_this_machine_greys_open_in_editor_and_its_new_tabs() {
        let facts = WorktreeMenuFacts {
            is_on_this_machine: true,
            is_busy: true,
            has_agent: true,
            ..WorktreeMenuFacts::default()
        };

        let entries = worktree_menu_entries(facts);

        for greyed in [
            OpenInEditor { is_enabled: false },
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
            is_busy: true,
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
