//! What several of the panel's pages draw with.

use gpui::{
    App, Axis, Div, Entity, Hsla, MouseButton, Role, Stateful, Window, div, prelude::*, px,
};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::empty_page::empty_page;
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::scroll_bar::{Scrollable, scroll_bar, under_scroll_bar};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::row_menu::RowMenuTarget;
use super::{FilesPanel, LIST_SIDE_INSET};

pub(super) const FOOTER_SELECTOR: &str = "files-panel-footer";
pub(super) const ROW_ITEM_GAP: f32 = 5.0;
pub(super) const CHEVRON_COLUMN_WIDTH: f32 = 9.0;
const FIELD_TOP_INSET: f32 = 8.0;
const FIELD_BOTTOM_INSET: f32 = 6.0;

/// The theme and sizes the panel is drawn in.
#[derive(Clone, Copy)]
pub(super) struct PanelLook<'a> {
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl PanelLook<'static> {
    pub(super) fn of(cx: &App) -> PanelLook<'static> {
        let appearance = cx.global::<Appearance>();
        PanelLook {
            theme: appearance.theme,
            metrics: appearance.metrics,
        }
    }
}

impl PanelLook<'_> {
    pub(super) fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }

    pub(super) fn empty_page(&self, icon: Icon, title: String, detail: Option<String>) -> Div {
        let section = InterfaceSection::FilesPanel;
        empty_page(icon, title, detail, section, self.theme, self.metrics)
    }
}

/// Where a page's fields sit, under the header and over the rows.
pub(super) fn field_area() -> Div {
    div()
        .flex_none()
        .px(px(LIST_SIDE_INSET))
        .pt(px(FIELD_TOP_INSET))
        .pb(px(FIELD_BOTTOM_INSET))
}

/// A page's list filling the page, its bar over its right edge.
pub(super) fn with_scroll_bar(
    list: impl IntoElement,
    scrolled: impl Scrollable,
    id: &'static str,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let color = theme.interface_color(
        InterfaceColorKey::TextTertiary,
        InterfaceSection::FilesPanel,
    );
    let bar = scroll_bar(id, Axis::Vertical, scrolled, color, window, cx);
    under_scroll_bar(list, Some(bar))
}

/// A file's or folder's glyph, in a column as wide as the sidebar's.
pub(super) fn row_glyph(icon: Icon, color: Hsla, metrics: Metrics) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_center()
        .w(px(metrics.glyph()))
        .child(icon_glyph(icon, metrics.glyph(), color))
}

/// The column before a file row's glyph, held where `is_expanded` is `None`
/// and nothing collapses.
pub(super) fn chevron_column(is_expanded: Option<bool>, look: PanelLook<'_>) -> Div {
    let color = look.color(InterfaceColorKey::TextTertiary);
    let size = look.metrics.small();
    div()
        .flex_none()
        .flex()
        .justify_center()
        .w(px(CHEVRON_COLUMN_WIDTH))
        .children(is_expanded.map(|is_expanded| disclosure_chevron(is_expanded, size, color)))
}

/// Its words alone, at the caption's size.
pub(super) fn caption_button(
    id: &'static str,
    label: String,
    color: Hsla,
    look: PanelLook<'_>,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Button)
        .aria_label(label.clone())
        .text_size(px(look.metrics.caption()))
        .text_color(color)
        .child(label)
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
}

pub(super) fn opening_file_menu(
    row: Stateful<Div>,
    path: String,
    panel: Entity<FilesPanel>,
) -> Stateful<Div> {
    row.on_mouse_down(MouseButton::Right, move |event, _, cx| {
        panel.update(cx, |panel, cx| {
            let target = RowMenuTarget::File(path.clone());
            panel.open_row_menu(target, event.position, cx);
        });
    })
}
