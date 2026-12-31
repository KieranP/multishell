//! Where a cell or the cursor is in the whole scrollback, and what is at a place in it.

use libghostty_vt::Terminal;
use libghostty_vt::grid_ref::GridRef;
use libghostty_vt::point::{Coordinate, Point, Space};
use libghostty_vt::screen::{Cell, Row};

use super::Screen;

pub(super) const TOP_LEFT: Coordinate = Coordinate { x: 0, y: 0 };

/// Counted from the scrollback's top, so rows out of view have a place.
pub(super) fn screen_place(terminal: &Terminal<'_>, cell: GridRef<'_>) -> Option<Coordinate> {
    terminal
        .point_from_grid_ref(cell, Space::Screen)
        .ok()
        .flatten()
}

/// Counted from the top of the scrollback.
pub(super) fn top_row_in_view(terminal: &Terminal<'_>) -> Option<u32> {
    let top_left = terminal.grid_ref(Point::Viewport(TOP_LEFT)).ok()?;
    Some(screen_place(terminal, top_left)?.y)
}

impl Screen {
    /// Counted from the top of the scrollback.
    pub fn top_row_in_view(&self) -> Option<u32> {
        top_row_in_view(&self.terminal)
    }

    pub(super) fn cursor_place(&self) -> Option<Coordinate> {
        let cursor = Point::Active(self.cursor_wherever_scrolled()?.coordinate());
        screen_place(&self.terminal, self.terminal.grid_ref(cursor).ok()?)
    }

    pub(super) fn cell_at(&self, place: Coordinate) -> Option<Cell> {
        self.grid_ref_at(place)?.cell().ok()
    }

    pub(super) fn row_at(&self, y: u32) -> Option<Row> {
        self.grid_ref_at(Coordinate { x: 0, y })?.row().ok()
    }

    /// Whether the line in row `y` is soft-wrapped onto the next.
    pub(super) fn goes_on_below(&self, y: u32) -> bool {
        self.row_at(y)
            .is_some_and(|row| row.is_wrapped().unwrap_or(false))
    }

    pub(super) fn grid_ref_at(&self, place: Coordinate) -> Option<GridRef<'_>> {
        self.terminal.grid_ref(Point::Screen(place)).ok()
    }
}
