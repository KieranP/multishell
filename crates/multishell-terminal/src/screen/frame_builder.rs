use std::sync::Arc;

use libghostty_vt::Terminal;
use libghostty_vt::color::Rgb;
use libghostty_vt::error::Error;
use libghostty_vt::render::{
    CellIteration, CellIterator, Colors, Cursor, CursorViewport, Dirty, RenderState, RowIteration,
    RowIterator, Snapshot,
};
use libghostty_vt::screen::{CellWide, RowSemanticPrompt};
use libghostty_vt::style::{Style, StyleColor, Underline};
use libghostty_vt::terminal::CursorStyle;

use super::images::ImageReader;
use crate::config::{BoldColor, CellColor, TerminalSettings};
use crate::frame::{CellWidth, Frame, FrameCell, FrameCursor, FrameCursorShape, FrameRow};
use crate::grid_geometry::GridCell;
use crate::terminal_colors::TerminalColors;

/// What decides a row's colours beyond its own cells.
struct RowLook<'a> {
    colors: &'a Colors,
    theme: &'a TerminalColors,
    bold_color: Option<BoldColor>,
    minimum_contrast: f64,
}

pub(super) struct FrameBuilder {
    render: RenderState<'static>,
    row_iterator: RowIterator<'static>,
    cell_iterator: CellIterator<'static>,
    image_reader: ImageReader,
    frame: Frame,
    is_frame_stale: bool,
    is_at_password_prompt: bool,
    colors: TerminalColors,
    bold_color: Option<BoldColor>,
    minimum_contrast: f32,
    #[cfg(test)]
    frames_built: usize,
}

impl FrameBuilder {
    pub(super) fn new(settings: &TerminalSettings, colors: &TerminalColors) -> Result<Self, Error> {
        Ok(FrameBuilder {
            render: RenderState::new()?,
            row_iterator: RowIterator::new()?,
            cell_iterator: CellIterator::new()?,
            image_reader: ImageReader::new()?,
            frame: Frame::default(),
            is_frame_stale: true,
            is_at_password_prompt: false,
            colors: colors.clone(),
            bold_color: settings.bold_color,
            minimum_contrast: settings.minimum_contrast,
            #[cfg(test)]
            frames_built: 0,
        })
    }

    pub(super) fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Something all of the frame depends on changed.
    pub(super) fn mark_stale(&mut self) {
        self.is_frame_stale = true;
    }

    pub(super) fn is_stale(&self) -> bool {
        self.is_frame_stale
    }

    pub(super) fn set_colors(&mut self, colors: &TerminalColors) {
        self.colors = colors.clone();
        self.is_frame_stale = true;
    }

    pub(super) fn set_settings(&mut self, settings: &TerminalSettings) {
        self.bold_color = settings.bold_color;
        self.minimum_contrast = settings.minimum_contrast;
        self.is_frame_stale = true;
    }

    /// Ghostty draws its cursor as a lock there. Whether that is a change.
    pub(super) fn set_at_password_prompt(&mut self, is_at_password_prompt: bool) -> bool {
        std::mem::replace(&mut self.is_at_password_prompt, is_at_password_prompt)
            != is_at_password_prompt
    }

    #[cfg(test)]
    pub(super) fn colors(&self) -> &TerminalColors {
        &self.colors
    }

    #[cfg(test)]
    pub(super) fn frames_built(&self) -> usize {
        self.frames_built
    }

    #[cfg(test)]
    pub(super) fn has_no_image_pixels(&self) -> bool {
        self.image_reader.has_no_pixels()
    }

