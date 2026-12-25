//! The panel's band in the title bar's row: a glyph per page, and the toggle
//! that shuts it, which the worktree's header carries while it is shut.

use gpui::{Div, Role, Stateful, div, prelude::*, px};
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_button};
use multishell_ui::components::glyph_tabs::{GlyphTab, GlyphTabColors, glyph_tabs};
use multishell_ui::components::themed_tooltip::ThemedTooltipColors;
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{HAIRLINE_THICKNESS, HEADER_HEIGHT, PANEL_SIDE_INSET};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::pane_toggle::{OfferedPages, PanelPage};
use crate::words::t;

pub(crate) const PANEL_TOGGLE_SELECTOR: &str = "files-panel-toggle";

pub(super) fn panel_header(
    page: PanelPage,
    has_pending_comments: bool,
    offered: OfferedPages,
    theme: &Theme,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let tab = |icon, label: String, tab_page: PanelPage| GlyphTab {
        icon,
        label: label.into(),
        is_chosen: page == tab_page,
        waiting: shows_waiting_dot(tab_page, page, has_pending_comments)
            .then(|| t!("review-comments-waiting").into()),
        on_click: Box::new(move |_, _, cx| super::set_page(tab_page, cx)),
    };
    let mut tabs = vec![
        tab(Icon::FileTree, t!("files-panel-files"), PanelPage::Files),
        tab(
            Icon::MagnifyingGlass,
            t!("files-panel-search"),
            PanelPage::Search,
        ),
        tab(
            Icon::ChangedDocument,
            t!("files-panel-changes"),
            PanelPage::Changes,
        ),
        tab(
            Icon::SpeechBubble,
            t!("files-panel-review"),
            PanelPage::Review,
        ),
    ];
    if offered.pull_request {
        tabs.push(tab(
            Icon::PullRequestOpen,
            t!("files-panel-pull-request"),
            PanelPage::PullRequest,
        ));
    }
    if offered.ci_runs {
        tabs.push(tab(
            Icon::RunPassed,
            t!("files-panel-ci"),
            PanelPage::CiRuns,
        ));
    }
    let colors = GlyphTabColors {
        glyph: color(InterfaceColorKey::TextTertiary),
        chosen_glyph: color(InterfaceColorKey::Text),
        underline: color(InterfaceColorKey::TextSecondary),
        hover_fill: color(InterfaceColorKey::Fill),
        waiting_dot: theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
        tooltip: ThemedTooltipColors {
            background: color(InterfaceColorKey::Background),
            border: color(InterfaceColorKey::Border),
            text: color(InterfaceColorKey::Text),
        },
    };
    div()
        .id("files-panel-header")
        .acts_as_title_bar()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(HEADER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .bg(color(InterfaceColorKey::Background))
        .border_b(px(HAIRLINE_THICKNESS))
        .border_color(color(InterfaceColorKey::Border))
        .child(
            glyph_tabs("files-panel-page", tabs, colors)
                .id("files-panel-pages")
                .role(Role::TabList)
                .aria_label(t!("files-panel-which")),
        )
        .child(files_panel_toggle(true, theme))
}

/// Review's glyph while comments wait and the page listing them is not shown.
fn shows_waiting_dot(tab: PanelPage, shown: PanelPage, has_pending_comments: bool) -> bool {
    tab == PanelPage::Review && shown != PanelPage::Review && has_pending_comments
}

/// Lit in the header's accent while the panel shows.
pub(crate) fn files_panel_toggle(is_open: bool, theme: &Theme) -> Stateful<Div> {
    let section = InterfaceSection::Header;
    let mut colors = GlyphButtonColors::of(theme, section);
    if is_open {
        let lit = theme.interface_color(InterfaceColorKey::Accent, section);
        (colors.glyph, colors.hovered_glyph) = (lit, lit);
    }
    let label = t!("files-panel-toggle");
    glyph_button(PANEL_TOGGLE_SELECTOR, Icon::SidebarRight, label, colors)
        .aria_selected(is_open)
        .with_tooltip(t!("files-panel-toggle-help"))
        .on_click(|_, _, cx| super::toggle_panel(cx))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, Modifiers, MouseButton, Render, VisualTestContext, Window, point};
    use multishell_ui::appearance::Appearance;
    use multishell_ui::components::tooltip::TOOLTIP_SELECTOR;

    use super::super::MINIMUM_PANEL_WIDTH;
    use super::super::tests::panel_window;
    use super::*;

    #[test]
    fn a_tab_resting_under_the_pointer_is_named_under_the_band_until_it_is_pressed_or_left() {
        let panel = panel_window();
        let mut cx = VisualTestContext::from_window(panel.window.into(), &panel.cx);
        cx.run_until_parked();
        let tab = cx.debug_bounds("files-panel-page-1").unwrap();
        let none = Modifiers::none();
        let tooltip_after = |cx: &mut VisualTestContext, milliseconds| {
            cx.executor()
                .advance_clock(Duration::from_millis(milliseconds));
            cx.run_until_parked();
            cx.debug_bounds(TOOLTIP_SELECTOR)
        };

        cx.simulate_mouse_move(tab.center(), None, none);
        assert!(tooltip_after(&mut cx, 350).is_none());
        let tooltip = tooltip_after(&mut cx, 100).expect("the tab is not named");
        assert!(cx.debug_bounds("tooltip Search").is_some());
        assert!(f32::from(tooltip.center().x - tab.center().x).abs() <= 1.0);
        assert!((f32::from(tooltip.top()) - HEADER_HEIGHT - 4.0).abs() <= 1.0);

        cx.simulate_mouse_down(tab.center(), MouseButton::Left, none);
        assert!(tooltip_after(&mut cx, 0).is_none());
        cx.simulate_mouse_up(tab.center(), MouseButton::Left, none);

        cx.simulate_mouse_move(tab.center() + point(px(1.0), px(0.0)), None, none);
        assert!(tooltip_after(&mut cx, 450).is_some());
        cx.simulate_mouse_move(point(tab.center().x, px(300.0)), None, none);
        assert!(tooltip_after(&mut cx, 0).is_none());
    }

    #[test]
    fn with_the_services_pages_every_glyph_fits_the_narrowest_panel() {
        struct Header;
        impl Render for Header {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let offered = OfferedPages {
                    pull_request: true,
                    ci_runs: true,
                };
                let theme = cx.global::<Appearance>().theme;
                div().w(px(MINIMUM_PANEL_WIDTH)).child(panel_header(
                    PanelPage::Files,
                    true,
                    offered,
                    theme,
                ))
            }
        }
        let mut panel = panel_window();
        let window = panel.cx.add_window(|_, _| Header);
        let mut cx = VisualTestContext::from_window(window.into(), &panel.cx);
        cx.run_until_parked();

        let last = cx.debug_bounds("files-panel-page-5").unwrap();
        let toggle = cx.debug_bounds(PANEL_TOGGLE_SELECTOR).unwrap();

        assert!(last.right() <= toggle.left());
        assert!(f32::from(toggle.right()) <= MINIMUM_PANEL_WIDTH - PANEL_SIDE_INSET);
    }

    #[test]
    fn only_reviews_glyph_has_the_dot_and_only_while_another_page_shows() {
        let shows = |tab, shown| shows_waiting_dot(tab, shown, true);

        assert!(shows(PanelPage::Review, PanelPage::Files));
        assert!(!shows(PanelPage::Review, PanelPage::Review));
        assert!(!shows(PanelPage::Changes, PanelPage::Files));
        assert!(!shows_waiting_dot(
            PanelPage::Review,
            PanelPage::Files,
            false
        ));
    }
}
