//! Colouring part of a text's letters.

use gpui::{HighlightStyle, Hsla};

/// GPUI lays a highlight's colour over the text's own, so a see-through one
/// would read as the text's; its alpha goes in as a fade instead.
pub(crate) fn colored_letters(color: Hsla) -> HighlightStyle {
    HighlightStyle {
        color: Some(color.alpha(1.0)),
        fade_out: (color.a < 1.0).then_some(1.0 - color.a),
        ..HighlightStyle::default()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TextStyle, white};

    use super::*;

    #[test]
    fn letters_take_the_given_color_whole_over_text_of_the_same_ink() {
        let text = TextStyle {
            color: white(),
            ..TextStyle::default()
        };
        for color in [white().opacity(0.25), white()] {
            let drawn = text.clone().highlight(colored_letters(color)).color;
            assert_eq!(drawn, color);
        }
    }
}
