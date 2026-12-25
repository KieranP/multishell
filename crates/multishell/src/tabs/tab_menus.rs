//! The strip's two menus: New Tab's, a shell then each agent found, and a
//! tab's own on a right click. See docs/design/tabs-and-groups/tab-strip.md.

use gpui::{AnyElement, Context, Pixels, Point, div, prelude::*};
use multishell_core::model::tabs::{GroupId, TabId, TabRef, TerminalTab};
use multishell_core::shared::layout::TabPlacement;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuAction, MenuPlacement, ViewAction, context_menu,
    dismissing,
};

use super::tab_area::TabArea;
use crate::agent_launch::{find_agents_if_unanswered, new_agent_tab_label, new_tab_agents_of};
use crate::agents::{PaneMark, pane_mark};
use crate::file_actions::file_menu_items;
use crate::hosts::host_of_worktree;
use crate::words::t;
use crate::workspace_state::{change_if_changed, saved_workspace};

/// Which of the strip's menus is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum OpenTabMenu {
    NewTab(GroupId),
    Tab { tab: TabId, at: Point<Pixels> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabMenuEntry {
    Rename,
    UseShellTitle,
    ClearStatus,
    MoveToNewGroup { is_enabled: bool },
    Close,
    Separator,
}

/// Use Shell Title only over a name of the user's, Clear Status
/// only with a state, and a group of its own only for a tab with neighbours.
fn tab_menu_entries(
    has_custom_title: bool,
    has_state: bool,
    tabs_in_group: usize,
) -> Vec<TabMenuEntry> {
    let mut entries = vec![TabMenuEntry::Rename];
    if has_custom_title {
        entries.push(TabMenuEntry::UseShellTitle);
    }
    if has_state {
        entries.extend([TabMenuEntry::Separator, TabMenuEntry::ClearStatus]);
    }
    entries.push(TabMenuEntry::Separator);
    entries.extend(move_and_close_entries(tabs_in_group));
    entries
}

/// A file or All changes tab keeps its name and runs nothing, so it offers
/// no rename and no status to clear.
fn move_and_close_entries(tabs_in_group: usize) -> Vec<TabMenuEntry> {
    vec![
        TabMenuEntry::MoveToNewGroup {
            is_enabled: tabs_in_group > 1,
        },
        TabMenuEntry::Separator,
        TabMenuEntry::Close,
    ]
}

impl TabArea {
    pub(super) fn open_menu(&mut self, menu: OpenTabMenu, cx: &mut Context<TabArea>) {
        if matches!(menu, OpenTabMenu::NewTab(_))
            && let Some(host) = host_of_worktree(self.worktree(), cx)
        {
            let host = host.remote_name().map(str::to_owned);
            find_agents_if_unanswered(host.as_deref(), cx);
        }
        self.menu = Some(menu);
        cx.notify();
    }

    /// A second press on the button that opened it closes it.
    pub(super) fn toggle_menu(&mut self, menu: OpenTabMenu, cx: &mut Context<TabArea>) {
        if self.menu == Some(menu) {
            self.close_menu(cx);
        } else {
            self.open_menu(menu, cx);
        }
    }

    fn close_menu(&mut self, cx: &mut Context<TabArea>) {
        self.menu = None;
        cx.notify();
    }

    /// Under the New Tab button while it is open: each item opens in `group`.
    pub(super) fn new_tab_menu(
        &self,
        group: GroupId,
        cx: &mut Context<TabArea>,
    ) -> Option<AnyElement> {
        if self.menu != Some(OpenTabMenu::NewTab(group)) {
            return None;
        }
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let colors = ContextMenuColors::of(theme);
        let worktree = self.worktree().clone();
        let agents = new_tab_agents_of(&worktree, cx);
        let mark_size = metrics.secondary();
        let shell = MenuAction::new(
            t!("menu-new-shell-tab"),
            cx.listener(move |area, _, window, cx| {
                area.close_menu(cx);
                area.open_tab(Some(group), cx);
                area.take_keyboard(window, cx);
            }),
        )
        .with_mark(pane_mark(PaneMark::Shell, mark_size, colors.text, theme))
        .into();
        let agent_items = agents.into_iter().map(|id| {
            let mark = pane_mark(PaneMark::Agent(&id), mark_size, colors.text, theme);
            let label = new_agent_tab_label(&id);
            MenuAction::new(
                label,
                cx.listener(move |area, _, window, cx| {
                    area.close_menu(cx);
                    area.open_agent_tab(Some(group), &id, window, cx);
                }),
            )
            .with_mark(mark)
            .into()
        });
        let items = std::iter::once(shell).chain(agent_items).collect();
        let dismiss = dismissing(
            OpenTabMenu::NewTab(group),
            |area: &mut TabArea| &mut area.menu,
            cx,
        );
        Some(
            div()
                .absolute()
                .top_full()
                .left_0()
                .child(context_menu(
                    MenuPlacement::InPlace,
                    items,
                    colors,
                    metrics.body_size(),
                    dismiss,
                ))
                .into_any_element(),
        )
    }

    /// A right-clicked tab's menu, where the click was.
    pub(super) fn tab_menu(&self, cx: &mut Context<TabArea>) -> Option<AnyElement> {
        let OpenTabMenu::Tab { tab: id, at } = self.menu? else {
            return None;
        };
        let items = self.tab_menu_items(id, cx)?;
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let dismiss = dismissing(
            OpenTabMenu::Tab { tab: id, at },
            |area: &mut TabArea| &mut area.menu,
            cx,
        );
        Some(context_menu(
            MenuPlacement::At(at),
            items,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismiss,
        ))
    }

    fn tab_menu_items(&self, id: TabId, cx: &mut Context<TabArea>) -> Option<Vec<ContextMenuItem>> {
        let workspace = saved_workspace(cx)?;
        let tab = workspace.tab_ref(id)?;
        let group = tab.group_id();
        let tabs_in_group = workspace.tabs_in_group(group).len();
        let terminal = match tab {
            TabRef::Terminal(tab) => Some(tab.clone()),
            TabRef::File(_) | TabRef::AllChanges(_) => None,
        };
        let entries = match &terminal {
            Some(tab) => {
                let has_state = self.tab_state(tab, cx).is_some();
                tab_menu_entries(tab.custom_title.is_some(), has_state, tabs_in_group)
            }
            None => move_and_close_entries(tabs_in_group),
        };
        let mut items = match tab {
            TabRef::File(file) => {
                let mut items = file_menu_items(
                    &file.worktree_id,
                    &file.path,
                    |area: &mut TabArea| &mut area.menu,
                    cx,
                )?;
                items.push(ContextMenuItem::Separator);
                items
            }
            TabRef::Terminal(_) | TabRef::AllChanges(_) => Vec::new(),
        };
        items.extend(
            entries
                .into_iter()
                .map(|entry| self.tab_menu_item(entry, id, group, terminal.as_ref(), cx)),
        );
        Some(items)
    }

    fn tab_menu_item(
        &self,
        entry: TabMenuEntry,
        id: TabId,
        group: GroupId,
        terminal: Option<&TerminalTab>,
        cx: &mut Context<TabArea>,
    ) -> ContextMenuItem {
        let is_shown =
            saved_workspace(cx).is_some_and(|workspace| workspace.is_shown_in_group(id, group));
        let item = |label: String, act: ViewAction<TabArea>| {
            ContextMenuItem::new(
                label,
                cx.listener(move |area, _, window, cx| {
                    area.close_menu(cx);
                    act(area, window, cx);
                }),
            )
        };
        match entry {
            TabMenuEntry::Separator => ContextMenuItem::Separator,
            TabMenuEntry::Rename => {
                let tab = terminal.cloned();
                item(
                    t!("action-rename"),
                    Box::new(move |area, window, cx| {
                        if let Some(tab) = &tab {
                            area.begin_renaming(tab, is_shown, window, cx);
                        }
                    }),
                )
            }
            TabMenuEntry::UseShellTitle => item(
                t!("tab-use-shell-title"),
                Box::new(move |area, window, cx| {
                    area.rename_from_outside(id, None, window, cx);
                }),
            ),
            TabMenuEntry::ClearStatus => {
                let tab = terminal.cloned();
                item(
                    t!("action-clear-status"),
                    Box::new(move |area, _, cx| {
                        if let Some(tab) = &tab {
                            area.clear_state(tab, cx);
                        }
                    }),
                )
            }
            TabMenuEntry::MoveToNewGroup { is_enabled } => item(
                t!("tab-move-to-new-group"),
                Box::new(move |area, window, cx| {
                    change_if_changed(cx, |store| {
                        store
                            .move_tab_to_new_group(id, TabPlacement::After, group)
                            .is_some()
                    });
                    area.take_keyboard(window, cx);
                }),
            )
            .disabled(!is_enabled),
            TabMenuEntry::Close => item(
                t!("tab-close"),
                Box::new(move |area, window, cx| area.close_tab(id, window, cx)),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use multishell_core::model::worktree::{Worktree, WorktreeId};
    use multishell_core::store::{StateFile, WorkspaceStore};
    use tempfile::TempDir;

    use super::*;
    use crate::file_actions::reveal_in_file_browser_label;
    use crate::tabs::open_panes::OpenPanes;

    const REPOSITORY: &str = "/repos/demo";

    fn store_on(host: Option<&str>) -> (TempDir, WorkspaceStore) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = &ProjectId::new(REPOSITORY);
        store.add_project(repository, host);
        let worktree = Worktree::new(repository, repository.clone(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
        (folder, store)
    }

    fn area_over(store: WorkspaceStore, cx: &mut TestAppContext) -> Entity<TabArea> {
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            let panes = cx.new(|_| OpenPanes::default());
            cx.new(|cx| TabArea::new(WorktreeId::new(REPOSITORY), panes, cx))
        })
    }

    fn items(
        area: &Entity<TabArea>,
        tab: TabId,
        cx: &mut VisualTestContext,
    ) -> Vec<ContextMenuItem> {
        area.update(cx, |area, cx| area.tab_menu_items(tab, cx).unwrap())
    }

    fn labels(items: &[ContextMenuItem]) -> Vec<Option<&str>> {
        items.iter().map(ContextMenuItem::label_for_test).collect()
    }

    fn click(items: &[ContextMenuItem], label: &str, cx: &mut VisualTestContext) {
        let item = items
            .iter()
            .find(|item| item.label_for_test() == Some(label))
            .unwrap();
        cx.update(|window, cx| item.click_for_test(window, cx));
    }

    #[test]
    fn a_file_tabs_menu_opens_and_reveals_its_file_and_copies_its_absolute_path() {
        let (_folder, mut store) = store_on(None);
        let tab = store
            .open_file_tab("src/main.rs", &WorktreeId::new(REPOSITORY))
            .unwrap();
        let mut cx = TestAppContext::single();
        let area = area_over(store, &mut cx);
        let cx = cx.add_empty_window();
        let reveal = reveal_in_file_browser_label();

        let items = items(&area, tab.id, cx);
        assert_eq!(
            labels(&items),
            [
                Some("Open in Editor"),
                Some(reveal.as_str()),
                None,
                Some("Copy Path"),
                None,
                Some("Move to New Group"),
                None,
                Some("Close Tab"),
            ]
        );
        area.update(cx, |area, _| {
            area.menu = Some(OpenTabMenu::NewTab(tab.group_id))
        });
        click(&items, "Open in Editor", cx);
        click(&items, &reveal, cx);
        click(&items, "Copy Path", cx);

        assert!(area.read_with(cx, |area, _| area.menu.is_none()));
        assert_eq!(
            cx.update(|_, cx| multishell_platform::text_editor_opens_for_test(cx)),
            [PathBuf::from("/repos/demo/src/main.rs")]
        );
        assert_eq!(
            cx.update(|_, cx| multishell_platform::revealed_paths_for_test(cx)),
            [PathBuf::from("/repos/demo/src/main.rs")]
        );
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("/repos/demo/src/main.rs"));
    }

    #[test]
    fn a_remote_file_tabs_menu_copies_its_path_but_has_nothing_to_open_or_reveal() {
        let (_folder, mut store) = store_on(Some("build-box"));
        let tab = store
            .open_file_tab("src/main.rs", &WorktreeId::new(REPOSITORY))
            .unwrap();
        let mut cx = TestAppContext::single();
        let area = area_over(store, &mut cx);
        let cx = cx.add_empty_window();

        assert_eq!(
            labels(&items(&area, tab.id, cx)),
            [
                Some("Copy Path"),
                None,
                Some("Move to New Group"),
                None,
                Some("Close Tab"),
            ]
        );
    }

    #[test]
    fn an_all_changes_tabs_menu_has_no_file_to_act_on() {
        let (_folder, mut store) = store_on(None);
        let tab = store
            .open_all_changes_tab(&WorktreeId::new(REPOSITORY))
            .unwrap();
        let mut cx = TestAppContext::single();
        let area = area_over(store, &mut cx);
        let cx = cx.add_empty_window();

        assert_eq!(
            labels(&items(&area, tab.id, cx)),
            [Some("Move to New Group"), None, Some("Close Tab")]
        );
    }

    #[test]
    fn a_tab_with_no_name_of_its_own_offers_only_move_and_close() {
        assert_eq!(
            move_and_close_entries(2),
            [
                TabMenuEntry::MoveToNewGroup { is_enabled: true },
                TabMenuEntry::Separator,
                TabMenuEntry::Close,
            ]
        );
    }

    #[test]
    fn a_plain_tab_alone_in_its_group_offers_rename_and_close_with_move_dimmed() {
        assert_eq!(
            tab_menu_entries(false, false, 1),
            [
                TabMenuEntry::Rename,
                TabMenuEntry::Separator,
                TabMenuEntry::MoveToNewGroup { is_enabled: false },
                TabMenuEntry::Separator,
                TabMenuEntry::Close,
            ]
        );
    }

    #[test]
    fn a_named_tab_with_a_state_and_neighbours_offers_every_item() {
        assert_eq!(
            tab_menu_entries(true, true, 2),
            [
                TabMenuEntry::Rename,
                TabMenuEntry::UseShellTitle,
                TabMenuEntry::Separator,
                TabMenuEntry::ClearStatus,
                TabMenuEntry::Separator,
                TabMenuEntry::MoveToNewGroup { is_enabled: true },
                TabMenuEntry::Separator,
                TabMenuEntry::Close,
            ]
        );
    }
}
