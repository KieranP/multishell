//! The characters a pane draws a cell at a time, each shaped once. GPUI keeps what the last
//! frame drew alone, so a spinner's few would be shaped at every step.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Font, FontId, LineLayout, Pixels, TextRun, Window};

/// Far more than a screen shows at once, and under 1 MB.
const MOST_KEPT: usize = 2048;

#[derive(Default)]
pub(crate) struct ShapedCharacters {
    font_size: Pixels,
    by_font: HashMap<FontId, HashMap<String, Arc<LineLayout>>>,
    kept: usize,
}

impl ShapedCharacters {
    pub(crate) fn shaped(
        &mut self,
        character: &str,
        font: &Font,
        font_size: Pixels,
        window: &Window,
    ) -> Arc<LineLayout> {
        if self.font_size != font_size || self.kept >= MOST_KEPT {
            *self = ShapedCharacters {
                font_size,
                ..ShapedCharacters::default()
            };
        }
        let in_font = self
            .by_font
            .entry(window.text_system().resolve_font(font))
            .or_default();
        if let Some(layout) = in_font.get(character) {
            return layout.clone();
        }
        let layout = shaped(character, font, font_size, window);
        in_font.insert(character.to_owned(), layout.clone());
        self.kept += 1;
        layout
    }
}

pub(crate) fn shaped(
    text: &str,
    font: &Font,
    font_size: Pixels,
    window: &Window,
) -> Arc<LineLayout> {
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .layout_line(text, font_size, &[run], None)
}

#[cfg(test)]
mod tests {
    use gpui::{Empty, TestAppContext, font, px};

    use super::*;

    #[gpui::test]
    fn a_character_is_shaped_once_for_a_font_and_size(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let mut characters = ShapedCharacters::default();
        let mut shaped = |character: &str, font_size: f32| {
            cx.update(|window, _| {
                let font = font("JetBrains Mono");
                characters.shaped(character, &font, px(font_size), window)
            })
        };

        let first = shaped("|", 13.0);
        for _ in 0..3 {
            shaped("/", 13.0);
        }

        assert!(Arc::ptr_eq(&first, &shaped("|", 13.0)));
        assert!(!Arc::ptr_eq(&first, &shaped("|", 14.0)));
    }

    #[gpui::test]
    fn a_program_that_prints_every_character_there_is_is_not_kept_whole(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let mut characters = ShapedCharacters::default();
        let font = font("JetBrains Mono");

        cx.update(|window, _| {
            for character in '\u{4e00}'..'\u{5a00}' {
                characters.shaped(&character.to_string(), &font, px(13.0), window);
            }
        });

        let kept: usize = characters.by_font.values().map(HashMap::len).sum();
        assert!((1..=MOST_KEPT).contains(&kept), "{kept}");
    }
}
