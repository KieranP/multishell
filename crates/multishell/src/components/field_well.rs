//! A text field in a filled well, as a panel's filter or search sits, with a
//! button to clear it while it holds text.

use gpui::{
    AnyElement, Div, Entity, Focusable, Hsla, Role, SharedString, div, prelude::*, px, svg,
};

use super::text_field::TextField;
use super::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{Metrics, SIDEBAR_ROW_SIDE_INSET};

/// The well's height against the body text, as AppKit's search field sat.
const HEIGHT_SCALE: f32 = 1.85;
const GAP: f32 = 6.0;
const CORNER_RADIUS: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct FieldWellColors {
    pub(crate) fill: Hsla,
    pub(crate) glyph: Hsla,
}

pub(crate) struct FieldWell {
    pub(crate) field: Entity<TextField>,
    pub(crate) leading_glyph: Option<Icon>,
    /// The clear button's name, given while the field holds text.
    pub(crate) clear_label: Option<SharedString>,
    /// Drawn after the field and its clear button, such as a search's toggles.
    pub(crate) accessories: Vec<AnyElement>,
    pub(crate) text_size: f32,
}

pub(crate) fn well_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * HEIGHT_SCALE).round()
}

/// `id` names the clear button.
pub(crate) fn field_well(
    id: &'static str,
    well: FieldWell,
    colors: FieldWellColors,
    metrics: Metrics,
) -> Div {
    let glyph = |icon: Icon| {
        svg()
            .path(icon.path())
            .flex_none()
            .size(px(metrics.glyph()))
            .text_color(colors.glyph)
    };
    let field = well.field.clone();
    let clear = well.clear_label.map(|label| {
        div()
            .id(id)
            .flex_none()
            .role(Role::Button)
            .aria_label(label.clone())
            .with_tooltip(label)
            .child(glyph(Icon::Close))
            .on_click(move |_, window, cx| {
                field.update(cx, |field, cx| field.clear(cx));
                window.focus(&field.focus_handle(cx), cx);
            })
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .h(px(well_height(metrics)))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_size(px(well.text_size))
        .children(well.leading_glyph.map(glyph))
        .child(div().flex_1().min_w_0().child(well.field))
        .children(clear)
        .children(well.accessories)
}
