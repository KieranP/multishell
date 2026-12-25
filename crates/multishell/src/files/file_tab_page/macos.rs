//! The page a Mac's tab keeps while it shows its Rendered side.

mod page_text;
mod rendered_page;

use std::cell::Cell;
use std::sync::Arc;

use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, Subscription, Window};
use multishell_webview::PageKind;

use super::super::diff::diff_rows::FileRows;
use super::super::file_tab::{FileTab, Shown};
use super::super::page_source::{PageSource, page_style, text_on_disk};
use crate::workspace_state::{change_if_changed, saved_workspace};
use rendered_page::{PageBuilt, PageTextRead, RenderedPage};

/// What a tab keeps of its page while it is hidden or shows its source.
#[derive(Default)]
pub(in crate::files) struct PageMemory {
    /// Where the page was last left, in its own pixels.
    scroll: Cell<f64>,
    /// The find's selected match is yet to be scrolled to.
    owes_reveal: Cell<bool>,
}

pub(in crate::files) struct TabPage {
    view: Entity<RenderedPage>,
    /// What its text was last taken from.
    rows: Arc<FileRows>,
    _subscriptions: [Subscription; 3],
}

impl TabPage {
    pub(super) fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.view.read(cx).focus_handle().is_focused(window)
    }

    /// `None` while the page is yet to tell the text it has now.
    pub(super) fn searched_text(&self, cx: &App) -> Option<Arc<str>> {
        self.view.read(cx).searched_text()
    }

    pub(super) fn copy_selection(&self, cx: &App) {
        self.view.read(cx).copy_selection();
    }

    pub(super) fn select_all(&self, cx: &App) {
        self.view.read(cx).select_all();
    }
}

impl FileTab {
    /// At its next draw.
    pub(in crate::files) fn scroll_page_to_found_match(&self) {
        self.page_memory.owes_reveal.set(true);
    }

    pub(super) fn draw_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> AnyElement {
        let (Some(kind), Shown::Text(rows)) = (PageKind::of(&self.path), &self.shown) else {
            return gpui::div().into_any_element();
        };
        let rows = rows.clone();
        let kept_text = self
            .page
            .as_ref()
            .filter(|page| Arc::ptr_eq(&page.rows, &rows))
            .map(|page| page.view.read(cx).source_text());
        let source = PageSource {
            kind,
            text: kept_text.unwrap_or_else(|| text_on_disk(&rows)),
            style: page_style(cx),
        };
        let page = match self.page.take() {
            Some(page) => {
                page.view.update(cx, |view, cx| view.set_source(source, cx));
                TabPage { rows, ..page }
            }
            None => self.open_page(source, rows, window, cx),
        };
        if self.focus_handle.is_focused(window) {
            let keyboard = page.view.read(cx).focus_handle().clone();
            window.focus(&keyboard, cx);
        }
        page.view.update(cx, |view, _| view.show_find(&self.find));
        self.page.insert(page).view.clone().into_any_element()
    }

    fn open_page(
        &self,
        source: PageSource,
        rows: Arc<FileRows>,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> TabPage {
        let (worktree, path) = (self.worktree.clone(), self.path.clone());
        let memory = self.page_memory.clone();
        let view = cx.new(|cx| RenderedPage::new(worktree, &path, source, memory, window, cx));
        let paces_reads = cx.subscribe(&view, |tab, _, PageBuilt(cost), _| {
            tab.read_pace.last_cost += *cost;
        });
        let searches_text = cx.subscribe(&view, |tab, _, _: &PageTextRead, cx| {
            tab.search_again(false, cx);
        });
        let keyboard = view.read(cx).focus_handle().clone();
        let follows_keyboard = cx.on_focus(&keyboard, window, |tab, _, cx| tab.focus_group(cx));
        TabPage {
            view,
            rows,
            _subscriptions: [paces_reads, searches_text, follows_keyboard],
        }
    }

    /// The group's own listener hears no press on the page, which keeps the mouse from it.
    fn focus_group(&self, cx: &mut App) {
        let group = saved_workspace(cx)
            .and_then(|workspace| workspace.tab_ref(self.id))
            .map(|tab| tab.group_id());
        if let Some(group) = group {
            change_if_changed(cx, |store| store.focus_group(group));
        }
    }
}

#[cfg(test)]
mod find_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod tests;
