//! The views of a worktree's file and All changes tabs, made and dropped with them.

use std::collections::hash_map::Entry;

use gpui::{
    AnyElement, App, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Window, prelude::*,
};
use multishell_core::model::tabs::{AllChangesScroll, FileTabScroll, TabId, TabRef};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::tab_area::TabArea;
use crate::files::{AllChangesTab, BarRefusal, FileTab, HostsReviewCards, LitFileMoved};
use crate::find::{FindBarReport, HasFindBar};
use crate::workspace_state::saved_workspace;

/// The view a tab area holds for a file or All changes tab.
#[derive(Clone)]
pub(crate) enum FileTabView {
    File(Entity<FileTab>),
    AllChanges(Entity<AllChangesTab>),
}

/// What a tab's view starts from.
enum SavedContents {
    File {
        path: String,
        scroll: Option<FileTabScroll>,
    },
    AllChanges {
        scroll: Option<AllChangesScroll>,
    },
}

impl TabArea {
    /// A view for each of the worktree's file and All changes tabs, read while it is
    /// in front of its group in the worktree shown.
    pub(crate) fn settle_file_views(&mut self, cx: &mut Context<TabArea>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let is_selected = workspace.selected_worktree_id.as_ref() == Some(&self.worktree);
        let tabs: Vec<(TabId, SavedContents, bool)> = workspace
            .tabs_in_strip_order(&self.worktree)
            .filter_map(|tab| {
                let contents = SavedContents::of(tab)?;
                let is_shown = workspace.is_shown_in_group(tab.id(), tab.group_id());
                Some((tab.id(), contents, is_selected && is_shown))
            })
            .collect();
        self.file_views
            .retain(|id, _| tabs.iter().any(|(tab, _, _)| tab == id));
        for (id, contents, is_in_front) in tabs {
            let view = match self.file_views.entry(id) {
                Entry::Occupied(view) => view.get().clone(),
                Entry::Vacant(place) => {
                    let view = contents.view(id, &self.worktree, cx);
                    place.insert(view).clone()
                }
            };
            view.set_in_front(is_in_front, cx);
        }
    }

    pub(crate) fn file_view(&self, id: TabId) -> Option<&FileTabView> {
        self.file_views.get(&id)
    }

    pub(crate) fn file_tab(&self, id: TabId) -> Option<&Entity<FileTab>> {
        match self.file_view(id)? {
            FileTabView::File(view) => Some(view),
            FileTabView::AllChanges(_) => None,
        }
    }

    pub(crate) fn all_changes_tab(&self, id: TabId) -> Option<&Entity<AllChangesTab>> {
        match self.file_view(id)? {
            FileTabView::AllChanges(view) => Some(view),
            FileTabView::File(_) => None,
        }
    }

    /// What its file and All changes tabs keep of the files they show.
    pub(crate) fn file_content_memory(&self, cx: &App) -> u64 {
        self.file_views
            .values()
            .map(|view| view.content_memory(cx))
            .sum()
    }
}

impl SavedContents {
    fn of(tab: TabRef) -> Option<SavedContents> {
        match tab {
            TabRef::Terminal(_) => None,
            TabRef::File(tab) => Some(SavedContents::File {
                path: tab.path.clone(),
                scroll: tab.scroll,
            }),
            TabRef::AllChanges(tab) => Some(SavedContents::AllChanges {
                scroll: tab.scroll.clone(),
            }),
        }
    }

    fn view(self, id: TabId, worktree: &WorktreeId, cx: &mut Context<TabArea>) -> FileTabView {
        let worktree = worktree.clone();
        match self {
            SavedContents::File { path, scroll } => {
                FileTabView::File(cx.new(|cx| FileTab::new(id, worktree, path, scroll, cx)))
            }
            SavedContents::AllChanges { scroll } => {
                let view = cx.new(|cx| AllChangesTab::new(worktree, cx).left_at(scroll));
                // The workspace, observing the area, lights the tab's file in Changes.
                cx.subscribe(&view, |_, _, _: &LitFileMoved, cx| cx.notify())
                    .detach();
                FileTabView::AllChanges(view)
            }
        }
    }
}

impl FileTabView {
    pub(super) fn into_element(self) -> AnyElement {
        match self {
            FileTabView::File(view) => view.into_any_element(),
            FileTabView::AllChanges(view) => view.into_any_element(),
        }
    }

