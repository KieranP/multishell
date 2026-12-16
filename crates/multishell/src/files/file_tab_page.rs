//! When a Markdown or SVG tab has a Rendered side, and what the tab shows there.

use gpui::{AnyElement, App, Context, Focusable, Window};
use multishell_core::model::settings::FileTabRendering;

use super::file_tab::{FileTab, Shown};
use super::file_tab_view::{chosen_rendering, notice};
use super::page_source::{RenderedFileKind, is_on_disk};
use crate::appearance::Appearance;
#[cfg(not(any(target_os = "linux", test)))]
use crate::words::t;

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

    /// What stands in place of the rows, `None` on the Source side.
    pub(super) fn page_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> Option<AnyElement> {
        if !self.shows_page(cx) {
            return None;
        }
        self.drop_selection();
        self.forget_what_rows_were_asked_to_show();
        self.take_keyboard_from_undrawn_find(window, cx);
        #[cfg(any(target_os = "linux", test))]
        let (text, button) = self.browser_notice(cx);
        #[cfg(not(any(target_os = "linux", test)))]
        let (text, button) = (t!("file-page-not-drawn-notice"), None);
        let appearance = cx.global::<Appearance>();
        Some(notice(&text, button, appearance.theme, appearance.metrics))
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

#[cfg(test)]
mod tests;
