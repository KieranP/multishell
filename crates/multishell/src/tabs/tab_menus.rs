//! The strip's two menus: New Tab's, a shell then each agent found, and a
//! tab's own on a right click. See Docs/design/tabs-and-groups/tab-strip.md.

use gpui::{AnyElement, Context, Pixels, Point, div, prelude::*};
use multishell_core::model::tabs::{GroupId, TabId, TabRef, TerminalTab};
use multishell_core::shared::layout::TabPlacement;

use super::tab_area::TabArea;
use crate::agent_launch::{
    agents_of_worktree, new_agent_tab_label, new_tab_agent_ids, open_agent_tab,
};
use crate::agents::pane_mark;
use crate::appearance::Appearance;
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, ViewAction, context_menu, dismissing,
};
use crate::words::t;
use crate::workspace_state::{change, change_if_changed, saved_workspace};
use crate::worktrees::require_folder;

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

/// As Swift's: Use Shell Title only over a name of the user's, Clear Status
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
        let custom_command = saved_workspace(cx)
            .map(|workspace| workspace.custom_agent_command.clone())
            .unwrap_or_default();
        let agents = new_tab_agent_ids(agents_of_worktree(&worktree, cx), &custom_command);
        let mark_size = metrics.secondary();
        let shell = ContextMenuItem::new(
            t!("menu-new-shell-tab"),
            cx.listener(move |area, _, _, cx| {
                area.close_menu(cx);
                area.open_tab(Some(group), cx);
            }),
        )
        .with_mark(pane_mark(None, mark_size, colors.text, theme));
        let agent_items = agents.into_iter().map(|id| {
            let mark = pane_mark(Some(&id), mark_size, colors.text, theme);
            let worktree = worktree.clone();
            let label = new_agent_tab_label(&id);
            ContextMenuItem::new(
                label,
                cx.listener(move |area, _, _, cx| {
                    area.close_menu(cx);
                    if require_folder(&worktree, cx) {
                        open_agent_tab(&worktree, Some(group), &id, None, cx);
                    }
                }),
            )
            .with_mark(mark)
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
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let items = entries
            .into_iter()
            .map(|entry| self.tab_menu_item(entry, id, group, terminal.as_ref(), cx))
            .collect();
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

    fn tab_menu_item(
        &self,
        entry: TabMenuEntry,
        id: TabId,
        group: GroupId,
        terminal: Option<&TerminalTab>,
        cx: &mut Context<TabArea>,
    ) -> ContextMenuItem {
        let is_shown = saved_workspace(cx)
            .and_then(|workspace| workspace.group(group))
            .is_some_and(|it| it.shown_tab_id == Some(id));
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
                Box::new(move |_, _, cx| {
                    change(cx, |store| store.set_custom_title(id, None));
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
                Box::new(move |_, _, cx| {
                    change_if_changed(cx, |store| {
                        store
                            .move_tab_to_new_group(id, TabPlacement::After, group)
                            .is_some()
                    });
                }),
            )
            .disabled(!is_enabled),
            TabMenuEntry::Close => item(
                t!("tab-close"),
                Box::new(move |area, _, cx| area.close_tab(id, cx)),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_tab_offers_only_move_and_close() {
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
