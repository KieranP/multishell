//! What the pull request and CI pages share: a card, the notes under it, a link
//! to the service's site and a button. See Docs/design/services/marks-and-pages.md.

use gpui::{App, Div, Role, SharedString, Stateful, Window, div, prelude::*, px, svg};

use crate::components::filled_button::{FilledButtonColors, filled_button};
use crate::components::screen_reader::read_text;
use crate::components::system_button::{SystemButtonSize, SystemButtonStyle, system_button};
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{COLUMN_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics, SIDEBAR_LIST_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Every services page's side margin, so its card, notes and rows line up.
pub(super) const PAGE_SIDE_INSET: f32 = SIDEBAR_LIST_SIDE_INSET + 4.0;
/// Between a card's or a row's leading glyph and its words.
pub(super) const PAGE_GLYPH_GAP: f32 = 8.0;
pub(super) const CARD_LINE_GAP: f32 = 6.0;
const CARD_PADDING: f32 = 12.0;
const NOTE_TOP_GAP: f32 = 6.0;
/// What the link's hit area adds around its glyph, half on each side.
const LINK_HIT_PADDING: f32 = 9.0;

pub(super) type ButtonPress = Box<dyn Fn(&mut Window, &mut App)>;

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
        .text_size(px(metrics.caption()))
        .text_color(theme.interface_color(
            InterfaceColorKey::TextTertiary,
            InterfaceSection::FilesPanel,
        ))
}

/// The system's own, as Swift left these; greyed where `press` is `None`.
pub(super) fn service_button(
    id: &'static str,
    label: impl Into<SharedString>,
    size: SystemButtonSize,
    press: Option<ButtonPress>,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let style = match press {
        Some(_) => SystemButtonStyle::Plain,
        None => SystemButtonStyle::Disabled,
    };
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
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let colors = FilledButtonColors {
        fill: color(InterfaceColorKey::Fill),
        text: color(InterfaceColorKey::Text),
    };
    filled_button(id, label, colors, metrics.caption(), press.is_none())
        .when_some(press, |button, press| {
            button.on_click(move |_, window, cx| press(window, cx))
        })
}