    pub(super) fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            FileTabView::File(view) => view.focus_handle(cx),
            FileTabView::AllChanges(view) => view.focus_handle(cx),
        }
    }

    fn set_in_front(&self, is_in_front: bool, cx: &mut App) {
        match self {
            FileTabView::File(view) => {
                view.update(cx, |view, cx| view.set_in_front(is_in_front, cx));
            }
            FileTabView::AllChanges(view) => {
                view.update(cx, |view, cx| view.set_in_front(is_in_front, cx));
            }
        }
    }

    pub(super) fn set_width(&self, width: f32, cx: &mut App) {
        match self {
            FileTabView::File(view) => view.update(cx, |view, _| view.set_width(width)),
            FileTabView::AllChanges(view) => view.update(cx, |view, _| view.set_width(width)),
        }
    }

    fn content_memory(&self, cx: &App) -> u64 {
        match self {
            FileTabView::File(view) => view.read(cx).content_memory(),
            FileTabView::AllChanges(view) => view.read(cx).content_memory(),
        }
    }

    pub(super) fn holds_unsaved_text(&self, cx: &App) -> bool {
        match self {
            FileTabView::File(view) => view.read(cx).holds_unsaved_text(cx),
            FileTabView::AllChanges(view) => view.read(cx).holds_unsaved_text(cx),
        }
    }

    /// Where its rows are in the window.
    pub(crate) fn rows_on_screen(&self, cx: &App) -> Result<Bounds<Pixels>, BarRefusal> {
        match self {
            FileTabView::File(view) => view.read(cx).rows_on_screen(cx),
            FileTabView::AllChanges(view) => view.read(cx).rows_on_screen(),
        }
    }

    pub(super) fn takes_find(&self, cx: &App) -> bool {
        match self {
            FileTabView::File(view) => view.read(cx).takes_find(cx),
            FileTabView::AllChanges(_) => true,
        }
    }

    pub(crate) fn refusal_to_find(&self, cx: &App) -> Option<BarRefusal> {
        match self {
            FileTabView::File(view) => view.read(cx).refusal_to_find(cx),
            FileTabView::AllChanges(view) => view.read(cx).refusal_to_find(),
        }
    }

    /// `None` while the bar is down.
    pub(crate) fn find_bar_text(&self, cx: &App) -> Option<String> {
        match self {
            FileTabView::File(view) => view.read(cx).find_bar_text().map(str::to_owned),
            FileTabView::AllChanges(view) => view.read(cx).find_bar_text().map(str::to_owned),
        }
    }

    pub(crate) fn find_bar_report(&self, cx: &App) -> Option<FindBarReport> {
        match self {
            FileTabView::File(view) => view.read(cx).find_bar_report(cx),
            FileTabView::AllChanges(view) => view.read(cx).find_bar_report(),
        }
    }

    pub(super) fn open_find_on_selection(&self, window: &mut Window, cx: &mut App) {
        match self {
            FileTabView::File(view) => {
                view.update(cx, |view, cx| view.open_find_on_selection(window, cx));
            }
            FileTabView::AllChanges(view) => {
                view.update(cx, |view, cx| view.open_find_on_selection(window, cx));
            }
        }
    }

    pub(super) fn close_find(&self, window: &mut Window, cx: &mut App) {
        match self {
            FileTabView::File(view) => view.update(cx, |view, cx| view.close_find(window, cx)),
            FileTabView::AllChanges(view) => {
                view.update(cx, |view, cx| view.close_find(window, cx));
            }
        }
    }

    pub(super) fn step_find(&self, direction: CycleDirection, cx: &mut App) {
        match self {
            FileTabView::File(view) => view.update(cx, |view, cx| view.step_find(direction, cx)),
            FileTabView::AllChanges(view) => {
                view.update(cx, |view, cx| view.step_find(direction, cx));
            }
        }
    }

    pub(crate) fn step_change_unless_refused(
        &self,
        direction: CycleDirection,
        cx: &mut App,
    ) -> Option<BarRefusal> {
        let refusal = match self {
            FileTabView::File(view) => view.read(cx).refusal_to_step(direction, cx),
            FileTabView::AllChanges(view) => view.read(cx).refusal_to_step(direction),
        };
        if refusal.is_none() {
            match self {
                FileTabView::File(view) => {
                    view.update(cx, |view, cx| view.step_change(direction, cx));
                }
                FileTabView::AllChanges(view) => {
                    view.update(cx, |view, cx| view.step_change(direction, cx));
                }
            }
        }
        refusal
    }
}
