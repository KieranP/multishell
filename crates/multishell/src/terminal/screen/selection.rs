use std::time::Duration;

use libghostty_vt::fmt::Format;
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::selection::gesture::{
    Autoscroll, AutoscrollTickEvent, Behavior, Behaviors, DragEvent, Geometry, PressEvent,
    ReleaseEvent,
};
use libghostty_vt::selection::{Adjustment, Selection};
use libghostty_vt::terminal::ScrollViewport;

use super::Screen;
use crate::platform::double_click_interval;
use crate::terminal::links::LinkCell;

/// A pointer's cell, and its place in device pixels from the pane's top
/// left, which picks the side of a cell and whether a drag scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridPoint {
    pub(crate) column: u16,
    pub(crate) row: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl GridPoint {
    pub(super) fn viewport(self) -> Point {
        Point::Viewport(Coordinate {
            x: self.column,
            y: u32::from(self.row),
        })
    }
}

/// Ghostty's, where neither the user's file nor the system says.
const DEFAULT_CLICK_REPEAT_INTERVAL: Duration = Duration::from_millis(500);

fn repeat_interval(chosen: Option<Duration>, system: Option<Duration>) -> Duration {
    chosen.or(system).unwrap_or(DEFAULT_CLICK_REPEAT_INTERVAL)
}

impl Screen {
    fn geometry(&self) -> Geometry {
        Geometry {
            columns: u32::from(self.size.columns),
            cell_width: self.size.cell_width.max(1),
            padding_left: self.surface.padding_left,
            screen_height: self.surface.height.max(1),
        }
    }

    fn click_repeat_interval(&self) -> Duration {
        repeat_interval(self.settings.click_repeat_interval, double_click_interval())
    }

    /// Whether a click with Shift moves the selection's end: there is one, and
    /// the click is too late to be a double click's second.
    pub(crate) fn extends_selection(&self) -> bool {
        let has_clicked = matches!(self.gesture.click_count(&self.terminal), Ok(1..));
        let is_repeat = self.last_press.is_some_and(|last| {
            self.clock_origin.elapsed().saturating_sub(last) <= self.click_repeat_interval()
        });
        has_clicked && !is_repeat && matches!(self.terminal.selection(), Ok(Some(_)))
    }

    /// A click starts a gesture: one click clears what was selected, two
    /// select a link or a word, and three a line or a command's output.
    pub(crate) fn selection_press(&mut self, point: GridPoint, third_selects_output: bool) {
        let time = self.clock_origin.elapsed();
        self.last_press = Some(time);
        let interval = self.click_repeat_interval();
        let third_click = match third_selects_output {
            true => Behavior::Output,
            false => Behavior::Line,
        };
        // `Behaviors::new` is all cells, not libghostty's own defaults.
        let behaviors = Behaviors::new()
            .with_single_click_behavior(Behavior::Cell)
            .with_double_click_behavior(Behavior::Word)
            .with_triple_click_behavior(third_click);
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
            .and_then(|press| press.set_behaviors(&behaviors))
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
        if matches!(self.gesture.click_count(&self.terminal), Ok(2))
            && let Some(link) = self.printed_link_at(point)
        {
            self.select_cells(&link.cells);
        }
        self.is_frame_stale = true;
    }

    /// From the first to the last of a link's cells in view.
    pub(crate) fn select_cells(&mut self, cells: &[LinkCell]) {
        let place = |cell: &LinkCell| {
            let cell = Coordinate {
                x: cell.column,
                y: u32::from(cell.row),
            };
            self.terminal.grid_ref(Point::Viewport(cell)).ok()
        };
        if let (Some(start), Some(end)) =
            (cells.first().and_then(place), cells.last().and_then(place))
        {
            let selection = Selection::new(&self.terminal, start, end, false);
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.is_frame_stale = true;
        }
    }

