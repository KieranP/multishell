//! The comments waiting on what a title or a row names: a speech bubble and
//! how many.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, svg};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::words::t;

const GLYPH_GAP: f32 = 2.0;
const COUNT_FACE: TextFace = TextFace::Interface(FontWeight::SEMIBOLD);

/// `None` with none waiting.
pub(crate) fn review_count_badge(pending: usize, theme: &Theme, metrics: Metrics) -> Option<Div> {
    let tint = theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States);
    (pending > 0).then(|| {
        div()
            .debug_selector(move || format!("review-count {pending}"))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GLYPH_GAP))
            .text_size(px(metrics.badge()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tint)
            .child(
                svg()
                    .path(Icon::SpeechBubbleFilled.path())
                    .size(px(metrics.badge()))
                    .text_color(tint),
            )
            .child(SharedString::from(pending.to_string()))
    })
}

pub(crate) fn review_count_badge_width(
    pending: usize,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let count = width_of(&pending.to_string(), COUNT_FACE, metrics.badge());
    metrics.badge() + GLYPH_GAP + count
}

/// What names the title or the row, with its comments waiting said after it.
pub(crate) fn spoken_with_pending(name: &str, pending: usize) -> String {
    match pending {
        0 => name.to_owned(),
        pending => {
            let waiting = t!("review-comments-to-send", count = pending);
            format!("{name}, {waiting}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_waiting_are_said_after_the_name_and_none_is_said_of_none() {
        assert_eq!(spoken_with_pending("a.rs", 0), "a.rs");
        assert_eq!(spoken_with_pending("a.rs", 1), "a.rs, 1 comment to send");
        assert_eq!(spoken_with_pending("a.rs", 2), "a.rs, 2 comments to send");
    }
}
