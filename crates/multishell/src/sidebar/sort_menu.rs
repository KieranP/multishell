//! The menu behind the sort glyph beside Projects: the global worktree order
//! and active-at-the-top. A project's override stays in its settings; see
//! Docs/design/worktrees/sidebar.md.

use gpui::{AnyElement, Context, Hsla, div, prelude::*, px, svg};
use multishell_core::model::settings::WorktreeSortOrder;

use super::Sidebar;
use crate::components::context_menu::ContextMenuItem;
use crate::icons::Icon;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortMenuEntry {
    Order {
        order: WorktreeSortOrder,
        is_chosen: bool,
    },
    Separator,
    ActiveFirst {
        is_on: bool,
    },
}

/// Every order, the chosen one checked, then the toggle, as Swift's inline
/// picker and toggle drew them.
fn sort_menu_entries(chosen: WorktreeSortOrder, shows_active_first: bool) -> Vec<SortMenuEntry> {
    let orders = WorktreeSortOrder::ALL.map(|order| SortMenuEntry::Order {
        order,
        is_chosen: order == chosen,
    });
    let mut entries = orders.to_vec();
    entries.push(SortMenuEntry::Separator);
    entries.push(SortMenuEntry::ActiveFirst {
        is_on: shows_active_first,
    });
    entries
}

pub(crate) fn order_name(order: WorktreeSortOrder) -> String {
    match order {
        WorktreeSortOrder::Alphabetical => t!("sort-alphabetical"),
        WorktreeSortOrder::CreatedNewestFirst => t!("sort-created-newest-first"),
        WorktreeSortOrder::CreatedOldestFirst => t!("sort-created-oldest-first"),
        WorktreeSortOrder::CommittedNewestFirst => t!("sort-committed-newest-first"),
        WorktreeSortOrder::CommittedOldestFirst => t!("sort-committed-oldest-first"),
    }
}

impl Sidebar {
    pub(super) fn sort_menu_items(
        &self,
        mark_color: Hsla,
        mark_size: f32,
        cx: &Context<Sidebar>,
    ) -> Vec<ContextMenuItem> {
        let (chosen, shows_active_first) = saved_workspace(cx)
            .map(|it| (it.worktree_sort_order, it.shows_active_worktrees_first))
            .unwrap_or_default();
        let check = |is_checked: bool| -> AnyElement {
            match is_checked {
                true => svg()
                    .path(Icon::Checkmark.path())
                    .size(px(mark_size))
                    .text_color(mark_color)
                    .into_any_element(),
                false => div().into_any_element(),
            }
        };
        sort_menu_entries(chosen, shows_active_first)
            .into_iter()
            .map(|entry| match entry {
                SortMenuEntry::Separator => ContextMenuItem::Separator,
                SortMenuEntry::Order { order, is_chosen } => ContextMenuItem::new(
                    order_name(order),
                    cx.listener(move |sidebar, _, _, cx| {
                        sidebar.sort_menu = None;
                        change(cx, |store| store.set_worktree_sort_order(order));
                        cx.notify();
                    }),
                )
                .with_mark(check(is_chosen)),
                SortMenuEntry::ActiveFirst { is_on } => ContextMenuItem::new(
                    t!("worktrees-active-first"),
                    cx.listener(move |sidebar, _, _, cx| {
                        sidebar.sort_menu = None;
                        change(cx, |store| store.set_shows_active_worktrees_first(!is_on));
                        cx.notify();
                    }),
                )
                .with_mark(check(is_on)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sort_menu_checks_the_chosen_order_and_then_offers_active_at_the_top() {
        let entries = sort_menu_entries(WorktreeSortOrder::CreatedNewestFirst, true);
        let chosen: Vec<WorktreeSortOrder> = entries
            .iter()
            .filter_map(|entry| match entry {
                SortMenuEntry::Order {
                    order,
                    is_chosen: true,
                } => Some(*order),
                _ => None,
            })
            .collect();
        assert_eq!(chosen, [WorktreeSortOrder::CreatedNewestFirst]);
        assert_eq!(entries.len(), WorktreeSortOrder::ALL.len() + 2);
        assert_eq!(
            entries[entries.len() - 2..],
            [
                SortMenuEntry::Separator,
                SortMenuEntry::ActiveFirst { is_on: true }
            ]
        );
    }
}
