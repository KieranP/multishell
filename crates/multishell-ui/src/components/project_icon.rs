//! A project's picked icon, as its row and header draw it.

use gpui::{AnyElement, Hsla, IntoElement, div, prelude::*, px, svg};

use super::corner_badge::CornerBadgeLayout;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::picker_glyphs::PickerGlyph;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Where the missing badge's corner sits past the icon slot's.
const MISSING_BADGE_OFFSET: (f32, f32) = (3.0, 2.0);
/// A missing or unreachable project's icon, in the sidebar and the header.
pub const DIMMED_PROJECT_ICON_OPACITY: f32 = 0.45;

/// The glyph, in the theme's project colour for `tint`, else as an untinted
/// project's is in `section`; a missing project's under a question mark.
pub fn project_icon(
    glyph: PickerGlyph,
    opacity: f32,
    shows_missing_badge: bool,
    tint: Option<usize>,
    section: InterfaceSection,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let color = |key| theme.interface_color(key, section);
    let slot = px(metrics.project_icon_slot());
    let folder = svg()
        .path(glyph.path)
        .size(px(metrics.pane_glyph_size()))
        .text_color(tint.map_or_else(
            || color(InterfaceColorKey::TextSecondary),
            |slot| theme.project_icon_rgb(slot).into(),
        ))
        .opacity(opacity);
    let badge_side = CornerBadgeLayout::on_glyph(metrics.glyph(), 1.0).diameter;
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(slot)
        .child(folder)
        .when(shows_missing_badge, |icon| {
            icon.child(missing_badge(
                badge_side,
                color(InterfaceColorKey::TextSecondary),
                color(InterfaceColorKey::Background),
            ))
        })
        .into_any_element()
}

fn missing_badge(side: f32, disc: Hsla, mark: Hsla) -> impl IntoElement {
    div()
        .absolute()
        .right(px(-MISSING_BADGE_OFFSET.0))
        .bottom(px(-MISSING_BADGE_OFFSET.1))
        .size(px(side))
        .rounded_full()
        .bg(disc)
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(Icon::QuestionMark.path())
                .size(px(side))
                .text_color(mark),
        )
}
