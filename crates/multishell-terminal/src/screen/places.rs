//! Where a cell or the cursor is in the whole scrollback.

use libghostty_vt::grid_ref::GridRef;
use libghostty_vt::point::{Coordinate, Point, Space};

use super::Screen;

pub(super) const TOP_LEFT: Coordinate = Coordinate { x: 0, y: 0 };

impl Screen {
    /// Counted from the scrollback's top, so rows out of view have a place.
    pub(super) fn screen_place(&self, cell: GridRef<'_>) -> Option<Coordinate> {
        self.terminal
            .point_from_grid_ref(cell, Space::Screen)
            .ok()
            .flatten()
    }

    pub(super) fn cursor_place(&self) -> Option<Coordinate> {
        let cursor = Point::Active(self.cursor_wherever_scrolled()?.coordinate());
        self.screen_place(self.terminal.grid_ref(cursor).ok()?)
    }
}
