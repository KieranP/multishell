//! The project column: the band under the traffic lights, the Projects
//! header, the list and the counts at its foot. Projects come with step 4.

mod sidebar_width;

use gpui::{FontWeight, IntoElement, SharedString, div, prelude::*, px};

use crate::metrics::{
    HAIRLINE_THICKNESS, HEADER_HEIGHT, Metrics, PANEL_FOOTER_HEIGHT, SECTION_HEADER_HEIGHT,
    SIDEBAR_LIST_SIDE_INSET, SIDEBAR_LIST_TOP_GAP, SIDEBAR_ROW_SIDE_INSET,
};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

pub(crate) use sidebar_width::{INITIAL_SIDEBAR_WIDTH, dragged_sidebar_width, sidebar_width_range};

/// Below the Projects label, before the first row.
const SECTION_HEADER_BOTTOM_GAP: f32 = 2.0;

pub(crate) fn render(width: f32, theme: &Theme, metrics: Metrics) -> impl IntoElement + use<> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let projects_header = div()
        .flex()
        .items_center()
        .h(px(SECTION_HEADER_HEIGHT))
        .mb(px(SECTION_HEADER_BOTTOM_GAP))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .text_size(px(metrics.caption()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(InterfaceColorKey::TextTertiary))
        .child(SharedString::from(t!("sidebar-projects")));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(width))
        .h_full()
        .bg(color(InterfaceColorKey::Background))
        .child(div().flex_none().h(px(HEADER_HEIGHT)))
        .child(
            div()
                .flex_1()
                .pt(px(SIDEBAR_LIST_TOP_GAP))
                .px(px(SIDEBAR_LIST_SIDE_INSET))
                .child(projects_header),
        )
        .child(
            div()
                .flex_none()
                .h(px(PANEL_FOOTER_HEIGHT))
                .border_t(px(HAIRLINE_THICKNESS))
                .border_color(color(InterfaceColorKey::Border)),
        )
}
