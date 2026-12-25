use std::time::Duration;

use libghostty_vt::fmt::Format;
use libghostty_vt::point::Point;
use libghostty_vt::selection::gesture::{
    Autoscroll, AutoscrollTickEvent, Behavior, Behaviors, DragEvent, Geometry, PressEvent,
    ReleaseEvent,
};
use libghostty_vt::selection::{Adjustment, Selection};
use libghostty_vt::terminal::ScrollViewport;

use multishell_platform::double_click_interval;

use super::Screen;
use super::places::TOP_LEFT;
use crate::grid_geometry::{GridCell, GridPoint};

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
    pub fn extends_selection(&self) -> bool {
        let has_clicked = matches!(self.gesture.query(&self.terminal).click_count(), Ok(1..));
        let is_repeat = self.last_press.is_some_and(|last| {
            self.clock_origin.elapsed().saturating_sub(last) <= self.click_repeat_interval()
        });
        has_clicked && !is_repeat && matches!(self.terminal.selection(), Ok(Some(_)))
    }

    /// A click starts a gesture: one click clears what was selected, two
    /// select a link or a word, and three a line or a command's output.
    pub fn selection_press(&mut self, point: GridPoint, third_selects_output: bool) {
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
        let Ok(grid_ref) = self.terminal.grid_ref(point.cell.viewport()) else {
            return;
        };
        let Ok(mut press) = PressEvent::new() else {
            return;
        };
        let configured = press
            .set_position(point.x, point.y)
            .and_then(|press| press.set_time(time))
            .and_then(|press| press.set_repeat_interval(interval))
            .and_then(|press| press.set_repeat_distance(f64::from(self.size.cell_width)))
            .and_then(|press| press.set_behaviors(&behaviors))
            .and_then(|press| match &self.settings.selection_word_chars {
                Some(chars) => press.set_word_boundary_codepoints(chars.as_slice()),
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
        if matches!(self.gesture.query(&self.terminal).click_count(), Ok(2))
            && let Some(link) = self.printed_link_at(point)
        {
            self.select_cells(&link.cells);
        }
        self.mark_frame_stale();
    }

    /// From the first to the last of a link's cells in view.
    pub fn select_cells(&mut self, cells: &[GridCell]) {
        let place = |cell: &GridCell| self.terminal.grid_ref(cell.viewport()).ok();
        if let (Some(start), Some(end)) =
            (cells.first().and_then(place), cells.last().and_then(place))
        {
            let selection = Selection::new(&self.terminal, start, end, false);
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.mark_frame_stale();
        }
    }

    /// Not once a program took the mouse or changed screens, and then a drag changes no selection.
    fn has_press_to_drag_from(&self) -> bool {
        matches!(self.gesture.query(&self.terminal).anchor(), Ok(Some(_)))
    }

    pub fn selection_drag(&mut self, point: GridPoint, is_rectangle: bool) {
        let geometry = self.geometry();
        let Ok(grid_ref) = self.terminal.grid_ref(point.cell.viewport()) else {
            return;
        };
        let Ok(mut drag) = DragEvent::new() else {
            return;
        };
        let configured = drag
            .set_position(point.x, point.y)
            .and_then(|drag| drag.set_rectangle(is_rectangle))
            .and_then(|drag| match &self.settings.selection_word_chars {
                Some(chars) => drag.set_word_boundary_codepoints(chars.as_slice()),
                None => Ok(drag),
            });
        if configured.is_err() {
            return;
        }
        let has_press = self.has_press_to_drag_from();
        if let Ok(selection) = drag.apply(&mut self.gesture, &self.terminal, grid_ref, geometry)
            && has_press
        {
            let _unchanged_on_error = self.terminal.set_selection(selection);
            self.mark_frame_stale();
        }
    }

    /// Whether the drag sits past the top or bottom edge, asking for a
    /// `selection_autoscroll_step` every `AUTOSCROLL_INTERVAL` until it leaves.
    pub fn is_selection_autoscrolling(&self) -> bool {
        matches!(
            self.gesture.query(&self.terminal).autoscroll(),
            Ok(Autoscroll::Up | Autoscroll::Down)
        )
    }

    /// The viewport moves a row toward the drag and the selection follows it.
    pub fn selection_autoscroll_step(&mut self, point: GridPoint, is_rectangle: bool) {
        let geometry = self.geometry();
        let Ok(mut tick) = AutoscrollTickEvent::new() else {
            return;
        };
        let configured = tick
            .set_position(point.x, point.y)
            .and_then(|tick| tick.set_rectangle(is_rectangle))
            .and_then(|tick| match &self.settings.selection_word_chars {
                Some(chars) => tick.set_word_boundary_codepoints(chars.as_slice()),
                None => Ok(tick),
            });
        if configured.is_err() {
            return;
        }
        let viewport = point.cell.coordinate();
        let has_press = self.has_press_to_drag_from();
        if let Ok(selection) = tick.apply(&mut self.gesture, &self.terminal, viewport, geometry)
            && has_press
        {
            let _unchanged_on_error = self.terminal.set_selection(selection);
        }
        self.mark_frame_stale();
    }

    /// A program took the mouse, so a press already begun selects nothing.
    pub fn cancel_selection_gesture(&mut self) {
        self.gesture.reset(&self.terminal);
    }

    pub fn selection_release(&mut self, point: GridPoint) {
        let grid_ref = self.terminal.grid_ref(point.cell.viewport()).ok();
        if let Ok(mut release) = ReleaseEvent::new() {
            let _gesture_ends_anyway = release.apply(&mut self.gesture, &self.terminal, grid_ref);
        }
    }

    pub fn is_selected(&self, point: GridPoint) -> bool {
        match self.terminal.selection() {
            Ok(Some(selection)) => selection.contains(point.cell.viewport()).unwrap_or(false),
            _ => false,
        }
    }

    pub fn select_word_at(&mut self, point: GridPoint) {
        let Ok(grid_ref) = self.terminal.grid_ref(point.cell.viewport()) else {
            return;
        };
        let word = self.terminal.select_word(grid_ref);
        let word = match &self.settings.selection_word_chars {
            Some(chars) => word.with_boundary_codepoints(chars),
            None => word,
        };
        if let Ok(Some(selection)) = word.finish() {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.mark_frame_stale();
        }
    }

    pub fn clear_selection(&mut self) {
        if matches!(self.terminal.selection(), Ok(Some(_))) {
            let _unchanged_on_error = self.terminal.set_selection(None);
            self.mark_frame_stale();
        }
    }

    pub fn select_all(&mut self) {
        if let Ok(Some(selection)) = self.terminal.select_all() {
            let _unchanged_on_error = self.terminal.set_selection(Some(selection));
            self.mark_frame_stale();
        }
    }

    /// Moves the selection's end and scrolls to where it went. `false` with
    /// nothing selected, or no more to select.
    pub fn adjust_selection(&mut self, adjustment: Adjustment) -> bool {
        let Ok(Some(mut selection)) = self.terminal.selection() else {
            return false;
        };
        if selection.adjust(adjustment).is_err() {
            return false;
        }
        let end = self.screen_place(selection.end());
        let _unchanged_on_error = self.terminal.set_selection(Some(selection));
        self.mark_frame_stale();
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
    pub fn scroll_to_selection(&mut self) -> bool {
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
    pub fn top_row_in_view(&self) -> Option<u32> {
        let top_left = self.terminal.grid_ref(Point::Viewport(TOP_LEFT)).ok()?;
        let place = self.screen_place(top_left)?;
        Some(place.y)
    }

    /// Cheaper than its text, for a check on every draw.
    pub fn has_selection(&self) -> bool {
        matches!(self.terminal.selection(), Ok(Some(_)))
    }

    /// Soft wraps joined, and trailing spaces trimmed unless
    /// `clipboard-trim-trailing-spaces` is off.
    pub fn selected_text(&self) -> Option<String> {
        self.selected_text_as(Format::Plain)
    }

    /// The selection as a copy takes it, `clipboard-codepoint-map` applied.
    pub fn text_to_copy(&self) -> Option<String> {
        let text = self.selected_text()?;
        Some(self.settings.copy_replacements.applied_to(text)).filter(|text| !text.is_empty())
    }

    pub fn selected_text_with_escapes(&self) -> Option<String> {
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
    use crate::config::{Setting, TerminalSettings};
    use crate::screen::tests::screen_of;

    fn at(column: u16, row: u16, fraction_across: f64) -> GridPoint {
        GridPoint {
            cell: GridCell { column, row },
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

    #[test]
    fn a_copy_replaces_the_characters_the_users_file_maps_and_a_find_does_not() {
        let settings = TerminalSettings::from_settings(&[
            Setting::new("clipboard-codepoint-map", "U+2502=|"),
            Setting::new("clipboard-codepoint-map", "U+2500=x"),
            Setting::new("clipboard-codepoint-map", "U+2500=U+002D"),
        ]);
        let mut screen = screen_of(20, 3, &settings.settings);
        screen.write("│ ──\r\nplain".as_bytes());
        screen.select_all();

        assert_eq!(screen.text_to_copy().as_deref(), Some("| --\nplain"));
        assert_eq!(screen.selected_text().as_deref(), Some("│ ──\nplain"));
    }

    fn numbered_lines(screen: &mut Screen, count: usize) {
        for line in 0..count {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
    }

    fn top_row_text(screen: &mut Screen) -> String {
        screen.frame().rows[0].text.trim_end().to_owned()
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
    fn a_second_click_up_to_a_cells_width_from_the_first_makes_it_a_double_click() {
        for (second, selected) in [(at(2, 0, 0.9), Some("hello")), (at(3, 0, 0.8), None)] {
            let mut screen = screen_of(20, 3, &TerminalSettings::default());
            screen.write(b"hello world");
            for point in [at(2, 0, 0.1), second] {
                screen.selection_press(point, false);
                screen.selection_release(point);
            }

            assert_eq!(screen.selected_text().as_deref(), selected);
        }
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

    #[test]
    fn a_drag_back_to_where_it_began_selects_nothing() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"hello world");
        screen.selection_press(at(2, 0, 0.5), false);
        screen.selection_drag(at(5, 0, 0.5), false);
        assert!(screen.has_selection());
        screen.selection_drag(at(2, 0, 0.5), false);
        assert_eq!(screen.selected_text(), None);
    }

    #[test]
    fn a_drag_the_pane_scrolls_back_to_where_it_began_selects_nothing() {
        let mut screen = scrolled_screen();
        screen.selection_press(at(0, 2, 0.5), false);
        screen.scroll(ScrollViewport::Delta(-1));
        let below = GridPoint {
            y: 100.0,
            ..at(0, 2, 0.5)
        };
        screen.selection_drag(below, false);
        assert!(screen.has_selection());
        screen.selection_autoscroll_step(below, false);
        assert_eq!(screen.selected_text(), None);
    }

    #[test]
    fn a_drag_begun_before_the_program_changed_screens_leaves_what_is_selected() {
        let mut screen = scrolled_screen();
        screen.selection_press(at(0, 1, 0.5), false);
        let below = GridPoint {
            y: 100.0,
            ..at(0, 2, 0.5)
        };
        screen.selection_drag(below, false);
        screen.write(b"\x1b[?1049h\x1b[Hother");
        screen.select_all();
        screen.selection_drag(below, false);
        assert_eq!(screen.selected_text().as_deref(), Some("other"));
        screen.selection_autoscroll_step(below, false);
        assert_eq!(screen.selected_text().as_deref(), Some("other"));
        assert!(!screen.is_selection_autoscrolling());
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