    /// Copies only the rows libghostty marks dirty, unless something the
    /// whole frame depends on changed.
    pub(super) fn update(&mut self, terminal: &Terminal<'_>) {
        let Self {
            render,
            row_iterator,
            cell_iterator,
            image_reader,
            frame,
            is_frame_stale,
            is_at_password_prompt,
            colors: theme,
            bold_color,
            minimum_contrast,
            #[cfg(test)]
            frames_built,
        } = self;
        let Ok(snapshot) = render.update(terminal) else {
            return;
        };
        let Ok(colors) = snapshot.colors() else {
            return;
        };
        #[cfg(test)]
        {
            *frames_built += 1;
        }
        let look = RowLook {
            colors: &colors,
            theme,
            bold_color: *bold_color,
            minimum_contrast: f64::from(*minimum_contrast),
        };
        frame.background = colors.background;
        update_rows(
            &mut frame.rows,
            std::mem::take(is_frame_stale),
            &snapshot,
            row_iterator,
            cell_iterator,
            &look,
        );
        image_reader.update(terminal, &snapshot, &mut frame.images);
        let cursor = snapshot.cursor().ok();
        let place = cursor.as_ref().and_then(|cursor| cursor.viewport);
        frame.cursor_cell = place.map(first_cell_at);
        let text_color = match theme.cursor_text {
            None => colors.background,
            Some(CellColor::Color(color)) => color,
            Some(cell_color) => {
                let (foreground, background) = place
                    .and_then(|place| {
                        let rows = row_iterator.update(&snapshot).ok()?;
                        own_colors_at(place, rows, cell_iterator, &look)
                    })
                    .unwrap_or((colors.foreground, None));
                cell_color.of_cell(foreground, background.unwrap_or(colors.background))
            }
        };
        let color = colors.cursor.unwrap_or(theme.cursor);
        frame.cursor = cursor.and_then(|cursor| {
            let is_locked = *is_at_password_prompt;
            shown_cursor(&cursor, &frame.rows, is_locked, color, text_color)
        });
    }
}

/// The rows are left as they are where libghostty hands none over.
fn update_rows(
    shown: &mut Vec<Arc<FrameRow>>,
    is_frame_stale: bool,
    snapshot: &Snapshot<'static, '_>,
    row_iterator: &mut RowIterator<'static>,
    cell_iterator: &mut CellIterator<'static>,
    look: &RowLook<'_>,
) {
    let rows = usize::from(snapshot.rows().unwrap_or(0));
    let columns = usize::from(snapshot.cols().unwrap_or(0));
    let dirty = snapshot.dirty().unwrap_or(Dirty::Full);
    let rebuilds_all = is_frame_stale || dirty == Dirty::Full || shown.len() != rows;
    shown.resize_with(rows, Default::default);
    if !rebuilds_all && dirty == Dirty::Clean {
        return;
    }
    let Ok(mut row_iteration) = row_iterator.update(snapshot) else {
        return;
    };
    for shown_row in shown {
        let Some(row) = row_iteration.next() else {
            break;
        };
        if (rebuilds_all || row.dirty().unwrap_or(true))
            && let Ok(mut cells) = cell_iterator.update(row)
        {
            let mut built = build_row(&mut cells, columns, look);
            built.extends_over_padding &= !matches!(
                row.raw_row().and_then(|raw| raw.semantic_prompt()),
                Ok(RowSemanticPrompt::Prompt | RowSemanticPrompt::Continuation)
            );
            *shown_row = Arc::new(built);
            let _clean_already = row.set_dirty(false);
        }
    }
    let _clean_already = snapshot.clean();
}

/// The one that draws the character, where the cursor is on a wide one's second.
fn first_cell_at(place: CursorViewport) -> GridCell {
    GridCell {
        column: match place.at_wide_tail {
            true => place.x.saturating_sub(1),
            false => place.x,
        },
        row: place.y,
    }
}

/// `None` out of view, and where the program hid it but at a password prompt.
fn shown_cursor(
    cursor: &Cursor,
    rows: &[Arc<FrameRow>],
    is_at_password_prompt: bool,
    color: Rgb,
    text_color: Rgb,
) -> Option<FrameCursor> {
    let place = cursor.viewport?;
    if !cursor.visible && !is_at_password_prompt {
        return None;
    }
    let shape = match cursor.visual_style {
        _ if is_at_password_prompt => FrameCursorShape::Lock,
        CursorStyle::Bar => FrameCursorShape::Bar,
        CursorStyle::Underline => FrameCursorShape::Underline,
        CursorStyle::BlockHollow => FrameCursorShape::BlockHollow,
        _ => FrameCursorShape::Block,
    };
    let under = rows
        .get(usize::from(place.y))
        .and_then(|row| row.cells.get(usize::from(place.x)));
    let GridCell { column, row } = first_cell_at(place);
    Some(FrameCursor {
        column,
        row,
        shape,
        blinks: cursor.blinking && !is_at_password_prompt,
        is_wide: place.at_wide_tail || under.is_some_and(|cell| cell.width == CellWidth::Wide),
        color,
        text_color,
    })
}

