use gpui::EntityInputHandler;
use libghostty_vt::color::Rgb;

use super::drawn_cells::{HIDDEN_CURSOR, painted_in};
use super::*;

const WIDE_PAIR: &str = "にほ";

impl PointedPane {
    fn compose(&mut self, text: &str) {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                pane.replace_and_mark_text_in_range(None, text, None, window, cx);
            })
            .unwrap();
        self.visual.run_until_parked();
    }

    /// Left from the grid's, top from the grid's, and width, in cells.
    fn candidates_for(&mut self, range: std::ops::Range<usize>) -> (f32, f32, f32) {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                let layout = pane.layout.unwrap();
                let place = pane
                    .bounds_for_range(range, layout.bounds, window, cx)
                    .unwrap();
                let from_grid = place.origin - layout.bounds.origin;
                (
                    (f32::from(from_grid.x) - layout.insets.left) / layout.cell.width,
                    (f32::from(from_grid.y) - layout.insets.top) / layout.cell.height,
                    f32::from(place.size.width) / layout.cell.width,
                )
            })
            .unwrap()
    }

    fn text_color(&mut self) -> Rgb {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| pane.colors.foreground)
            .unwrap()
    }
}

#[test]
fn an_input_methods_window_spans_the_text_it_composes_and_a_caret_stands_after_what_is_before_it() {
    let mut pane = PointedPane::printing("$ ");
    assert_eq!(pane.candidates_for(0..0), (2.5, 0.0, 0.0));

    pane.compose(WIDE_PAIR);

    assert_eq!(pane.candidates_for(0..2), (2.5, 0.0, 4.0));
    assert_eq!(pane.candidates_for(1..1), (4.5, 0.0, 0.0));
    assert_eq!(pane.candidates_for(2..2), (6.5, 0.0, 0.0));
}

#[test]
fn text_is_composed_where_a_program_hid_its_cursor() {
    let mut pane = PointedPane::printing(&format!("$ {HIDDEN_CURSOR}"));
    let color = pane.text_color();
    let cell = pane.cell_pixels();

    pane.compose(WIDE_PAIR);

    assert_eq!(pane.candidates_for(0..2), (2.5, 0.0, 4.0));
    let [(left, _, right, _)] = painted_in(&mut pane, color)[..] else {
        panic!("not one underline");
    };
    assert_eq!(right - left, 4.0 * cell.0);
}

#[test]
fn the_cursor_is_not_drawn_while_text_is_composed_at_it() {
    let mut pane = PointedPane::printing("\x1b]12;#0000ff\x07$ ");
    pane.focus();
    let blue = Rgb { r: 0, g: 0, b: 255 };
    assert_eq!(painted_in(&mut pane, blue).len(), 1);

    pane.compose(WIDE_PAIR);

    assert!(painted_in(&mut pane, blue).is_empty());
}

#[test]
fn text_composed_past_the_right_edge_moves_left_to_stay_in_view() {
    let mut pane = PointedPane::printing(HIDDEN_CURSOR);
    let columns = pane.columns();
    pane.print(&format!("\x1b[1;{columns}H"));
    let color = pane.text_color();
    let cell = pane.cell_pixels();
    let grid_left = pane.grid_left_pixels();

    pane.compose("に");

    let [(left, _, right, _)] = painted_in(&mut pane, color)[..] else {
        panic!("not one underline");
    };
    let last_two = f32::from(columns - 2);
    assert_eq!((left - grid_left) / cell.0, last_two);
    assert_eq!((right - grid_left) / cell.0, f32::from(columns));
}
