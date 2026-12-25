//! Where a tab last drew its rows in the window, for the helper to turn the wheel over.

use gpui::{App, Bounds, Pixels};

use super::BarRefusal;
use super::all_changes::AllChangesTab;
use super::file_tab::FileTab;

impl FileTab {
    pub(crate) fn rows_on_screen(&self, cx: &App) -> Result<Bounds<Pixels>, BarRefusal> {
        let on_a_page = || self.shows_page(cx).then_some(BarRefusal::ShowsRenderedPage);
        if let Some(refusal) = self.refusal_to_act_on_rows().or_else(on_a_page) {
            return Err(refusal);
        }
        once_drawn(self.list.0.borrow().base_handle.bounds())
    }
}

impl AllChangesTab {
    pub(crate) fn rows_on_screen(&self) -> Result<Bounds<Pixels>, BarRefusal> {
        once_drawn(self.list.viewport_bounds())
    }
}

/// A list not yet laid out says it is nowhere.
fn once_drawn(bounds: Bounds<Pixels>) -> Result<Bounds<Pixels>, BarRefusal> {
    if bounds.is_empty() {
        Err(BarRefusal::NotRead)
    } else {
        Ok(bounds)
    }
}
