use std::time::Duration;

use libghostty_vt::fmt::{Format, Formatter};
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::selection::gesture::{DragEvent, Geometry, PressEvent, ReleaseEvent};

use super::Screen;

/// A pointer on the grid: its cell, and its place in device pixels from the
/// grid's top left, which decides the side of a cell a drag ends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridPoint {
    pub(crate) column: u16,
    pub(crate) row: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl GridPoint {
    fn viewport(self) -> Point {
        Point::Viewport(Coordinate {
            x: self.column,
            y: u32::from(self.row),
        })
    }
}

/// Ghostty's default when `click-repeat-interval` is unset off a Mac; a Mac
/// reads the system's, which GPUI does not expose.
const DEFAULT_CLICK_REPEAT_INTERVAL: Duration = Duration::from_millis(500);

impl Screen {
    fn geometry(&self) -> Geometry {
        Geometry {
            columns: u32::from(self.size.columns),
            cell_width: self.size.cell_width.max(1),
            padding_left: 0,
            screen_height: (u32::from(self.size.rows) * self.size.cell_height).max(1),
        }
    }

    /// A click starts a gesture: one click clears what was selected, two
    /// select a word and three a line.
    pub(crate) fn selection_press(&mut self, point: GridPoint) {
        let time = self.clock_origin.elapsed();
        let interval = self
            .settings
            .click_repeat_interval
            .unwrap_or(DEFAULT_CLICK_REPEAT_INTERVAL);
        let Ok(grid_ref) = self.terminal.grid_ref(point.viewport()) else {
            return;
        };
        let Ok(mut press) = PressEvent::new() else {
            return;
        };
        let configured = press
            .set_position(point.x, point.y)
            .and_then(|press| press.set_time(time))
            .and_then(|press| press.set_repeat_interval(interval))
            .and_then(|press| match &self.settings.selection_word_chars {
                Some(chars) => press.set_word_boundary_codepoints(chars),
                None => Ok(press),
            });
        if configured.is_err() {
            return;
        }
        let selection = press
            .apply(&mut self.gesture, &self.terminal, grid_ref)
            .ok()
            .flatten();
        let _unchanged_on_error = self.terminal.set_selection(selection);
        self.is_frame_stale = true;
    }

    pub(crate) fn selection_drag(&mut self, point: GridPoint) {
        let geometry = self.geometry();
        let Ok(grid_ref) = self.terminal.grid_ref(point.viewport()) else {
            return;
        };
        let Ok(mut drag) = DragEvent::new() else {
            return;
        };
        let configured = drag.set_position(point.x, point.y).and_then(|drag| {
            match &self.settings.selection_word_chars {
                Some(chars) => drag.set_word_boundary_codepoints(chars),
                None => Ok(drag),
            }
        });
        if configured.is_err() {
            return;
        }
        if let Ok(Some(selection)) =
            drag.apply(&mut self.gesture, &self.terminal, grid_ref, geometry)
        {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.is_frame_stale = true;
        }
    }

    pub(crate) fn selection_release(&mut self, point: GridPoint) {
        let grid_ref = self.terminal.grid_ref(point.viewport()).ok();
        if let Ok(mut release) = ReleaseEvent::new() {
            let _gesture_ends_anyway = release.apply(&mut self.gesture, &self.terminal, grid_ref);
        }
    }

    pub(crate) fn clear_selection(&mut self) {
        if matches!(self.terminal.selection(), Ok(Some(_))) {
            let _unchanged_on_error = self.terminal.set_selection(None);
            self.is_frame_stale = true;
        }
    }

    pub(crate) fn select_all(&mut self) {
        if let Ok(Some(selection)) = self.terminal.select_all() {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.is_frame_stale = true;
        }
    }

    /// The selection as the clipboard gets it: soft wraps joined, and
    /// trailing spaces trimmed unless `clipboard-trim-trailing-spaces` is off.
    pub(crate) fn selected_text(&self) -> Option<String> {
        let selection = self.terminal.selection().ok()??;
        let mut formatter = Formatter::new(&self.terminal).ok()?;
        formatter
            .set_format(Format::Plain)
            .and_then(|formatter| formatter.set_unwrap(true))
            .and_then(|formatter| formatter.set_trim(self.settings.clipboard_trim_trailing_spaces))
            .and_then(|formatter| formatter.set_selection(Some(selection)))
            .ok()?;
        let bytes = formatter.format_alloc(None).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;

    fn at(column: u16, row: u16, fraction_across: f64) -> GridPoint {
        GridPoint {
            column,
            row,
            x: (f64::from(column) + fraction_across) * 8.0,
            y: f64::from(row) * 16.0 + 8.0,
        }
    }

    #[test]
    fn a_drag_selects_the_cells_it_crosses_and_copies_their_text() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"hello world");
        screen.selection_press(at(0, 0, 0.1));
        screen.selection_drag(at(4, 0, 0.9));
        screen.selection_release(at(4, 0, 0.9));
        assert_eq!(screen.selected_text().as_deref(), Some("hello"));
        assert!(screen.frame().rows[0].cells[2].background.is_some());
    }

    #[test]
    fn a_click_without_a_drag_clears_the_selection() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"hello");
        screen.select_all();
        assert!(screen.selected_text().is_some());
        screen.selection_press(at(1, 1, 0.5));
        screen.selection_release(at(1, 1, 0.5));
        assert_eq!(screen.selected_text(), None);
    }
}
