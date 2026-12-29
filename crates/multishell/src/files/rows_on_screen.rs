//! Where a tab last drew its rows in the window, for the helper to turn the wheel over.

use gpui::{App, Bounds, Pixels};

use super::all_changes::AllChangesTab;
use super::bar_refusal::BarRefusal;
use super::file_tab::FileTab;

impl FileTab {
    pub(crate) fn rows_on_screen(&self, cx: &App) -> Result<Bounds<Pixels>, BarRefusal> {
        if let Some(refusal) = self.refusal_to_act_on_drawn_rows(cx) {
            return Err(refusal);
        }
        once_drawn(self.rows_scroll().bounds())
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
