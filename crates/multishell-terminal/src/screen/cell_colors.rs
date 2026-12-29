//! The colours a cell is drawn in: its program's own, the bold colour, inverse and
//! `minimum-contrast`.

use libghostty_vt::color::Rgb;
use libghostty_vt::render::{CellIteration, Colors};
use libghostty_vt::style::{Style, StyleColor};

use crate::config::BoldColor;
use crate::terminal_colors::TerminalColors;

/// What decides a row's colours beyond its own cells.
pub(super) struct RowLook<'a> {
    pub(super) colors: &'a Colors,
    pub(super) theme: &'a TerminalColors,
    pub(super) bold_color: Option<BoldColor>,
    pub(super) minimum_contrast: f64,
}

pub(super) fn palette_color(colors: &Colors, index: u8) -> Rgb {
    let color = colors.palette.get(usize::from(index));
    color.copied().unwrap_or(colors.foreground)
}

/// The cell's text colour and background as its program chose them, before the
/// selection and `minimum-contrast` change them.
pub(super) fn own_colors(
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
                palette_color(look.colors, index.0 + 8)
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

/// A character that draws a picture, whose colours `minimum-contrast` leaves
/// alone, as in Ghostty: a Powerline arrow has to match the bar it ends.
pub(super) fn is_graphic(character: char) -> bool {
    matches!(
        u32::from(character),
        0x2500..=0x259F | 0xE0B0..=0xE0D7 | 0x1CC00..=0x1CEBF | 0x1FB00..=0x1FBFF
    )
}

/// `minimum-contrast`: text too close to its background is drawn in black or
/// white, whichever stands out more, as Ghostty does.
pub(super) fn with_contrast(foreground: Rgb, background: Rgb, minimum: f64) -> Rgb {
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
    use crate::config::TerminalSettings;
    use crate::screen::tests::screen_of;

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
}
