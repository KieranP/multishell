//! The floating find bar over a searched view: its field, the match count,
//! the steps and the close. See Docs/design/appearance/window-chrome.md.

use gpui::{Entity, Hsla, IntoElement, Role, SharedString, div, prelude::*, px, svg};

use super::ClickHandler;
use super::screen_reader::ScreenReaderText;
use super::text_field::TextField;
use super::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::GLYPH_BUTTON_CORNER_RADIUS;
use crate::spoken;

const FIELD_WIDTH: f32 = 180.0;
const BAR_HEIGHT: f32 = 28.0;
const BUTTON_SIDE: f32 = 20.0;
const GLYPH_SIDE: f32 = 12.0;
const INSET: f32 = 8.0;
const CORNER_RADIUS: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct FindBarColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) field_background: Hsla,
    pub(crate) text_secondary: Hsla,
    pub(crate) glyph: Hsla,
    pub(crate) hover_fill: Hsla,
}

/// What a step or close button says and does.
pub(crate) struct FindBarButton {
    pub(crate) label: String,
    pub(crate) on_click: ClickHandler,
}

/// The matches found, and which is selected, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MatchCount {
    pub(crate) selected: Option<usize>,
    pub(crate) total: usize,
}

impl MatchCount {
    /// `2/7`, or `-/7` with none selected.
    pub(crate) fn label(self) -> String {
        match self.selected {
            Some(index) => format!("{}/{}", index + 1, self.total),
            None => format!("-/{}", self.total),
        }
    }
}

pub(crate) struct FindBarParts {
    pub(crate) field: Entity<TextField>,
    /// `None` before a find text.
    pub(crate) count: Option<MatchCount>,
    pub(crate) previous: FindBarButton,
    pub(crate) next: FindBarButton,
    pub(crate) close: FindBarButton,
}

pub(crate) fn find_bar(
    parts: FindBarParts,
    colors: FindBarColors,
    text_size: f32,
) -> impl IntoElement {
    let button = |id: &'static str, icon: Icon, button: FindBarButton| {
        let on_click = button.on_click;
        div()
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(BUTTON_SIDE))
            .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
            .hover(move |square| square.bg(colors.hover_fill))
            .child(
                svg()
                    .path(icon.path())
                    .size(px(GLYPH_SIDE))
                    .text_color(colors.glyph),
            )
            .role(Role::Button)
            .aria_label(SharedString::from(button.label.clone()))
            .with_tooltip(button.label)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .h(px(BAR_HEIGHT))
        .px(px(INSET))
        .rounded(px(CORNER_RADIUS))
        .border_1()
        .border_color(colors.border)
        .bg(colors.background)
        .text_size(px(text_size))
        .shadow_md()
        .child(
            div()
                .w(px(FIELD_WIDTH))
                .px(px(4.0))
                .rounded(px(4.0))
                .bg(colors.field_background)
                .child(parts.field),
        )
        .child(
            div()
                .flex_none()
                .min_w(px(36.0))
                .text_color(colors.text_secondary)
                .children(parts.count.map(|count| {
                    div()
                        .id("find-count")
                        .reads_as(spoken::match_count(count))
                        .child(count.label())
                })),
        )
        .child(button("find-previous", Icon::ChevronUp, parts.previous))
        .child(button("find-next", Icon::ChevronDown, parts.next))
        .child(button("find-close", Icon::Close, parts.close))
}
