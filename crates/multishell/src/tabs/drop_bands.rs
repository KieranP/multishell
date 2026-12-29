//! The bands down a group's edges that a tab dropped on makes a group of its own.

use gpui::{Hsla, IntoElement, Role, div, prelude::*, px};
use multishell_core::model::tabs::GroupId;
use multishell_core::shared::layout::TabPlacement;
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::icons::Icon;

use super::tab_drag::{Band, DROP_BAND_WIDTH};
use crate::spoken::new_tab_group_band;

const BAND_OPACITY: f32 = 0.14;
const LIT_BAND_OPACITY: f32 = 0.3;
const BAND_EDGE_OPACITY: f32 = 0.5;
const LIT_BAND_EDGE_OPACITY: f32 = 0.9;
const BAND_GLYPH_OPACITY: f32 = 0.7;
const BAND_GLYPH_SIZE: f32 = 15.0;

/// One band down a group's edge, lit while the pointer is over it.
pub(super) fn band(
    placement: TabPlacement,
    lit: Option<Band>,
    group: GroupId,
    color: Hsla,
) -> impl IntoElement {
    let is_lit = lit == Some(Band { group, placement });
    let edge = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(1.0))
        .bg(color.opacity(if is_lit {
            LIT_BAND_EDGE_OPACITY
        } else {
            BAND_EDGE_OPACITY
        }));
    let edge = match placement {
        TabPlacement::Before => edge.right_0(),
        TabPlacement::After => edge.left_0(),
    };
    let strip = div()
        .debug_selector(move || format!("band {placement:?}"))
        .id(match placement {
            TabPlacement::Before => "band-before",
            TabPlacement::After => "band-after",
        })
        .role(Role::Group)
        .aria_label(new_tab_group_band(placement))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(DROP_BAND_WIDTH))
        .flex()
        .items_center()
        .justify_center()
        .bg(color.opacity(if is_lit {
            LIT_BAND_OPACITY
        } else {
            BAND_OPACITY
        }))
        .child(edge)
        .child(icon_glyph(
            Icon::Plus,
            BAND_GLYPH_SIZE,
            color.opacity(if is_lit { 1.0 } else { BAND_GLYPH_OPACITY }),
        ));
    match placement {
        TabPlacement::Before => strip.left_0(),
        TabPlacement::After => strip.right_0(),
    }
}