    pub(crate) fn selection_drag(&mut self, point: GridPoint, is_rectangle: bool) {
        let geometry = self.geometry();
        let Ok(grid_ref) = self.terminal.grid_ref(point.viewport()) else {
            return;
        };
        let Ok(mut drag) = DragEvent::new() else {
            return;
        };
        let configured = drag
            .set_position(point.x, point.y)
            .and_then(|drag| drag.set_rectangle(is_rectangle))
            .and_then(|drag| match &self.settings.selection_word_chars {
                Some(chars) => drag.set_word_boundary_codepoints(chars),
                None => Ok(drag),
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

    /// Whether the drag sits past the top or bottom edge, asking for a
    /// `selection_autoscroll_step` every `AUTOSCROLL_INTERVAL` until it leaves.
    pub(crate) fn is_selection_autoscrolling(&self) -> bool {
        matches!(
            self.gesture.autoscroll(&self.terminal),
            Ok(Autoscroll::Up | Autoscroll::Down)
        )
    }

    /// The viewport moves a row toward the drag and the selection follows it.
    pub(crate) fn selection_autoscroll_step(&mut self, point: GridPoint, is_rectangle: bool) {
        let geometry = self.geometry();
        let Ok(mut tick) = AutoscrollTickEvent::new() else {
            return;
        };
        let configured = tick
            .set_position(point.x, point.y)
            .and_then(|tick| tick.set_rectangle(is_rectangle))
            .and_then(|tick| match &self.settings.selection_word_chars {
                Some(chars) => tick.set_word_boundary_codepoints(chars),
                None => Ok(tick),
            });
        if configured.is_err() {
            return;
        }
        let viewport = Coordinate {
            x: point.column,
            y: u32::from(point.row),
        };
        if let Ok(Some(selection)) =
            tick.apply(&mut self.gesture, &self.terminal, viewport, geometry)
        {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
        }
        self.is_frame_stale = true;
    }

    /// A program took the mouse, so a press already begun selects nothing.
    pub(crate) fn cancel_selection_gesture(&mut self) {
        self.gesture.reset(&self.terminal);
    }

    pub(crate) fn selection_release(&mut self, point: GridPoint) {
        let grid_ref = self.terminal.grid_ref(point.viewport()).ok();
        if let Ok(mut release) = ReleaseEvent::new() {
            let _gesture_ends_anyway = release.apply(&mut self.gesture, &self.terminal, grid_ref);
        }
    }

    pub(crate) fn is_selected(&self, point: GridPoint) -> bool {
        match self.terminal.selection() {
            Ok(Some(selection)) => selection.contains(point.viewport()).unwrap_or(false),
            _ => false,
        }
    }

    pub(crate) fn select_word_at(&mut self, point: GridPoint) {
        let Ok(grid_ref) = self.terminal.grid_ref(point.viewport()) else {
            return;
        };
        let word = self.terminal.select_word(grid_ref);
        let word = match &self.settings.selection_word_chars {
            Some(chars) => word.with_boundary_codepoints(chars),
            None => word,
        };
        if let Ok(Some(selection)) = word.finish() {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.is_frame_stale = true;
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

    /// Moves the selection's end and scrolls to where it went. `false` with
    /// nothing selected, or no more to select.
    pub(crate) fn adjust_selection(&mut self, adjustment: Adjustment) -> bool {
        let Ok(Some(mut selection)) = self.terminal.selection() else {
            return false;
        };
        if selection.adjust(adjustment).is_err() {
            return false;
        }
        let end = self.screen_place(selection.end());
        let _unchanged_on_error = self.terminal.set_selection(Some(selection));
        self.is_frame_stale = true;
        if let (Some(end), Some(top)) = (end, self.top_row_in_view()) {
            let rows = u32::from(self.size.rows);
            if end.y < top {
                self.scroll(ScrollViewport::Row(end.y as usize));
            } else if end.y >= top + rows {
                self.scroll(ScrollViewport::Row((end.y + 1 - rows) as usize));
            }
        }
        true
    }

    /// Puts the selection's first row at the top; `false` with none.
    pub(crate) fn scroll_to_selection(&mut self) -> bool {
        let Ok(Some(selection)) = self.terminal.selection() else {
            return false;
        };
        let ends = [selection.start(), selection.end()];
        let first = ends
            .into_iter()
            .filter_map(|end| self.screen_place(end))
            .map(|end| end.y)
            .min();
        if let Some(first) = first {
            self.scroll(ScrollViewport::Row(first as usize));
        }
        first.is_some()
    }

    /// Counted from the top of the scrollback.
    pub(crate) fn top_row_in_view(&self) -> Option<u32> {
        let top_left = Point::Viewport(Coordinate { x: 0, y: 0 });
        let place = self.screen_place(self.terminal.grid_ref(top_left).ok()?)?;
        Some(place.y)
    }

    /// Cheaper than its text, for a check on every draw.
    pub(crate) fn has_selection(&self) -> bool {
        matches!(self.terminal.selection(), Ok(Some(_)))
    }

    /// The selection as the clipboard gets it: soft wraps joined, and
    /// trailing spaces trimmed unless `clipboard-trim-trailing-spaces` is off.
    pub(crate) fn selected_text(&self) -> Option<String> {
        self.selected_text_as(Format::Plain)
    }

    pub(crate) fn selected_text_with_escapes(&self) -> Option<String> {
        self.selected_text_as(Format::Vt)
    }

    fn selected_text_as(&self, format: Format) -> Option<String> {
        let selection = self.terminal.selection().ok()??;
        let trims = self.settings.clipboard_trim_trailing_spaces;
        let bytes = self.formatted(selection, format, trims).ok()?;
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
    fn a_double_click_is_as_quick_as_the_users_file_says_then_the_system_then_ghostty() {
        let [chosen, system] = [100, 900].map(Duration::from_millis);
        assert_eq!(repeat_interval(Some(chosen), Some(system)), chosen);
        assert_eq!(repeat_interval(None, Some(system)), system);
        assert_eq!(repeat_interval(None, None), DEFAULT_CLICK_REPEAT_INTERVAL);
    }

    #[test]
    fn a_drag_selects_the_cells_it_crosses_and_copies_their_text() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"hello world");
        screen.selection_press(at(0, 0, 0.1), false);
        screen.selection_drag(at(4, 0, 0.9), false);
        screen.selection_release(at(4, 0, 0.9));
        assert_eq!(screen.selected_text().as_deref(), Some("hello"));
        assert!(screen.frame().rows[0].cells[2].background.is_some());
    }

    fn numbered_lines(screen: &mut Screen, count: usize) {
        for line in 0..count {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
    }

    fn top_row_text(screen: &mut Screen) -> String {
        let frame = screen.frame().clone();
        frame.rows[0].text.trim_end().to_owned()
    }

    #[test]
    fn a_drag_above_the_pane_scrolls_back_a_row_each_step_and_selects_what_it_passes() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        numbered_lines(&mut screen, 10);
        assert_eq!(top_row_text(&mut screen), "line 8");
        screen.selection_press(at(2, 1, 0.5), false);
        let above = GridPoint {
            y: -20.0,
            ..at(2, 0, 0.5)
        };
        screen.selection_drag(above, false);
        assert!(screen.is_selection_autoscrolling());
        screen.selection_autoscroll_step(above, false);
        screen.selection_autoscroll_step(above, false);
        assert_eq!(top_row_text(&mut screen), "line 6");
        assert_eq!(
            screen.selected_text().as_deref(),
            Some("ne 6\nline 7\nline 8\nli")
        );
    }

    #[test]
    fn a_drag_back_inside_the_pane_stops_the_scrolling() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        numbered_lines(&mut screen, 10);
        screen.selection_press(at(2, 1, 0.5), false);
        let below = GridPoint {
            y: 100.0,
            ..at(2, 2, 0.5)
        };
        screen.selection_drag(below, false);
        assert!(screen.is_selection_autoscrolling());
        screen.selection_drag(at(3, 1, 0.5), false);
        assert!(!screen.is_selection_autoscrolling());
    }

    #[test]
    fn a_click_without_a_drag_clears_the_selection() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"hello");
        screen.select_all();
        assert!(screen.selected_text().is_some());
        screen.selection_press(at(1, 1, 0.5), false);
        screen.selection_release(at(1, 1, 0.5));
        assert_eq!(screen.selected_text(), None);
    }

    fn scrolled_screen() -> Screen {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        screen
    }

    fn select_first_cell_in_view(screen: &mut Screen) {
        screen.selection_press(at(0, 0, 0.1), false);
        screen.selection_drag(at(0, 0, 0.9), false);
        screen.selection_release(at(0, 0, 0.9));
    }

    #[test]
    fn a_selection_grows_by_key_and_the_view_follows_its_end() {
        let mut screen = scrolled_screen();
        assert!(!screen.adjust_selection(Adjustment::Down));
        screen.scroll(ScrollViewport::Top);
        select_first_cell_in_view(&mut screen);

        for _ in 0..4 {
            assert!(screen.adjust_selection(Adjustment::Down));
        }
        assert_eq!(screen.selected_text().unwrap(), "1\n2\n3\n4\n5");
        assert_eq!(screen.top_row_in_view(), Some(2));

        for _ in 0..4 {
            assert!(screen.adjust_selection(Adjustment::Up));
        }
        assert_eq!(screen.top_row_in_view(), Some(0));
    }

    #[test]
    fn a_selection_out_of_view_is_scrolled_to() {
        let mut screen = scrolled_screen();
        assert!(!screen.scroll_to_selection());
        screen.scroll(ScrollViewport::Row(1));
        select_first_cell_in_view(&mut screen);
        screen.scroll(ScrollViewport::Bottom);

        assert!(screen.scroll_to_selection());
        assert_eq!(screen.top_row_in_view(), Some(1));
    }
}
