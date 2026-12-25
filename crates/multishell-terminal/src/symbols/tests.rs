use std::cell::Cell;

use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;
use multishell_ui::appearance::EMBEDDED_REGULAR;

use super::*;
use crate::config::{CodePointFont, FontSettings, MetricAdjustments};
use crate::frame::FrameCell;
use crate::grid_geometry::{CellMetrics, FaceMetrics};
use crate::terminal_font::{ChosenFont, TerminalFont, terminal_fonts};

const FOLDER: char = '\u{f07b}';
const ARROW: char = '→';
const COLUMNS: usize = 4;

fn row(text: &str) -> FrameRow {
    let mut row = FrameRow::default();
    let characters = text.chars().map(Some).chain(std::iter::repeat(None));
    for character in characters.take(COLUMNS) {
        let start = row.text.len() as u32;
        row.text.extend(character);
        row.cells.push(FrameCell {
            text: start..row.text.len() as u32,
            foreground: Rgb { r: 0, g: 0, b: 0 },
            background: None,
            bold: false,
            italic: false,
            faint: false,
            underline: Underline::None,
            underline_color: None,
            overline: false,
            strikethrough: false,
            width: CellWidth::Narrow,
            is_selected: false,
            background_stays_solid: false,
        });
    }
    row
}

fn cells_of(text: &str, index: usize) -> Option<u8> {
    let row = row(text);
    let shown = row.cell_text(&row.cells[index]);
    SymbolCell::new(shown, &row, index).map(|it| it.cells)
}

#[test]
fn a_symbol_runs_over_a_blank_after_it_and_over_nothing_else() {
    for (text, index, cells) in [
        ("\u{f07b}", 0, 2),
        ("\u{f07b}z", 0, 1),
        ("\u{f07b} z", 0, 2),
        ("\u{f07b}\u{2002}z", 0, 2),
        ("\u{f07b}\u{a0}z", 0, 1),
        ("   \u{f07b}", 3, 1),
        ("z\u{f07b}", 1, 2),
        ("\u{f07b}\u{f07b}", 0, 1),
        ("\u{f07b}\u{f07b}", 1, 1),
        ("\u{f07b} \u{f07b}", 2, 2),
        ("\u{f07b}\u{e0b0}", 0, 1),
        ("\u{e0b0}\u{f07b}", 1, 2),
        ("\u{e0c0}", 0, 2),
    ] {
        assert_eq!(cells_of(text, index), Some(cells), "{text:?} at {index}");
    }
}

#[test]
fn a_wide_symbol_has_both_its_cells_and_text_is_no_symbol() {
    let mut wide = row("\u{1f4c1}zz");
    wide.cells[0].width = CellWidth::Wide;

    let symbol = SymbolCell::new("\u{1f4c1}", &wide, 0).unwrap();

    assert_eq!(symbol.cells, 2);
    for text in ["a", "é", "漢", "─"] {
        assert_eq!(cells_of(text, 0), None, "{text}");
    }
    assert_eq!(SymbolCell::new("\u{2764}\u{fe0f}", &row("z"), 0), None);
}

#[test]
fn every_character_with_a_rule_is_looked_up() {
    let missed: Vec<char> = (0..=0x10ffff)
        .filter_map(char::from_u32)
        .filter(|it| nerd_font_rule(*it).is_some() && !has_fit_rule(*it))
        .collect();

    assert!(missed.is_empty(), "{missed:?}");
}

fn metrics(adjustments: &MetricAdjustments) -> SymbolMetrics {
    let face = FaceMetrics {
        advance: 15.6,
        ascent: 26.52,
        descent: 7.8,
    };
    let cell = CellMetrics::new(face, adjustments, 2.0);
    SymbolMetrics::new(cell, 26.0, 18.98, adjustments)
}

fn symbols_in(chosen: Option<&str>, settings: &FontSettings) -> FittedSymbols {
    let chosen = ChosenFont {
        family: chosen.map(str::to_owned),
        size: 13.0,
    };
    let installed = ["Chosen", "Icons", "Mapped"].map(str::to_owned);
    let fonts = terminal_fonts(&chosen, settings, &installed, |_, _| None);
    FittedSymbols::new(Rc::new(fonts), metrics(&MetricAdjustments::default()))
}

fn files_of(fonts: &[(&str, &[u8])]) -> SymbolFontFiles {
    let mut files = SymbolFontFiles::default();
    for (family, data) in fonts {
        files.add_for_test(&TerminalFont::regular_for_test(family), data);
    }
    files
}

fn in_one_cell(character: char) -> SymbolCell {
    SymbolCell {
        character,
        cells: 1,
        is_bold: false,
        is_italic: false,
        is_asked_for_as_text: false,
    }
}

/// The family `character` is drawn from, `None` where GPUI is left to draw it.
fn source(symbols: &mut FittedSymbols, files: &SymbolFontFiles, character: char) -> Option<String> {
    let is_in_no_font = |_: &Font, _| false;
    let sprite = symbols.sprite(in_one_cell(character), files, is_in_no_font)?;
    sprite.name.split('/').nth(1).map(str::to_owned)
}

