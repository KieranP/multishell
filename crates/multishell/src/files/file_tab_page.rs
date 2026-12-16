//! When a Markdown or SVG tab has a Rendered side, and what the tab shows there.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::sync::Arc;

use gpui::{AnyElement, App, Context, Focusable, Window};
use multishell_core::model::settings::FileTabRendering;

use super::file_tab::{FileTab, Shown};
use super::file_tab_view::chosen_rendering;
use super::find_matches::{FindMatch, ranges_of};
use super::page_source::{RenderedFileKind, is_on_disk};
#[cfg(target_os = "linux")]
pub(super) use linux::TabPage;
#[cfg(target_os = "macos")]
pub(super) use macos::{PageMemory, TabPage};

impl FileTab {
    /// A notice, rows let go of or a deleted file's removed lines have nothing to render.
    pub(super) fn offers_rendering(&self) -> bool {
        let Shown::Text(rows) = &self.shown else {
            return false;
        };
        RenderedFileKind::of(&self.path).is_some() && rows.unified.iter().any(is_on_disk)
    }

    /// The tab draws its file as a page, with none of its changes.
    pub(crate) fn shows_page(&self, cx: &App) -> bool {
        chosen_rendering(cx) == FileTabRendering::Rendered && self.offers_rendering()
    }

    /// The tab draws no page itself, so there is none to find in.
    pub(super) fn shows_page_in_browser(&self, cx: &App) -> bool {
        self.shows_page(cx) && are_pages_in_browser(cx)
    }

    /// Whether the side shown is another than the find last searched, whose matches are then
    /// places in nothing. A tab yet to be read shows neither.
    pub(super) fn turn_find_to_shown_side(&mut self, cx: &App) -> bool {
        if matches!(self.shown, Shown::Nothing) {
            return false;
        }
        let finds_in_page = self.shows_page(cx) && !are_pages_in_browser(cx);
        std::mem::replace(&mut self.finds_in_page, finds_in_page) != finds_in_page
    }

    pub(super) fn searched_page_text(&self, cx: &App) -> Option<Arc<str>> {
        self.page.as_ref()?.searched_text(cx)
    }

    /// Until the page tells its text the matches before stay, for its own nearest the one
    /// selected to be picked then.
    pub(super) fn search_page(&mut self, text: &str, is_new_text: bool, cx: &App) {
        let previous = self.find.selected_match().cloned();
        let previous = previous.filter(|_| !is_new_text);
        let matches = match self.searched_page_text(cx) {
            Some(page) => ranges_of(text, &page)
                .into_iter()
                .map(|range| FindMatch { row: 0, range })
                .collect(),
            None if is_new_text => Vec::new(),
            None => return,
        };
        self.find.take_matches(text, matches, previous.as_ref());
    }

    /// What stands in place of the rows, `None` on the Source side, where a page is let go of.
    pub(super) fn page_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> Option<AnyElement> {
        if self.turn_find_to_shown_side(cx) {
            self.search_again(true, cx);
        }
        if !self.shows_page(cx) {
            let page = self.page.take();
            if page.is_some_and(|page| page.has_keyboard(window, cx)) {
                window.focus(&self.focus_handle, cx);
            }
            return None;
        }
        self.drop_selection();
        self.forget_what_rows_were_asked_to_show();
        if are_pages_in_browser(cx) {
            self.take_keyboard_from_undrawn_find(window, cx);
        }
        #[cfg(all(test, target_os = "macos"))]
        if super::browser_page::are_pages_opened_in_browser_for_test(cx) {
            return Some(self.draw_browser_notice(cx));
        }
        Some(self.draw_page(window, cx))
    }

    pub(super) fn copy_shown_selection(&mut self, cx: &mut Context<FileTab>) {
        match &self.page {
            Some(page) => page.copy_selection(cx),
            None => self.copy_selection(cx),
        }
    }

    pub(super) fn select_all_shown(&mut self, cx: &mut Context<FileTab>) {
        match &self.page {
            Some(page) => page.select_all(cx),
            None => self.select_all(cx),
        }
    }

    /// A Search hit and a Review row's comment name lines, which a page has none of.
    fn forget_what_rows_were_asked_to_show(&mut self) {
        self.go_to = None;
        self.cards.forget_reveal();
    }

    fn take_keyboard_from_undrawn_find(&self, window: &mut Window, cx: &mut Context<FileTab>) {
        let field = self.find_field.as_ref().map(|field| field.focus_handle(cx));
        if field.is_some_and(|field| field.is_focused(window)) {
            window.focus(&self.focus_handle, cx);
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
fn are_pages_in_browser(cx: &App) -> bool {
    super::browser_page::are_pages_opened_in_browser_for_test(cx)
}

#[cfg(not(all(test, target_os = "macos")))]
fn are_pages_in_browser(_: &App) -> bool {
    cfg!(target_os = "linux")
}

#[cfg(test)]
mod tests;