fn program_background(cell: &CellIteration<'_, '_>) -> Option<Rgb> {
    cell.bg_color().ok().flatten()
}

/// The cell's text colour and background as its program chose them, before the
/// selection and `minimum-contrast` change them.
fn own_colors(
    cell: &CellIteration<'_, '_>,
    style: &Style,
    background: Option<Rgb>,
    look: &RowLook<'_>,
) -> (Rgb, Option<Rgb>) {
    let mut foreground = cell
        .fg_color()
        .ok()
        .flatten()
        .unwrap_or(look.colors.foreground);
    if style.bold
        && let Some(bold_color) = look.bold_color
    {
        foreground = match (style.fg_color, bold_color) {
            (StyleColor::Palette(index), _) if index.0 < 8 => {
                look.colors.palette[usize::from(index.0) + 8]
            }
            (StyleColor::None | StyleColor::Rgb(_), BoldColor::Color(color))
                if foreground == look.colors.foreground =>
            {
                color
            }
            _ => foreground,
        };
    }
    match style.inverse {
        true => (
            background.unwrap_or(look.colors.background),
            Some(foreground),
        ),
        false => (foreground, background),
    }
}

fn own_colors_at(
    place: CursorViewport,
    mut rows: RowIteration<'static, '_>,
    cells: &mut CellIterator<'static>,
    look: &RowLook<'_>,
) -> Option<(Rgb, Option<Rgb>)> {
    for _above in 0..place.y {
        rows.next()?;
    }
    let mut cells = cells.update(rows.next()?).ok()?;
    cells.select(place.x).ok()?;
    let style = cells.style().unwrap_or_default();
    let background = program_background(&cells);
    Some(own_colors(&cells, &style, background, look))
}

fn build_row(cells: &mut CellIteration<'_, '_>, columns: usize, look: &RowLook<'_>) -> FrameRow {
    let mut row = FrameRow {
        text: String::with_capacity(columns),
        cells: Vec::with_capacity(columns),
        extends_over_padding: true,
    };
    let mut grapheme = String::new();
    while let Some(cell) = cells.next() {
        let width = match cell.raw_cell().and_then(|raw| raw.wide()) {
            Ok(CellWide::Wide) => CellWidth::Wide,
            Ok(CellWide::SpacerTail | CellWide::SpacerHead) => CellWidth::Spacer,
            _ => CellWidth::Narrow,
        };
        let style = cell.style().unwrap_or_default();
        grapheme.clear();
        let _blank = cell.graphemes_utf8(&mut grapheme);
        let start = row.text.len() as u32;
        if !style.invisible && !grapheme.starts_with(IMAGE_PLACEHOLDER) {
            row.text.push_str(&grapheme);
        }
        let end = row.text.len() as u32;

        let program_background = program_background(cell);
        let (mut foreground, mut background) = own_colors(cell, &style, program_background, look);
        let is_selected = cell.is_selected().unwrap_or(false);
        if is_selected {
            let behind = background.unwrap_or(look.colors.background);
            foreground = look
                .theme
                .selection_foreground
                .map_or(foreground, |text| text.of_cell(foreground, behind));
            background = Some(look.theme.selection_background);
        } else if grapheme.starts_with(FULL_BLOCK) && !style.faint && !style.invisible {
            background = background.map(|_| foreground);
        }
        let is_coloured = program_background.is_some_and(|color| color != look.colors.background);
        row.extends_over_padding &= is_coloured && !grapheme.starts_with(is_powerline_shape);
        let mut underline_color = match style.underline_color {
            StyleColor::None => None,
            StyleColor::Palette(index) => Some(look.colors.palette[usize::from(index.0)]),
            StyleColor::Rgb(color) => Some(color),
        };
        if look.minimum_contrast > 1.0 {
            let behind = background.unwrap_or(look.colors.background);
            let readable = |color: Rgb| with_contrast(color, behind, look.minimum_contrast);
            underline_color = Some(readable(underline_color.unwrap_or(foreground)));
            if !grapheme.chars().next().is_some_and(is_graphic) {
                foreground = readable(foreground);
            }
        }
        // As in xterm and Ghostty, hidden text is hidden with its lines.
        let shows_lines = !style.invisible;
        row.cells.push(FrameCell {
            text: start..end,
            foreground,
            background,
            bold: style.bold,
            italic: style.italic,
            faint: style.faint,
            underline: match shows_lines {
                true => style.underline,
                false => Underline::None,
            },
            underline_color,
            overline: style.overline && shows_lines,
            strikethrough: style.strikethrough && shows_lines,
            width,
            is_selected,
            background_stays_solid: is_selected || style.inverse,
        });
    }
    row
}