#[test]
fn a_symbol_the_chosen_font_lacks_comes_from_an_embedded_one() {
    let settings = FontSettings::default();

    let mut with_text = symbols_in(Some("Chosen"), &settings);
    let text = files_of(&[("Chosen", EMBEDDED_REGULAR)]);
    let mut with_icons = symbols_in(Some("Chosen"), &settings);
    let icons = files_of(&[("Chosen", EMBEDDED_SYMBOLS)]);

    let from = |family: &str| Some(family.to_owned());
    assert_eq!(
        source(&mut with_text, &text, FOLDER),
        from("Symbols Nerd Font")
    );
    assert_eq!(
        source(&mut with_icons, &icons, ARROW),
        from(EMBEDDED_FAMILY)
    );
}

#[test]
fn an_emoji_no_chosen_font_has_is_left_to_the_systems_emoji() {
    let mut symbols = symbols_in(Some("Chosen"), &FontSettings::default());
    let unread = files_of(&[]);

    assert_eq!(source(&mut symbols, &unread, '⚡'), None);
    assert!(source(&mut symbols, &unread, '♥').is_some());
}

#[test]
fn an_emoji_asked_for_as_text_comes_from_an_embedded_font_where_the_chosen_one_lacks_it() {
    let mut symbols = symbols_in(Some("Chosen"), &FontSettings::default());

    let as_text = SymbolCell::new("⚡\u{fe0e}", &row("z"), 0).unwrap();
    let sprite = symbols.sprite(as_text, &files_of(&[]), |_, _| false);

    let name = sprite.unwrap().name.to_string();
    assert!(name.contains(EMBEDDED_FAMILY), "{name}");
}

#[test]
fn a_symbol_the_chosen_font_has_stays_in_it_and_is_left_alone_where_it_fits() {
    let settings = FontSettings::default();

    let mut with_icons = symbols_in(Some("Chosen"), &settings);
    let icons = files_of(&[("Chosen", EMBEDDED_SYMBOLS)]);
    let mut embedded = symbols_in(None, &settings);

    assert_eq!(
        source(&mut with_icons, &icons, FOLDER).as_deref(),
        Some("Chosen")
    );
    assert_eq!(source(&mut embedded, &files_of(&[]), ARROW), None);
}

#[test]
fn the_font_a_symbol_is_mapped_to_goes_before_the_chosen_one_and_that_before_its_fallbacks() {
    let mut settings = FontSettings::default();
    settings.families.regular = ["Chosen", "Icons"].map(str::to_owned).to_vec();
    settings.code_point_fonts = vec![CodePointFont {
        code_points: 0xf07b..=0xf07b,
        family: "Mapped".to_owned(),
    }];
    let icons_everywhere = files_of(&[
        ("Chosen", EMBEDDED_SYMBOLS),
        ("Icons", EMBEDDED_SYMBOLS),
        ("Mapped", EMBEDDED_SYMBOLS),
    ]);
    let icons_behind = files_of(&[("Chosen", EMBEDDED_REGULAR), ("Icons", EMBEDDED_SYMBOLS)]);
    let not_mapped = '\u{f07c}';

    let mut everywhere = symbols_in(None, &settings);
    let mut behind = symbols_in(None, &settings);

    let family = |symbols: &mut FittedSymbols, files, character| {
        source(symbols, files, character).unwrap_or_default()
    };
    assert_eq!(family(&mut everywhere, &icons_everywhere, FOLDER), "Mapped");
    assert_eq!(
        family(&mut everywhere, &icons_everywhere, not_mapped),
        "Chosen"
    );
    assert_eq!(family(&mut behind, &icons_behind, not_mapped), "Icons");
}

#[test]
fn a_font_still_to_be_read_draws_what_it_has_itself_and_is_fitted_once_read() {
    let mut symbols = symbols_in(Some("Chosen"), &FontSettings::default());
    let unread = SymbolFontFiles::default();

    let asked = Cell::new(0);
    for _ in 0..2 {
        let drawn = symbols.sprite(in_one_cell(FOLDER), &unread, |_, _| {
            asked.set(asked.get() + 1);
            true
        });
        assert_eq!(drawn, None);
    }
    let wanted = symbols.take_unread_fonts();
    let read = files_of(&[("Chosen", EMBEDDED_SYMBOLS)]);

    assert_eq!(asked.get(), 1);
    assert_eq!(wanted, [TerminalFont::regular_for_test("Chosen")]);
    assert_eq!(
        source(&mut symbols, &read, FOLDER).as_deref(),
        Some("Chosen")
    );
    assert!(symbols.take_unread_fonts().is_empty());
}

#[test]
fn an_icon_is_as_tall_as_the_user_has_icons() {
    let adjustments = |percent| {
        let mut adjustments = MetricAdjustments::default();
        adjustments.apply("adjust-icon-height", percent).unwrap();
        adjustments
    };

    let usual = metrics(&MetricAdjustments::default());
    let halved = metrics(&adjustments("-50%"));

    assert_eq!(halved.icon_height, usual.icon_height / 2.0);
    assert_eq!(
        halved.icon_height_in_one_cell,
        usual.icon_height_in_one_cell / 2.0
    );
    assert_eq!(halved.face_height, usual.face_height);
}
