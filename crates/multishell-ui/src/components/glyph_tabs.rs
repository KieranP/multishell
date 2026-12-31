//! A row of glyphs choosing a panel's page, the chosen one underlined along
//! the band's foot.

use gpui::{Div, Hsla, Role, SharedString, div, prelude::*, px};

use super::ClickHandler;
use super::glyph_button::{GlyphButtonColors, GlyphButtonSize, sized_glyph_button};
use super::themed_tooltip::{ThemedTooltipColors, TooltipAnchor, with_tooltip_under};
use super::title_bar::TitleBarElement;
use crate::icons::Icon;
use crate::metrics::{HEADER_GLYPH_BUTTON_GAP, HEADER_GLYPH_BUTTON_SIDE};

/// A point over a header symbol's 13, as a line reads lighter than a font's glyph.
const PAGE_GLYPH_SIDE: f32 = 14.0;
const PAGE_GLYPH_LINE_WIDTH: f32 = 1.3;
const UNDERLINE_THICKNESS: f32 = 2.0;
/// How far in from the button's sides the underline starts and ends.
const UNDERLINE_INSET: f32 = 7.0;
const WAITING_DOT_SIDE: f32 = 5.0;
/// From the button's top right corner.
const WAITING_DOT_INSET: f32 = 5.0;

pub const WAITING_DOT_SELECTOR: &str = "glyph-tab-waiting-dot";

pub struct GlyphTab {
    pub icon: Icon,
    pub label: SharedString,
    pub is_chosen: bool,
    /// What waits on the page, said with its name and drawn as a dot.
    pub waiting: Option<SharedString>,
    pub on_click: ClickHandler,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphTabColors {
    pub glyph: Hsla,
    pub chosen_glyph: Hsla,
    pub underline: Hsla,
    pub hover_fill: Hsla,
    pub waiting_dot: Hsla,
    pub tooltip: ThemedTooltipColors,
}

/// As tall as the band it sits in, so the underline runs along its foot.
pub fn glyph_tabs(id: &'static str, tabs: Vec<GlyphTab>, colors: GlyphTabColors) -> Div {
    let tabs = tabs.into_iter().enumerate().map(|(index, tab)| {
        let glyph = if tab.is_chosen {
            colors.chosen_glyph
        } else {
            colors.glyph
        };
        let on_click = tab.on_click;
        let spoken = match &tab.waiting {
            Some(waiting) => SharedString::from(format!("{}, {waiting}", tab.label)),
            None => tab.label.clone(),
        };
        let waiting_dot = tab.waiting.is_some().then(|| {
            div()
                .debug_selector(|| WAITING_DOT_SELECTOR.to_owned())
                .absolute()
                .top(px(WAITING_DOT_INSET))
                .right(px(WAITING_DOT_INSET))
                .size(px(WAITING_DOT_SIDE))
                .rounded_full()
                .bg(colors.waiting_dot)
        });
        let button = sized_glyph_button(
            SharedString::from(format!("{id}-{index}")),
            tab.icon,
            GlyphButtonSize {
                side: HEADER_GLYPH_BUTTON_SIDE,
                glyph_side: PAGE_GLYPH_SIDE,
                line_width: Some(PAGE_GLYPH_LINE_WIDTH),
            },
            GlyphButtonColors {
                glyph,
                hovered_glyph: colors.chosen_glyph,
                hover_fill: colors.hover_fill,
            },
        )
        .keeps_clicks_from_title_bar()
        .role(Role::Tab)
        .aria_label(spoken)
        .aria_selected(tab.is_chosen)
        .on_click(move |event, window, cx| on_click(event, window, cx));
        let foot = TooltipAnchor::default();
        let button = with_tooltip_under(button, &foot, tab.label, colors.tooltip);
        let underline = tab.is_chosen.then(|| {
            div()
                .absolute()
                .bottom_0()
                .left(px(UNDERLINE_INSET))
                .right(px(UNDERLINE_INSET))
                .h(px(UNDERLINE_THICKNESS))
                .rounded_full()
                .bg(colors.underline)
        });
        div()
            .relative()
            .flex()
            .items_center()
            .w(px(HEADER_GLYPH_BUTTON_SIDE))
            .h_full()
            .child(foot.measure())
            .child(div().relative().child(button).children(waiting_dot))
            .children(underline)
    });
    div()
        .flex()
        .flex_row()
        .h_full()
        .gap(px(HEADER_GLYPH_BUTTON_GAP))
        .children(tabs)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Corners, Render, TestAppContext, Window};

    use super::*;

    struct OneChosenTab;

    impl Render for OneChosenTab {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clear = gpui::transparent_black();
            let tab = GlyphTab {
                icon: Icon::Plus,
                label: "Files".into(),
                is_chosen: true,
                waiting: None,
                on_click: Box::new(|_, _, _| {}),
            };
            let colors = GlyphTabColors {
                glyph: clear,
                chosen_glyph: clear,
                underline: gpui::red(),
                hover_fill: clear,
                waiting_dot: clear,
                tooltip: ThemedTooltipColors {
                    background: clear,
                    border: clear,
                    text: clear,
                },
            };
            div()
                .h(px(40.0))
                .child(glyph_tabs("tabs", vec![tab], colors))
        }
    }

    #[test]
    fn the_chosen_pages_underline_has_round_ends() {
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneChosenTab);
        cx.run_until_parked();

        let scale = cx.update(|window, _| window.scale_factor());
        let round_ends = Corners::all(px(UNDERLINE_THICKNESS / 2.0).scale(scale));
        let quads = cx.update(|window, _| window.painted_quads());
        let mut underline = quads
            .iter()
            .filter(|quad| quad.background == gpui::red().into());
        assert!(underline.any(|quad| quad.corner_radii == round_ends));
    }
}
