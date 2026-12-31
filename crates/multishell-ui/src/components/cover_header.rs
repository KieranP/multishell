//! The header of what stands in for a worktree's tabs, as tall as the title
//! bar's band: its name and a line summing it up, the caller adding controls.

use gpui::{Div, FontWeight, Hsla, Stateful, div, prelude::*, px};

use super::screen_reader::read_text;
use super::spacer::{CUT_FIRST_SHRINK, spacer};
use super::title_bar::TitleBarElement;
use crate::metrics::{HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const GAP: f32 = 8.0;

pub fn cover_header(
    id: &'static str,
    title: String,
    summary: String,
    summary_color: Hsla,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .acts_as_title_bar()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .h(px(HEADER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .bg(color(InterfaceColorKey::Background))
        .child(
            read_text("title", title)
                .debug_selector(|| "cover-title".to_owned())
                .min_w_0()
                .truncate()
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text)),
        )
        .child(
            read_text("summary", summary)
                .flex_shrink(CUT_FIRST_SHRINK)
                .min_w_0()
                .truncate()
                .text_size(px(metrics.caption()))
                .text_color(summary_color),
        )
        .child(spacer(GAP))
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window};

    use super::*;
    use crate::theme::default_theme;

    const WIDTH: f32 = 360.0;
    const CONTROLS_WIDTH: f32 = 258.0;

    struct NarrowCover;

    impl Render for NarrowCover {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (theme, metrics) = (default_theme(), Metrics::new(18.0));
            let summary = "2 seconds with a frame over 100 ms".to_owned();
            let header = cover_header(
                "cover",
                "Debug Info".to_owned(),
                summary,
                gpui::white(),
                theme,
                metrics,
            );
            let controls = div()
                .debug_selector(|| "controls".to_owned())
                .flex_none()
                .size(px(CONTROLS_WIDTH));
            div().w(px(WIDTH)).child(header.child(controls))
        }
    }

    #[test]
    fn the_title_gives_way_to_the_controls_once_the_summary_has() {
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| NarrowCover);
        cx.run_until_parked();

        let controls = cx.debug_bounds("controls").unwrap();
        let title = cx.debug_bounds("cover-title").unwrap();

        assert!(
            controls.right() <= px(WIDTH - PANEL_SIDE_INSET),
            "{controls:?}"
        );
        assert!(title.size.width > px(30.0), "{title:?}");
    }
}
