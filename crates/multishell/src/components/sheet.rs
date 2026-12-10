//! A sheet's frame, title, labelled rows and fields, which every sheet over
//! the window shares.

use gpui::{Div, FontWeight, Hsla, SharedString, div, prelude::*, px};

use crate::components::state_dot::{StateDotKind, state_dot};
use crate::metrics::HAIRLINE_THICKNESS;
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

// Fixed, as Swift's sheets were.
const SHEET_WIDTH: f32 = 460.0;
const SHEET_PADDING: f32 = 20.0;
const SHEET_CORNER_RADIUS: f32 = 10.0;
const TITLE_SIZE: f32 = 15.0;
const TEXT_SIZE: f32 = 13.0;
pub(crate) const NOTE_SIZE: f32 = 12.0;
pub(crate) const LABEL_WIDTH: f32 = 72.0;
pub(crate) const ROW_GAP: f32 = 12.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_SIDE_PADDING: f32 = 6.0;
const FIELD_CORNER_RADIUS: f32 = 5.0;
const PROGRESS_DOT_SIZE: f32 = 10.0;
const BUTTON_ROW_TOP_PADDING: f32 = 8.0;

fn color(theme: &Theme, key: InterfaceColorKey) -> Hsla {
    theme.interface_color(key, InterfaceSection::QuickSwitcher)
}

/// The sheet's box, its title and the note under it.
pub(crate) fn sheet_frame(title: String, note: String, theme: &Theme) -> Div {
    div()
        .w(px(SHEET_WIDTH))
        .p(px(SHEET_PADDING))
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .rounded(px(SHEET_CORNER_RADIUS))
        .bg(color(theme, InterfaceColorKey::Background))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(theme, InterfaceColorKey::Border))
        .text_size(px(TEXT_SIZE))
        .text_color(color(theme, InterfaceColorKey::Text))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(TITLE_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(title)),
                )
                .child(
                    div()
                        .text_size(px(NOTE_SIZE))
                        .text_color(color(theme, InterfaceColorKey::TextSecondary))
                        .child(SharedString::from(note)),
                ),
        )
}

/// A label and what follows it on one line.
pub(crate) fn labelled_row(label: String, content: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .text_color(color(theme, InterfaceColorKey::TextSecondary))
                .child(SharedString::from(label)),
        )
        .child(content)
}

/// A text field's box, in the monospaced face.
pub(crate) fn field_box(field: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h(px(FIELD_HEIGHT))
        .px(px(FIELD_SIDE_PADDING))
        .flex()
        .items_center()
        .rounded(px(FIELD_CORNER_RADIUS))
        .bg(color(theme, InterfaceColorKey::FieldBackground))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(theme, InterfaceColorKey::FieldBorder))
        .font_family(MONOSPACED_FAMILY)
        .child(field)
}

/// The step under way, by a spinning dot, at the start of the button row.
pub(crate) fn progress_note(step: String, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .text_size(px(NOTE_SIZE))
        .text_color(color(theme, InterfaceColorKey::TextSecondary))
        .child(state_dot(
            StateDotKind::OrbitingArc,
            theme.interface_color(InterfaceColorKey::Working, InterfaceSection::States),
            PROGRESS_DOT_SIZE,
        ))
        .child(div().truncate().child(SharedString::from(step)))
}

/// The buttons at the sheet's foot, after any progress, pushed to its end.
pub(crate) fn button_row(progress: Option<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .pt(px(BUTTON_ROW_TOP_PADDING))
        .children(progress)
        .child(div().flex_1())
}
