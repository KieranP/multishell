use libghostty_vt::color::Rgb;

use super::mouse_settings::configure;
use super::*;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };
const RED_TEXT: &str = "\x1b[38;2;255;0;0m";
const BLUE_LINE: &str = "\x1b[58;2;0;0;255m";
pub(super) const HIDDEN_CURSOR: &str = "\x1b[?25l";

/// Left, top, right and bottom in device pixels.
pub(super) type Edges = (f32, f32, f32, f32);

pub(super) fn painted_in(pane: &mut PointedPane, color: Rgb) -> Vec<Edges> {
    pane.visual.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .filter(|quad| quad.background == hsla(color).into())
            .map(|quad| {
                let bounds = quad.bounds;
                (
                    bounds.left().0,
                    bounds.top().0,
                    bounds.right().0,
                    bounds.bottom().0,
                )
            })
            .collect()
    })
}

#[test]
fn a_program_that_sets_its_background_or_reverses_its_screen_colours_the_whole_pane() {
    let text = PointedPane::printing("").text_color();
    for (output, color) in [("\x1b]11;#0000ff\x07", BLUE), ("\x1b[?5h", text)] {
        let mut pane = PointedPane::printing(&format!("{HIDDEN_CURSOR}{output}"));
        let whole = pane
            .visual
            .update(|window, _| window.viewport_size().scale(window.scale_factor()));

        let drawn = painted_in(&mut pane, color);

        assert_eq!(drawn, [(0.0, 0.0, whole.width.0, whole.height.0)]);
    }
}

#[test]
fn full_blocks_meet_with_no_gap_at_a_fractional_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let blocks = format!("{HIDDEN_CURSOR}{RED_TEXT}██████\r\n██████");
        let mut pane = PointedPane::printing(&blocks);
        pane.visual.simulate_scale_factor_change(scale);
        pane.visual.run_until_parked();

        let drawn = painted_in(&mut pane, RED);

        assert_eq!(drawn.len(), 12);
        for (index, (left, top, right, bottom)) in drawn.iter().enumerate() {
            if index % 6 != 5 {
                assert_eq!(*right, drawn[index + 1].0, "at {scale}");
            }
            if index < 6 {
                assert_eq!(*bottom, drawn[index + 6].1, "at {scale}");
            }
            assert_eq!((left.fract(), top.fract()), (0.0, 0.0));
        }
    }
}

#[test]
fn an_underline_is_drawn_in_its_own_colour_across_the_words_and_the_gap_between_them() {
    let mut pane = PointedPane::printing(&format!("{HIDDEN_CURSOR}{BLUE_LINE}\x1b[4mab cd"));
    let cell = pane.cell_pixels();

    let [(left, top, right, bottom)] = painted_in(&mut pane, BLUE)[..] else {
        panic!("not one line");
    };

    assert_eq!(right - left, 5.0 * cell.0);
    assert_eq!(bottom - top, 2.0);
}

#[test]
fn a_double_underline_is_two_lines_and_an_overline_tops_its_cells() {
    let double = format!("{HIDDEN_CURSOR}{BLUE_LINE}\x1b[4:2mab");
    let over = format!("{HIDDEN_CURSOR}{RED_TEXT}\x1b[53mab");

    let doubled = painted_in(&mut PointedPane::printing(&double), BLUE);
    let mut pane = PointedPane::printing(&over);
    let first_row = pane.first_row_pixels();
    let overline = painted_in(&mut pane, RED);

    assert_eq!(doubled.len(), 2);
    assert_eq!(doubled[1].1 - doubled[0].1, 4.0);
    assert_eq!(overline.len(), 1);
    assert_eq!(overline[0].1, first_row);
}

#[test]
fn under_a_block_cursor_a_line_takes_the_cursors_text_colour() {
    let mut pane = PointedPane::printing(&format!("{BLUE_LINE}\x1b[4mabc\x1b[1;2H"));
    pane.focus();
    let cell = pane.cell_pixels();

    let drawn: Vec<f32> = painted_in(&mut pane, BLUE)
        .iter()
        .map(|(left, _, right, _)| right - left)
        .collect();

    assert_eq!(drawn, [cell.0, cell.0]);
}

#[test]
fn a_bar_cursor_is_drawn_over_the_character_it_touches_and_a_block_under_it() {
    let last_drawn = |shape: &str| {
        let output = format!("\x1b]12;#0000ff\x07{RED_TEXT}██\x1b[1;2H\x1b[{shape} q");
        let mut pane = PointedPane::printing(&output);
        pane.focus();
        pane.visual.update(|window, _| {
            let quads = window.painted_quads();
            let last = |color: Rgb| {
                let is_drawn = |quad: &gpui::Quad| quad.background == hsla(color).into();
                quads.iter().rposition(is_drawn).unwrap()
            };
            if last(BLUE) > last(RED) { BLUE } else { RED }
        })
    };

    assert_eq!(last_drawn("6"), BLUE);
    assert_eq!(last_drawn("2"), RED);
}

#[test]
fn a_cursor_is_as_see_through_as_the_user_says_while_its_pane_has_the_keyboard() {
    let mut pane = PointedPane::printing("\x1b]12;#0000ff\x07\x1b[2 q");
    pane.focus();
    assert_eq!(painted_in(&mut pane, BLUE).len(), 1);

    configure(&mut pane, |settings| settings.cursor_opacity = 0.5);
    pane.pane
        .window
        .update(&mut pane.pane.cx, |_, _, cx| cx.notify())
        .unwrap();
    pane.visual.run_until_parked();

    assert_eq!(painted_in(&mut pane, BLUE), []);
    let half = hsla(BLUE).opacity(0.5);
    let is_half_drawn = pane.visual.update(|window, _| {
        let quads = window.painted_quads();
        quads.iter().any(|quad| quad.background == half.into())
    });
    assert!(is_half_drawn);
}

#[test]
fn a_link_over_a_program_holding_the_mouse_shows_the_hand_and_no_underline() {
    let mut pane = PointedPane::printing(&format!("{HIDDEN_CURSOR}\x1b[38;2;0;0;255m{LINK_LINE}"));
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert_eq!(painted_in(&mut pane, BLUE).len(), 1);

    pane.print("\x1b[?1000h");

    assert!(pane.shows_hand());
    assert!(painted_in(&mut pane, BLUE).is_empty());
    let with_shift = Modifiers {
        shift: true,
        ..link_key
    };
    pane.hover(LINK_COLUMN, with_shift);
    assert_eq!(painted_in(&mut pane, BLUE).len(), 1);
}

impl PointedPane {
    pub(super) fn cell_pixels(&mut self) -> (f32, f32) {
        let cell = self.pane_layout().cell;
        (cell.width * 2.0, cell.height * 2.0)
    }

    pub(super) fn grid_left_pixels(&mut self) -> f32 {
        let layout = self.pane_layout();
        (f32::from(layout.bounds.left()) + layout.insets.left) * 2.0
    }

    pub(super) fn columns(&mut self) -> u16 {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| {
                pane.screen.as_ref().unwrap().size().columns
            })
            .unwrap()
    }

    pub(super) fn first_row_pixels(&mut self) -> f32 {
        let layout = self.pane_layout();
        (f32::from(layout.bounds.top()) + layout.insets.top) * 2.0
    }

    fn pane_layout(&mut self) -> PaneLayout {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| pane.layout.unwrap())
            .unwrap()
    }
}
