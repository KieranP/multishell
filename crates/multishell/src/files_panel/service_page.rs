//! What the pull request and CI pages share: the scrolled list over its foot, a card, its notes,
//! a link to the service's site and a button. See docs/design/services/marks-and-pages.md.

use gpui::{
    AnyElement, App, Div, Hsla, Role, ScrollHandle, SharedString, Stateful, Window, div,
    prelude::*, px, svg,
};
use multishell_core::model::worktree::Worktree;
use multishell_ui::components::filled_button::{FilledButtonColors, filled_button};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::system_button::{
    SystemButtonSize, SystemButtonStyle, system_button,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    COLUMN_CORNER_RADIUS, GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics,
    SIDEBAR_LIST_SIDE_INSET,
};
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::file_rows::with_scroll_bar;
use super::{FilesPanel, LIST_BOTTOM_INSET};
use crate::workspace_state::saved_workspace;

/// Every services page's side margin, so its card, notes and rows line up.
pub(super) const PAGE_SIDE_INSET: f32 = SIDEBAR_LIST_SIDE_INSET + 4.0;
/// Between a card's or a row's leading glyph and its words.
pub(super) const PAGE_GLYPH_GAP: f32 = 8.0;
pub(super) const CARD_LINE_GAP: f32 = 6.0;
const CARD_PADDING: f32 = 12.0;
const NOTE_TOP_GAP: f32 = 6.0;
/// What the link's hit area adds around its glyph, half on each side.
const LINK_HIT_PADDING: f32 = 9.0;

/// The theme and sizes the parts of a page are drawn in.
#[derive(Clone, Copy)]
pub(super) struct PageLook<'a> {
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl PageLook<'_> {
    pub(super) fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }
}

pub(super) type ButtonPress = Box<dyn Fn(&mut Window, &mut App)>;

pub(super) fn shown_worktree(panel: &FilesPanel, cx: &App) -> Option<Worktree> {
    let id = panel.worktree.as_ref()?;
    saved_workspace(cx)?.worktree(id).cloned()
}

/// What it lists sets its own lines, by `sized_text`.
pub(super) fn page_list(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .flex()
        .flex_col()
        .pb(px(LIST_BOTTOM_INSET))
}

/// `list` with its scroll bar, over a foot that stays in place.
pub(super) fn page_over_foot(
    list: Stateful<Div>,
    scroll: &ScrollHandle,
    scroll_bar: &'static str,
    foot: impl IntoElement,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(with_scroll_bar(
            list,
            scroll.clone(),
            scroll_bar,
            theme,
            window,
            cx,
        ))
        .child(foot)
        .into_any_element()
}

/// On the header's fill, so it reads apart from what is under it.
pub(super) fn page_card(content: impl IntoElement, theme: &Theme) -> Div {
    let color = |key, section| theme.interface_color(key, section);
    div().flex_none().p(px(PAGE_SIDE_INSET)).child(
        div()
            .p(px(CARD_PADDING))
            .rounded(px(COLUMN_CORNER_RADIUS))
            .bg(color(
                InterfaceColorKey::Background,
                InterfaceSection::Header,
            ))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(
                InterfaceColorKey::Border,
                InterfaceSection::FilesPanel,
            ))
            .child(content),
    )
}

/// The trailing room a card's first line keeps clear of its link.
pub(super) fn link_clearance(metrics: Metrics) -> f32 {
    metrics.glyph() + LINK_HIT_PADDING
}

/// Floats over the top trailing corner of what holds it, so its hit area adds
/// no height there.
pub(super) fn corner_link(
    id: &'static str,
    help: String,
    theme: &Theme,
    metrics: Metrics,
    open: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let side = metrics.glyph();
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Button)
        .aria_label(help.clone())
        .with_tooltip(help)
        .absolute()
        .top(px(-LINK_HIT_PADDING / 2.0))
        .right(px(-LINK_HIT_PADDING / 2.0))
        .flex()
        .items_center()
        .justify_center()
        .size(px(side + LINK_HIT_PADDING))
        .child(
            svg()
                .path(Icon::ExternalLink.path())
                .size(px(side))
                .text_color(
                    theme.interface_color(
                        InterfaceColorKey::TextSecondary,
                        InterfaceSection::Header,
                    ),
                ),
        )
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
        .on_click(move |_, window, cx| open(window, cx))
}

/// Why what is above it may be out of date.
pub(super) fn page_note(
    id: String,
    text: String,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    read_text(SharedString::from(id.clone()), text)
        .debug_selector(move || id)
        .flex_none()
        .px(px(PAGE_SIDE_INSET))
        .pt(px(NOTE_TOP_GAP))
        .sized_text(metrics.caption())
        .text_color(theme.interface_color(
            InterfaceColorKey::TextTertiary,
            InterfaceSection::FilesPanel,
        ))
}

/// The system's own button, greyed where `press` is `None`.
pub(super) fn service_button(
    id: &'static str,
    label: impl Into<SharedString>,
    press: Option<ButtonPress>,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let style = match press {
        Some(_) => SystemButtonStyle::Plain,
        None => SystemButtonStyle::Disabled,
    };
    let size = SystemButtonSize::Small;
    system_button(id, label, None, size, style, theme, window).when_some(press, |button, press| {
        button.on_click(move |_, window, cx| press(window, cx))
    })
}

/// Greyed where `press` is `None`.
pub(super) fn page_button(
    id: &'static str,
    label: impl Into<SharedString>,
    press: Option<ButtonPress>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let colors = FilledButtonColors::of(theme, InterfaceSection::FilesPanel);
    filled_button(id, label, colors, metrics.caption(), press.is_some())
        .when_some(press, |button, press| {
            button.on_click(move |_, window, cx| press(window, cx))
        })
}

/// A services page's chevrons, and a check's Required tag.
pub(super) fn page_mark_size(metrics: Metrics) -> f32 {
    metrics.small() - 1.0
}
