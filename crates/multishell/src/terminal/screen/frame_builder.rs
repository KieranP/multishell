use std::sync::Arc;

use libghostty_vt::color::Rgb;
use libghostty_vt::render::{CellIteration, Colors, Dirty};
use libghostty_vt::screen::CellWide;
use libghostty_vt::style::StyleColor;
use libghostty_vt::terminal::CursorStyle;

use super::Screen;
use crate::terminal::config::BoldColor;
use crate::terminal::frame::{CellWidth, FrameCell, FrameCursor, FrameCursorShape, FrameRow};
use crate::terminal::terminal_colors::TerminalColors;

/// What decides a row's colours beyond its own cells.
struct RowLook<'a> {
    colors: &'a Colors,
    theme: &'a TerminalColors,
    bold_color: Option<BoldColor>,
    minimum_contrast: f64,
}

impl Screen {
    /// Copies only the rows libghostty marks dirty, unless something the
    /// whole frame depends on changed.
    pub(super) fn update_frame(&mut self) {
        let Self {
            terminal,
            render,
            row_iterator,
            cell_iterator,
            image_reader,
            frame,
            colors: theme,
            settings,
            is_frame_stale,
            is_at_password_prompt,
            ..
        } = self;
        let Ok(snapshot) = render.update(terminal) else {
            return;
        };
        let Ok(colors) = snapshot.colors() else {
            return;
        };
        let rows = usize::from(snapshot.rows().unwrap_or(0));
        let dirty = snapshot.dirty().unwrap_or(Dirty::Full);
        let rebuild_all =
            std::mem::take(is_frame_stale) || dirty == Dirty::Full || frame.rows.len() != rows;
        frame.background = colors.background;
        frame.rows.resize_with(rows, Default::default);
        let look = RowLook {
            colors: &colors,
            theme,
            bold_color: settings.bold_color,
            minimum_contrast: f64::from(settings.minimum_contrast),
        };
        if (rebuild_all || dirty != Dirty::Clean)
            && let Ok(mut row_iteration) = row_iterator.update(&snapshot)
        {
            let mut y = 0;
            while let Some(row) = row_iteration.next() {
                if y >= rows {
                    break;
                }
                if (rebuild_all || row.dirty().unwrap_or(true))
                    && let Ok(mut cells) = cell_iterator.update(row)
                {
                    frame.rows[y] = Arc::new(build_row(&mut cells, &look));
                    let _clean_already = row.set_dirty(false);
                }
                y += 1;
            }
            let _clean_already = snapshot.clean();
        }
        image_reader.update(terminal, &snapshot, &mut frame.images);
        let cursor = snapshot.cursor().ok();
        let place = cursor.as_ref().and_then(|cursor| cursor.viewport);
        frame.cursor_cell = place.map(|place| {
            let column = match place.at_wide_tail {
                true => place.x.saturating_sub(1),
                false => place.x,
            };
            (column, place.y)
        });
        frame.cursor = cursor.and_then(|cursor| {
            let place = place?;
            let (column, row) = frame.cursor_cell?;
            if !cursor.visible && !*is_at_password_prompt {
                return None;
            }
            let shape = match cursor.visual_style {
                _ if *is_at_password_prompt => FrameCursorShape::Lock,
                CursorStyle::Bar => FrameCursorShape::Bar,
                CursorStyle::Underline => FrameCursorShape::Underline,
                CursorStyle::BlockHollow => FrameCursorShape::BlockHollow,
                _ => FrameCursorShape::Block,
            };
            let under = frame
                .rows
                .get(usize::from(place.y))
                .and_then(|row| row.cells.get(usize::from(place.x)));
            Some(FrameCursor {
                column,
                row,
                shape,
                blinks: cursor.blinking && !*is_at_password_prompt,
                is_wide: place.at_wide_tail
                    || under.is_some_and(|cell| cell.width == CellWidth::Wide),
                color: colors.cursor.unwrap_or(theme.cursor),
                text_color: theme.cursor_text.map_or(colors.background, |text| {
                    let of_cell = |color: fn(&FrameCell) -> Option<Rgb>| under.and_then(color);
                    text.of_cell(
                        of_cell(|cell| Some(cell.foreground)).unwrap_or(colors.foreground),
                        of_cell(|cell| cell.background).unwrap_or(colors.background),
                    )
                }),
            })
        });
    }
}

fn build_row(cells: &mut CellIteration<'_, '_>, look: &RowLook<'_>) -> FrameRow {
    let mut row = FrameRow::default();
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

        let mut foreground = cell
            .fg_color()
            .ok()
            .flatten()
            .unwrap_or(look.colors.foreground);
        if style.bold {
            foreground = match (look.bold_color, style.fg_color) {
                (Some(BoldColor::Bright), StyleColor::Palette(index)) if index.0 < 8 => {
                    look.colors.palette[usize::from(index.0) + 8]
                }
                (Some(BoldColor::Color(color)), _) => color,
                _ => foreground,
            };
        }
        let mut background = cell.bg_color().ok().flatten();
        if style.inverse {
            let swapped = background.unwrap_or(look.colors.background);
            background = Some(foreground);
            foreground = swapped;
        }
        let is_selected = cell.is_selected().unwrap_or(false);
        if is_selected {
            let behind = background.unwrap_or(look.colors.background);
            foreground = look
                .theme
                .selection_foreground
                .map_or(foreground, |text| text.of_cell(foreground, behind));
            background = Some(look.theme.selection_background);
        }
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
        row.cells.push(FrameCell {
            text: start..end,
            foreground,
            background,
            bold: style.bold,
            italic: style.italic,
            faint: style.faint,
            underline: style.underline,
            underline_color,
            overline: style.overline,
            strikethrough: style.strikethrough,
            width,
            is_selected,
        });
    }
    row
}

/// The Kitty graphics protocol's, which says which piece of an image goes in
/// its cell and is drawn as nothing itself.
const IMAGE_PLACEHOLDER: char = '\u{10EEEE}';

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
    use crate::terminal::config::CellColor;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;

    #[test]
    fn a_frame_holds_each_rows_text_and_its_cells_styles() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"plain \x1b[1;3mbold\x1b[0m");
        let frame = screen.frame().clone();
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
        let frame = screen.frame().clone();
        let cells = &frame.rows[0].cells;
        assert_eq!(cells[0].width, CellWidth::Wide);
        assert_eq!(cells[1].width, CellWidth::Spacer);
        assert_eq!(frame.rows[0].cell_text(&cells[2]), "x");
    }

    #[test]
    fn inverse_swaps_the_colours_and_a_palette_colour_resolves() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        screen.write(b"\x1b[31ma\x1b[7mb");
        let frame = screen.frame().clone();
        let cells = &frame.rows[0].cells;
        let red = screen.colors.palette[1];
        assert_eq!(cells[0].foreground, red);
        assert_eq!(cells[0].background, None);
        assert_eq!(cells[1].background, Some(red));
        assert_eq!(cells[1].foreground, frame.background);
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
        let [red, blue] = [1, 4].map(|slot| screen.colors.palette[slot]);
        assert_eq!(screen.frame().cursor.unwrap().text_color, red);

        screen.select_all();

        assert_eq!(screen.frame().rows[0].cells[0].foreground, blue);
    }

    #[test]
    fn bold_in_a_low_colour_turns_bright_when_the_users_file_says_so() {
        let settings = TerminalSettings {
            bold_color: Some(BoldColor::Bright),
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        screen.write(b"\x1b[1;31mx");
        let frame = screen.frame().clone();
        assert_eq!(frame.rows[0].cells[0].foreground, screen.colors.palette[9]);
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
