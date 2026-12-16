use libghostty_vt::color::Rgb;

use super::drawn_cells::{HIDDEN_CURSOR, painted_in};
use super::*;

const NARROW_FONT: FontId = FontId(1);
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };
const BLUE_CURSOR: &str = "\x1b]12;#0000ff\x07";

fn shaped(ghostty_config: &str, output: &str) -> (PointedPane, Vec<(String, FontId)>) {
    let text_system = Arc::new(TwoFamilies::new());
    let drawn = DrawnPane::drawn_by(text_system.clone(), ghostty_config, (None, 13.0));
    let mut pane = PointedPane::showing(drawn, output);
    pane.focus();
    let shaped = text_system.shaped.lock().unwrap().clone();
    (pane, shaped)
}

fn font_of(shaped: &[(String, FontId)], text: &str) -> Option<FontId> {
    shaped.iter().find(|(it, _)| it == text).map(|it| it.1)
}

#[test]
fn bold_text_is_drawn_in_the_bold_family_and_the_rest_in_the_regular_one() {
    let config = format!("font-family = {NARROW_FAMILY}\nfont-family-bold = {WIDE_FAMILY}\n");

    let (_pane, shaped) = shaped(&config, "plain \x1b[1mbold\x1b[0m \x1b[3mitalic");

    assert_eq!(font_of(&shaped, "plain"), Some(NARROW_FONT));
    assert_eq!(font_of(&shaped, "bold"), Some(WIDE_FONT));
    assert_eq!(font_of(&shaped, "italic"), Some(NARROW_FONT));
}

#[test]
fn a_mapped_character_is_drawn_in_its_font_unless_that_font_lacks_it() {
    let config = format!("font-codepoint-map = U+30-U+39,U+2500-U+2502={WIDE_FAMILY}\n");

    let (_pane, shaped) = shaped(&config, &format!("{HIDDEN_CURSOR}a5b│─"));

    assert_eq!(font_of(&shaped, "a"), Some(NARROW_FONT));
    assert_eq!(font_of(&shaped, "5"), Some(WIDE_FONT));
    assert_eq!(font_of(&shaped, "│"), Some(WIDE_FONT));
    assert_eq!(font_of(&shaped, "─"), None);
}

#[test]
fn a_ligature_stays_whole_under_the_cursor_where_the_user_says_so() {
    let output = "=>\x1b[1;1H";

    let (_pane, broken) = shaped("", output);
    let (_pane, whole) = shaped("font-shaping-break = no-cursor", output);

    assert_eq!(font_of(&broken, "=>"), None);
    assert_eq!(font_of(&whole, "=>"), Some(NARROW_FONT));
}

#[test]
fn a_taller_cell_keeps_the_cursor_the_height_of_its_text_and_in_the_middle() {
    let (mut pane, _) = shaped("adjust-cell-height = 10", BLUE_CURSOR);
    let first_row = pane.first_row_pixels();

    let drawn = painted_in(&mut pane, BLUE);

    assert_eq!(pane.cell_pixels().1, 44.0);
    let [(_, top, _, bottom)] = drawn[..] else {
        panic!("not one cursor: {drawn:?}");
    };
    assert_eq!((top - first_row, bottom - top), (5.0, 34.0));
}
