//! A change's letter, A, D or M, and the coloured square it is drawn on.

use gpui::{Div, FontWeight, Hsla, div, prelude::*, px};
use multishell_git::ChangeKind;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

const CORNER_RADIUS: f32 = 4.0;

/// A change's colour in the theme's Git section, as the Files panel's letters wear it.
pub(crate) fn change_color_key(change: ChangeKind) -> InterfaceColorKey {
    match change {
        ChangeKind::Added => InterfaceColorKey::Added,
        ChangeKind::Deleted => InterfaceColorKey::Removed,
        ChangeKind::Modified => InterfaceColorKey::Changed,
    }
}

fn change_letter(change: ChangeKind) -> &'static str {
    match change {
        ChangeKind::Added => "A",
        ChangeKind::Deleted => "D",
        ChangeKind::Modified => "M",
    }
}

pub(crate) fn change_letter_side(metrics: Metrics) -> f32 {
    metrics.body_size() + 3.0
}

pub(crate) fn change_letter_square(
    kind: ChangeKind,
    fill: Hsla,
    theme: &Theme,
    metrics: Metrics,
) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(change_letter_side(metrics)))
        .rounded(px(CORNER_RADIUS))
        .bg(fill)
        .text_size(px(metrics.badge()))
        .font_weight(FontWeight::BOLD)
        .text_color(theme.interface_color(change_color_key(kind), InterfaceSection::Git))
        .child(change_letter(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_lettered_as_git_letters_it() {
        assert_eq!(change_letter(ChangeKind::Added), "A");
        assert_eq!(change_letter(ChangeKind::Deleted), "D");
        assert_eq!(change_letter(ChangeKind::Modified), "M");
    }
}