/// The Kitty graphics protocol's, which says which piece of an image goes in
/// its cell and is drawn as nothing itself.
const IMAGE_PLACEHOLDER: char = '\u{10EEEE}';

/// Hides its cell's background, so the padding beside it takes its colour.
const FULL_BLOCK: char = '█';

/// Fitted to its cell, so its row stops short of the padding, as in Ghostty.
fn is_powerline_shape(character: char) -> bool {
    matches!(
        character,
        '\u{e0b0}'..='\u{e0c8}' | '\u{e0ca}' | '\u{e0cc}'..='\u{e0d2}' | '\u{e0d4}'
    )
}

/// A character that draws a picture, whose colours `minimum-contrast` leaves
/// alone, as in Ghostty: a Powerline arrow has to match the bar it ends.
fn is_graphic(character: char) -> bool {
    matches!(
        u32::from(character),
        0x2500..=0x259F | 0xE0B0..=0xE0D7 | 0x1CC00..=0x1CEBF | 0x1FB00..=0x1FBFF
    )
}

/// `minimum-contrast`: text too close to its background is drawn in black or
/// white, whichever stands out more, as Ghostty does.
fn with_contrast(foreground: Rgb, background: Rgb, minimum: f64) -> Rgb {
    if foreground.contrast(background) >= minimum {
        return foreground;
    }
    let white = Rgb {
        r: 0xff,
        g: 0xff,
        b: 0xff,
    };
    let black = Rgb::default();
    if white.contrast(background) > black.contrast(background) {
        white
    } else {
        black
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::screen_of;

    #[test]
    fn a_frame_holds_each_rows_text_and_its_cells_styles() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"plain \x1b[1;3mbold\x1b[0m");
        let frame = screen.frame();
        let row = &frame.rows[0];
        assert!(row.text.starts_with("plain bold"));
        assert_eq!(row.cells.len(), 20);
        assert!(!row.cells[0].bold);
        assert!(row.cells[6].bold && row.cells[6].italic);
        assert_eq!(row.cell_text(&row.cells[6]), "b");
    }

    #[test]
    fn a_wide_character_takes_a_cell_and_a_spacer() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write("漢x".as_bytes());
        let frame = screen.frame();
        let cells = &frame.rows[0].cells;
        assert_eq!(cells[0].width, CellWidth::Wide);
        assert_eq!(cells[1].width, CellWidth::Spacer);
        assert_eq!(frame.rows[0].cell_text(&cells[2]), "x");
    }

    #[test]
    fn inverse_swaps_the_colours_and_a_palette_colour_resolves() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write(b"\x1b[31ma\x1b[7mb");
        let frame = screen.frame();
        let cells = &frame.rows[0].cells;
        let red = screen.colors().palette[1];
        assert_eq!(cells[0].foreground, red);
        assert_eq!(cells[0].background, None);
        assert_eq!(cells[1].background, Some(red));
        assert_eq!(cells[1].foreground, frame.background);
    }

    #[test]
    fn hidden_text_keeps_its_background_and_has_no_line_under_through_or_over_it() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write(b"\x1b[41;4;9;53mab\x1b[1D\x1b[8mb");
        let row = screen.frame().rows[0].clone();
        let has_lines = |column: usize| {
            let cell = &row.cells[column];
            let is_underlined = cell.underline != Underline::None;
            [is_underlined, cell.strikethrough, cell.overline]
        };

        assert_eq!(has_lines(0), [true; 3]);
        assert_eq!(has_lines(1), [false; 3]);
        assert_eq!(row.cell_text(&row.cells[1]), "");
        assert_eq!(row.cells[1].background, Some(screen.colors().palette[1]));
    }

    #[test]
    fn text_selected_or_under_the_cursor_can_take_the_cells_own_colours() {
        let settings = TerminalSettings {
            selection_foreground: Some(CellColor::CellBackground),
            cursor_text: Some(CellColor::CellForeground),
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        screen.write(b"\x1b[31;44mx\x1b[H");
        let [red, blue] = [1, 4].map(|slot| screen.colors().palette[slot]);
        assert_eq!(screen.frame().cursor.unwrap().text_color, red);

        screen.select_all();

        assert_eq!(screen.frame().rows[0].cells[0].foreground, blue);
    }

    #[test]
    fn text_under_the_cursor_takes_the_cells_colours_from_before_selection_and_contrast() {
        let cursor_text_over = |cursor_text: CellColor, output: &str| {
            let settings = TerminalSettings {
                cursor_text: Some(cursor_text),
                minimum_contrast: 21.0,
                ..TerminalSettings::default()
            };
            let mut screen = screen_of(10, 2, &settings);
            screen.write(output.as_bytes());
            let unselected = screen.frame().cursor.unwrap().text_color;
            screen.select_all();
            assert!(screen.frame().rows[0].cells[0].is_selected);
            assert_eq!(screen.frame().cursor.unwrap().text_color, unselected);
            let palette = screen.colors().palette;
            palette.iter().position(|color| *color == unselected)
        };
        let [foreground, background] = [CellColor::CellForeground, CellColor::CellBackground];

        assert_eq!(cursor_text_over(foreground, "\x1b[31;44mx\x1b[H"), Some(1));
        assert_eq!(cursor_text_over(background, "\x1b[31;44mx\x1b[H"), Some(4));
        assert_eq!(
            cursor_text_over(foreground, "\x1b[31;44;7mx\x1b[H"),
            Some(4)
        );
        assert_eq!(
            cursor_text_over(background, "a\r\n\x1b[31;44mx\x1b[D"),
            Some(4)
        );
    }

    #[test]
    fn bold_in_a_low_colour_turns_bright_when_the_users_file_says_so() {
        let settings = TerminalSettings {
            bold_color: Some(BoldColor::Bright),
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        screen.write(b"\x1b[1;31mx");
        let frame = screen.frame();
        assert_eq!(
            frame.rows[0].cells[0].foreground,
            screen.colors().palette[9]
        );
    }

    #[test]
    fn a_bold_colour_is_for_text_in_the_default_colour_and_a_low_colour_turns_bright() {
        let bold = Rgb { r: 1, g: 2, b: 3 };
        let settings = TerminalSettings {
            bold_color: Some(BoldColor::Color(bold)),
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        let Rgb { r, g, b } = screen.colors().foreground;
        screen.write(b"\x1b[1ma\x1b[31mb\x1b[91mc\x1b[38;5;100md\x1b[38;2;9;9;9me");
        screen.write(format!("\x1b[38;2;{r};{g};{b}mf\x1b[0mg").as_bytes());
        let row = screen.frame().rows[0].clone();
        let palette = screen.colors().palette;

        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(|column: usize| row.cells[column].foreground),
            [
                bold,
                palette[9],
                palette[9],
                palette[100],
                Rgb { r: 9, g: 9, b: 9 },
                bold,
                Rgb { r, g, b },
            ]
        );
    }

    #[test]
    fn a_selected_or_inverse_cell_stays_solid_where_a_programs_background_may_fade() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write(b"\x1b[44ma\x1b[7mb");
        let mut solid = || {
            let row = screen.frame().rows[0].clone();
            screen.select_all();
            [0, 1].map(|column: usize| row.cells[column].background_stays_solid)
        };

        assert_eq!(solid(), [false, true]);
        assert_eq!(solid(), [true, true]);
    }

    fn top_row(output: &str, is_selected: bool) -> FrameRow {
        let mut screen = screen_of(4, 2, &TerminalSettings::default());
        screen.write(output.as_bytes());
        if is_selected {
            screen.select_all();
        }
        FrameRow::clone(&screen.frame().rows[0])
    }

    #[test]
    fn a_row_a_program_coloured_from_end_to_end_extends_over_the_padding() {
        for output in ["\x1b[44mabcd", "\x1b[44m\x1b[2K", "\x1b[44;7mabcd"] {
            assert!(top_row(output, false).extends_over_padding, "{output:?}");
            assert!(top_row(output, true).extends_over_padding, "{output:?}");
        }
    }

    #[test]
    fn a_prompts_row_and_one_with_a_gap_or_an_arrow_in_its_colour_stay_in_the_grid() {
        for output in [
            "\x1b[44mabc",
            "\x1b[44mab\u{e0b0}d",
            "\x1b]133;A\x07\x1b[44mabcd",
            "\x1b]133;A;k=s\x07\x1b[44mabcd",
        ] {
            assert!(!top_row(output, false).extends_over_padding, "{output:?}");
        }
    }

    #[test]
    fn a_row_coloured_by_a_selection_or_inverse_or_the_default_background_stays_in_the_grid() {
        let settings = TerminalSettings::default();
        let Rgb { r, g, b } = screen_of(4, 2, &settings).colors().background;
        let in_default = format!("\x1b[48;2;{r};{g};{b}mabcd");

        assert!(!top_row("abcd", true).extends_over_padding);
        assert!(!top_row("\x1b[7mabcd", false).extends_over_padding);
        assert!(!top_row(&in_default, false).extends_over_padding);
    }

    #[test]
    fn a_full_block_on_a_background_is_that_background_for_the_padding_to_take() {
        let settings = TerminalSettings::default();
        let colors = screen_of(4, 2, &settings).colors().clone();
        let [red, blue] = [1, 4].map(|slot| Some(colors.palette[slot]));
        let behind_block = |style: &str, is_selected| {
            let output = format!("\x1b[{style}m█");
            top_row(&output, is_selected).cells[0].background
        };

        assert_eq!(behind_block("31;44", false), red);
        assert_eq!(behind_block("31;44;7", false), blue);
        assert_eq!(behind_block("31", false), None);
        assert_eq!(
            behind_block("31;44", true),
            Some(colors.selection_background)
        );
    }

    #[test]
    fn the_cursor_at_a_password_prompt_is_a_steady_lock_even_where_the_program_hid_it() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write(b"\x1b[1 q\x1b[?25l");
        assert!(screen.frame().cursor.is_none());

        screen.set_at_password_prompt(true);
        let cursor = screen.frame().cursor.unwrap();
        assert_eq!(cursor.shape, FrameCursorShape::Lock);
        assert!(!cursor.blinks);

        screen.set_at_password_prompt(false);
        assert!(screen.frame().cursor.is_none());
    }

    #[test]
    fn a_joined_emoji_takes_the_two_cells_unicode_gives_it() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}x".as_bytes());
        let row = screen.frame().rows[0].clone();
        assert_eq!(row.cell_text(&row.cells[2]), "x");
    }

    #[test]
    fn the_cursor_is_placed_where_the_program_left_it() {
        let mut screen = screen_of(10, 3, &TerminalSettings::default());
        screen.write(b"ab\r\nc");
        let cursor = screen.frame().cursor.unwrap();
        assert_eq!((cursor.column, cursor.row), (1, 1));
        assert_eq!(cursor.shape, FrameCursorShape::Block);
    }

    #[test]
    fn text_too_close_to_its_background_turns_white_or_black() {
        let dark = Rgb {
            r: 0x10,
            g: 0x10,
            b: 0x10,
        };
        let near = Rgb {
            r: 0x18,
            g: 0x18,
            b: 0x18,
        };
        assert_eq!(
            with_contrast(near, dark, 3.0),
            Rgb {
                r: 0xff,
                g: 0xff,
                b: 0xff
            }
        );
        assert_eq!(with_contrast(near, dark, 1.0), near);
    }

    #[test]
    fn minimum_contrast_changes_text_and_its_underline_but_not_a_character_that_is_a_picture() {
        let settings = TerminalSettings {
            minimum_contrast: 4.5,
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        screen.write("\x1b[38;2;9;9;9;48;2;8;8;8;4;58;2;7;7;7ma█".as_bytes());
        let cells = &screen.frame().rows[0].cells;
        let dark = Rgb { r: 9, g: 9, b: 9 };

        assert_ne!(cells[0].foreground, dark);
        assert_eq!(cells[1].foreground, dark);
        for cell in &cells[..2] {
            assert_eq!(cell.underline_color, Some(cells[0].foreground));
        }
    }
}
