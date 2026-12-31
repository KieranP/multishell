//! Turning to a worktree, and the first tab it is then owed where the settings open one.

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::store::WorkspaceStore;

use super::folder_check::require_folder;
use crate::detail_cover::uncover_detail;
use crate::shared_settings::turned_to_selected_worktree;
use crate::workspace::return_keyboard_to_tabs;
use crate::workspace_state::change;

#[derive(Default)]
struct OwedFirstTab(Option<WorktreeId>);

impl Global for OwedFirstTab {}

/// The user turned to the worktree, selected already or not. Not called where a create
/// selects one, which asks a setting of its own, nor where the caller opens a tab there.
pub(crate) fn owe_first_tab(worktree: &WorktreeId, cx: &mut App) {
    cx.set_global(OwedFirstTab(Some(worktree.clone())));
}

/// Owed once, as the window settles, a stage running there or not.
pub(crate) fn take_owed_first_tab(cx: &mut App) -> Option<WorktreeId> {
    if !cx.has_global::<OwedFirstTab>() {
        return None;
    }
    cx.global_mut::<OwedFirstTab>().0.take()
}

/// Selects the worktree with its tabs in view, the board taken down,
/// and a first tab where the settings open one; `false` where its folder is refused.
pub(crate) fn select_or_alert(worktree: &WorktreeId, cx: &mut App) -> bool {
    let is_selected = select_or_alert_with_no_first_tab(worktree, cx);
    if is_selected {
        owe_first_tab(worktree, cx);
    }
    is_selected
}

/// The same for a caller about to open a tab of its own there. Either way the tab in front
/// has the keyboard after, whatever field had it.
pub(crate) fn select_or_alert_with_no_first_tab(worktree: &WorktreeId, cx: &mut App) -> bool {
    if !require_folder(worktree, cx) {
        return false;
    }
    select_in_view(worktree, cx);
    return_keyboard_to_tabs(cx);
    true
}

/// Past the board, its folder just asked about, and with no first tab.
pub(crate) fn select_in_view(worktree: &WorktreeId, cx: &mut App) {
    select_in_view_and(worktree, |_| {}, cx);
}

/// The same, `then` in the one change that selects it.
pub(crate) fn select_in_view_and(
    worktree: &WorktreeId,
    then: impl FnOnce(&mut WorkspaceStore),
    cx: &mut App,
) {
    uncover_detail(cx);
    change(cx, |store| {
        store.select_worktree(Some(worktree));
        then(store);
    });
    turned_to_selected_worktree(cx);
}
