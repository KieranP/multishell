use gpui::EntityInputHandler;
use libghostty_vt::color::Rgb;
use multishell_platform::discarded_compositions_for_test;

use super::drawn_cells::{HIDDEN_CURSOR, painted_in};
use super::program_keys::ListeningProgram;
use super::*;

const WIDE_PAIR: &str = "にほ";

impl PointedPane {
    pub(super) fn compose(&mut self, text: &str) {
        self.pane.update(|pane, window, cx| {
            pane.replace_and_mark_text_in_range(None, text, None, window, cx);
        });
        self.visual.run_until_parked();
    }

    pub(super) fn commit(&mut self, text: &str) {
        self.pane.update(|pane, window, cx| {
            pane.replace_text_in_range(None, text, window, cx);
        });
        self.visual.run_until_parked();
    }

    /// Left from the grid's, top from the grid's, and width, in cells.
    fn candidates_for(&mut self, range: std::ops::Range<usize>) -> (f32, f32, f32) {
        self.pane.update(|pane, window, cx| {
            let layout = pane.layout.unwrap();
            let place = pane
                .bounds_for_range(range, layout.bounds, window, cx)
                .unwrap();
            let from_grid = place.origin - layout.grid_origin();
            (
                f32::from(from_grid.x) / layout.cell.width,
                f32::from(from_grid.y) / layout.cell.height,
                f32::from(place.size.width) / layout.cell.width,
            )
        })
    }

    pub(super) fn text_color(&mut self) -> Rgb {
        self.pane.update(|pane, _, _| pane.colors.foreground)
    }

    fn theme_background(&mut self) -> Rgb {
        self.pane.update(|pane, _, _| pane.colors.background)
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
fn text_is_composed_in_the_text_colour_the_program_set_or_reversed() {
    let blue = Rgb { r: 0, g: 0, b: 255 };
    let background = PointedPane::printing("").theme_background();
    for (output, color) in [("\x1b]10;#0000ff\x07", blue), ("\x1b[?5h", background)] {
        let mut pane = PointedPane::printing(&format!("{HIDDEN_CURSOR}{output}"));
        let cell = pane.cell_pixels();

        pane.compose(WIDE_PAIR);

        let [(left, _, right, _)] = painted_in(&mut pane, color)[..] else {
            panic!("not one underline");
        };
        assert_eq!(right - left, 4.0 * cell.0);
    }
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

#[test]
fn an_arrow_the_input_method_commits_on_and_hands_back_still_moves_the_caret() {
    let mut program = ListeningProgram::printing("");

    program.pane.compose("か");
    program.pane.commit("か");
    program.pane.visual.simulate_keystrokes("right");

    assert_eq!(program.heard(), "かESC[Cthe end");
}

#[test]
fn a_lone_control_character_committed_while_composing_is_the_input_methods_and_not_sent() {
    let mut program = ListeningProgram::printing("");

    for control in ["\t", "\u{1b}"] {
        program.pane.compose("か");
        program.pane.commit(control);
    }
    program.pane.commit("か");

    assert_eq!(program.heard(), "かthe end");
}

#[test]
fn text_being_composed_goes_as_the_keyboard_moves_to_another_part_of_the_window() {
    let mut pane = PointedPane::printing("$ ");
    pane.focus();
    pane.compose(WIDE_PAIR);

    pane.pane.update(|_, window, cx| window.blur(cx));
    pane.visual.run_until_parked();

    assert!(
        pane.pane
            .update(|pane, _, _| pane.keyboard.preedit.is_none())
    );
    let discarded = pane
        .visual
        .update(|_, cx| discarded_compositions_for_test(cx));
    assert_eq!(discarded, 1);
}

#[test]
fn text_being_composed_waits_for_the_return_from_another_app() {
    let mut pane = PointedPane::printing("$ ");
    pane.focus();
    pane.compose(WIDE_PAIR);

    pane.visual.deactivate_window();
    pane.visual.run_until_parked();

    let composed = pane.pane.update(|pane, _, _| pane.keyboard.preedit.clone());
    assert_eq!(composed.as_deref(), Some(WIDE_PAIR));
}
