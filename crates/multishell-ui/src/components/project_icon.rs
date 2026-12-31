//! A project's picked icon, as its row and header draw it.

use gpui::{AnyElement, Hsla, IntoElement, div, prelude::*, px};

use super::corner_badge::CornerBadgeLayout;
use crate::components::icon_glyph::{icon_glyph, picker_glyph_drawing};
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::picker_glyphs::PickerGlyph;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Where the missing badge's corner sits past the icon slot's.
const MISSING_BADGE_OFFSET: (f32, f32) = (3.0, 2.0);
const DIMMED_OPACITY: f32 = 0.45;

/// `is_dimmed` for a missing or unreachable project's.
pub fn project_icon_opacity(is_dimmed: bool) -> f32 {
    match is_dimmed {
        true => DIMMED_OPACITY,
        false => 1.0,
    }
}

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
    let glyph_color = tint.map_or_else(
        || color(InterfaceColorKey::TextSecondary),
        |slot| theme.project_icon_rgb(slot).into(),
    );
    let glyph =
        picker_glyph_drawing(glyph, metrics.pane_glyph_size(), glyph_color).opacity(opacity);
    let badge_side = CornerBadgeLayout::on_glyph(metrics.glyph(), 1.0).diameter;
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(slot)
        .child(glyph)
        .when(shows_missing_badge, |icon| {
            icon.child(missing_badge(
                badge_side,
                color(InterfaceColorKey::Background),
                color(InterfaceColorKey::TextSecondary),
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
        .child(icon_glyph(Icon::QuestionMark, side, mark))
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window};

    use super::*;
    use crate::appearance::{Appearance, set_default_appearance_for_test};
    use crate::picker_glyphs::FOLDER;

    const SECTION: InterfaceSection = InterfaceSection::ProjectsPanel;

    struct MissingProject;

    impl Render for MissingProject {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let appearance = cx.global::<Appearance>();
            let (theme, metrics) = (appearance.theme, appearance.metrics);
            project_icon(FOLDER, 1.0, true, None, SECTION, theme, metrics)
        }
    }

    #[gpui::test]
    fn a_missing_projects_badge_is_a_disc_of_what_the_icon_sits_on(cx: &mut TestAppContext) {
        cx.update(set_default_appearance_for_test);
        let (_, cx) = cx.add_window_view(|_, _| MissingProject);
        cx.run_until_parked();

        cx.update(|window, cx| {
            let theme = cx.global::<Appearance>().theme;
            let behind = theme.interface_color(InterfaceColorKey::Background, SECTION);
            let discs = window.painted_quads();
            assert!(!discs.is_empty());
            assert!(discs.iter().all(|disc| disc.background == behind.into()));
        });
    }
}
