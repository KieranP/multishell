//! A menu a right click opens at the pointer, as GPUI draws none: a column of
//! items over everything, gone on a click outside it or on an item.

use gpui::{
    AnyElement, App, ClickEvent, Hsla, MouseButton, Pixels, Point, SharedString, Window, anchored,
    deferred, div, prelude::*, px,
};

/// As an AppKit menu sets its items: a row's height and its text's inset.
const ITEM_HEIGHT: f32 = 22.0;
const ITEM_SIDE_INSET: f32 = 10.0;
const MENU_PADDING: f32 = 5.0;
const MENU_CORNER_RADIUS: f32 = 7.0;
const ITEM_CORNER_RADIUS: f32 = 4.0;
const MENU_MIN_WIDTH: f32 = 160.0;
/// Kept off the window's edges, as a menu near one opens back toward the middle.
const WINDOW_MARGIN: f32 = 8.0;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) struct ContextMenuItem {
    label: SharedString,
    on_click: ClickHandler,
}

impl ContextMenuItem {
    pub(crate) fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> ContextMenuItem {
        ContextMenuItem {
            label: label.into(),
            on_click: Box::new(on_click),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ContextMenuColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
    /// Under the item the pointer is on.
    pub(crate) highlight: Hsla,
}

/// The menu at `position`, in window coordinates. `dismiss` runs on a click
/// outside it; an item's own handler closes it.
pub(crate) fn context_menu(
    position: Point<Pixels>,
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let rows = items.into_iter().enumerate().map(|(index, item)| {
        let on_click = item.on_click;
        div()
            .id(("context-menu-item", index))
            .flex()
            .items_center()
            .h(px(ITEM_HEIGHT))
            .px(px(ITEM_SIDE_INSET))
            .rounded(px(ITEM_CORNER_RADIUS))
            .text_size(px(font_size))
            .text_color(colors.text)
            .hover(|row| row.bg(colors.highlight))
            .child(item.label)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    });
    let menu = div()
        .occlude()
        .min_w(px(MENU_MIN_WIDTH))
        .p(px(MENU_PADDING))
        .flex()
        .flex_col()
        .rounded(px(MENU_CORNER_RADIUS))
        .border_1()
        .border_color(colors.border)
        .bg(colors.background)
        .shadow_md()
        .children(rows)
        .on_mouse_down_out(move |_, window, cx| dismiss(window, cx))
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
    deferred(
        anchored()
            .position(position)
            .snap_to_window_with_margin(px(WINDOW_MARGIN))
            .child(menu),
    )
    .with_priority(1)
    .into_any_element()
}
