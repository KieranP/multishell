//! The panel's band in the title bar's row: a glyph per page, and the toggle
//! that shuts it, which the worktree's header carries while it is shut.

use gpui::{Div, Role, Stateful, div, prelude::*, px};

use super::pane_toggle::{OfferedPages, PanelPage};
use crate::components::glyph_button::{GlyphButtonColors, glyph_button};
use crate::components::glyph_tabs::{GlyphTab, GlyphTabColors, glyph_tabs};
use crate::components::title_bar::TitleBarElement;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{HAIRLINE_THICKNESS, HEADER_HEIGHT, PANEL_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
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
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let resting = if is_open {
        color(InterfaceColorKey::Accent)
    } else {
        color(InterfaceColorKey::TextSecondary)
    };
    let hovered_glyph = if is_open {
        resting
    } else {
        color(InterfaceColorKey::Text)
    };
    glyph_button(
        PANEL_TOGGLE_SELECTOR,
        Icon::SidebarRight,
        GlyphButtonColors {
            glyph: resting,
            hovered_glyph,
            hover_fill: color(InterfaceColorKey::Fill),
        },
    )
    .role(Role::Button)
    .aria_label(t!("files-panel-toggle"))
    .aria_selected(is_open)
    .with_tooltip(t!("files-panel-toggle-help"))
    .debug_selector(|| PANEL_TOGGLE_SELECTOR.to_owned())
    .on_click(|_, _, cx| super::toggle_panel(cx))
}

#[cfg(test)]
mod tests {
    use super::*;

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
