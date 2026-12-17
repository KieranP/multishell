use libghostty_vt::color::{Palette, PaletteIndex, PaletteMask, Rgb};
use multishell_daemon::SessionColors;

use super::config::{CellColor, TerminalSettings};
use crate::theme::{ANSI_SLOT_COUNT, TerminalColorKey, Theme};

/// The colours a pane draws with: the theme's, and where the theme names
/// none, the user's Ghostty config's, else Ghostty's own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TerminalColors {
    /// The theme's own word, whatever background the user's file gives.
    pub(crate) is_dark: bool,
    pub(crate) background: Rgb,
    pub(crate) foreground: Rgb,
    pub(crate) cursor: Rgb,
    pub(crate) cursor_text: Option<CellColor>,
    pub(crate) selection_background: Rgb,
    pub(crate) selection_foreground: Option<CellColor>,
    pub(crate) search: SearchColors,
    pub(crate) palette: [Rgb; 256],
}

/// What find lights its matches in, and the one a step selected.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SearchColors {
    pub(crate) background: Rgb,
    pub(crate) foreground: Rgb,
    pub(crate) selected_background: Rgb,
    pub(crate) selected_foreground: Rgb,
}

/// Ghostty's `search-background` and `search-selected-background` defaults.
const SEARCH_BACKGROUND: Rgb = Rgb {
    r: 0xff,
    g: 0xe0,
    b: 0x82,
};
const SEARCH_SELECTED_BACKGROUND: Rgb = Rgb {
    r: 0xf2,
    g: 0xa5,
    b: 0x7e,
};

impl TerminalColors {
    pub(crate) fn new(theme: &Theme, settings: &TerminalSettings) -> Self {
        let themed = |key| theme.terminal_rgb(key).map(cell_rgb);
        let foreground = themed(TerminalColorKey::Foreground)
            .or(settings.foreground)
            .unwrap_or(Rgb {
                r: 0xff,
                g: 0xff,
                b: 0xff,
            });
        let mut palette = Palette::default().0;
        for (slot, user) in settings.palette.iter().enumerate() {
            if let Some(color) = user {
                palette[slot] = *color;
            }
        }
        for (slot, color) in palette.iter_mut().enumerate().take(ANSI_SLOT_COUNT) {
            *color = cell_rgb(theme.ansi_rgb(slot));
        }
        let background = themed(TerminalColorKey::Background)
            .or(settings.background)
            .unwrap_or_default();
        if settings.generates_palette {
            palette = mixed_palette(palette, background, foreground, settings);
        }
        Self {
            is_dark: theme.is_dark(),
            background,
            foreground,
            cursor: themed(TerminalColorKey::Cursor)
                .or(settings.cursor_color)
                .unwrap_or(foreground),
            cursor_text: themed(TerminalColorKey::CursorText)
                .map(CellColor::Color)
                .or(settings.cursor_text),
            selection_background: themed(TerminalColorKey::SelectionBackground)
                .or(settings.selection_background)
                .unwrap_or(foreground),
            selection_foreground: themed(TerminalColorKey::SelectionForeground)
                .map(CellColor::Color)
                .or(settings.selection_foreground),
            search: SearchColors {
                background: themed(TerminalColorKey::SearchBackground).unwrap_or(SEARCH_BACKGROUND),
                foreground: themed(TerminalColorKey::SearchForeground).unwrap_or_default(),
                selected_background: themed(TerminalColorKey::SearchSelectedBackground)
                    .unwrap_or(SEARCH_SELECTED_BACKGROUND),
                selected_foreground: themed(TerminalColorKey::SearchSelectedForeground)
                    .unwrap_or_default(),
            },
            palette,
        }
    }

    /// What the daemon tells a program that asks.
    pub(crate) fn told_to_programs(&self) -> SessionColors {
        let channels = |color: Rgb| [color.r, color.g, color.b];
        SessionColors {
            is_dark: self.is_dark,
            foreground: channels(self.foreground),
            background: channels(self.background),
            cursor: channels(self.cursor),
            palette: self.palette.into_iter().map(channels).collect(),
        }
    }
}

/// The colours past the theme's 16 from those, but for each the user's file names.
fn mixed_palette(
    palette: [Rgb; 256],
    background: Rgb,
    foreground: Rgb,
    settings: &TerminalSettings,
) -> [Rgb; 256] {
    let mut named = PaletteMask::default();
    for (slot, user) in (0..=u8::MAX).zip(&settings.palette) {
        if user.is_some() {
            named.set(PaletteIndex(slot));
        }
    }
    let harmonious = settings.is_palette_harmonious;
    Palette::generate(
        Some(&Palette(palette)),
        Some(&named),
        background,
        foreground,
        harmonious,
    )
    .0
}

/// A cell takes no alpha, so a theme's is dropped.
fn cell_rgb(color: crate::theme::Rgb) -> Rgb {
    let [r, g, b] = color.channels();
    Rgb { r, g, b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::default_theme;

    #[test]
    fn the_theme_sets_the_sixteen_colours_and_the_users_palette_fills_the_rest() {
        let mut settings = TerminalSettings::default();
        settings.palette[1] = Some(Rgb { r: 1, g: 2, b: 3 });
        settings.palette[100] = Some(Rgb { r: 4, g: 5, b: 6 });
        let theme = default_theme();
        let colors = TerminalColors::new(theme, &settings);
        assert_eq!(colors.palette[1], cell_rgb(theme.ansi_rgb(1)));
        assert_eq!(colors.palette[100], Rgb { r: 4, g: 5, b: 6 });
    }

    #[test]
    fn a_generated_palette_is_mixed_from_the_theme_but_for_the_users_own() {
        let mine = Rgb { r: 4, g: 5, b: 6 };
        let mut settings = TerminalSettings {
            generates_palette: true,
            ..TerminalSettings::default()
        };
        settings.palette[100] = Some(mine);
        let theme = default_theme();
        let colors = TerminalColors::new(theme, &settings);
        assert_eq!(colors.palette[1], cell_rgb(theme.ansi_rgb(1)));
        assert_eq!(colors.palette[100], mine);
        assert_ne!(colors.palette[101], Palette::default().0[101]);
    }

    #[test]
    fn a_selection_foreground_the_theme_leaves_empty_comes_from_the_users_file() {
        let settings = TerminalSettings {
            selection_foreground: Some(CellColor::CellBackground),
            background: Some(Rgb { r: 1, g: 1, b: 1 }),
            ..TerminalSettings::default()
        };
        let colors = TerminalColors::new(default_theme(), &settings);
        assert_eq!(colors.selection_foreground, Some(CellColor::CellBackground));
        assert_ne!(colors.background, Rgb { r: 1, g: 1, b: 1 });
    }
}
