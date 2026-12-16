//! No page is drawn in the window on Linux, which has no view of the system's to draw it.

use gpui::{AnyElement, App, Context, Window};

use super::super::file_tab::FileTab;

pub(in crate::files) enum TabPage {}

impl TabPage {
    pub(super) fn has_keyboard(&self, _: &Window, _: &App) -> bool {
        match *self {}
    }

    pub(super) fn copy_selection(&self, _: &App) {
        match *self {}
    }

    pub(super) fn select_all(&self, _: &App) {
        match *self {}
    }
}

impl FileTab {
    pub(super) fn draw_page(&mut self, _: &mut Window, cx: &mut Context<FileTab>) -> AnyElement {
        self.draw_browser_notice(cx)
    }
}
