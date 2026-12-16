//! A menu a right click or a menu button opens, as GPUI draws none: a column
//! of items over everything, gone on a click outside it or on an item.

mod menu_keyboard;

use std::rc::Rc;

use gpui::{
    AccessibleAction, Anchor, AnyElement, App, ClickEvent, Context, FontWeight, HoverListenerMode,
    Hsla, MouseButton, Pixels, Point, Role, SharedString, Toggled, Window, anchored, deferred, div,
    prelude::*, px, svg,
};

pub(crate) use menu_keyboard::has_open_menu;
#[cfg(test)]
pub(crate) use menu_keyboard::open_menu_for_test;
use menu_keyboard::{Choose, Dismiss, MenuKeyboard, MenuRow};

use super::screen_reader::ScreenReaderText;
use crate::icons::Icon;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// As an AppKit menu sets its items: a row's height and its text's inset.
const ITEM_HEIGHT: f32 = 22.0;
const ITEM_SIDE_INSET: f32 = 10.0;
const MARK_GAP: f32 = 6.0;
const MARK_SIDE: f32 = 14.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
const MENU_PADDING: f32 = 5.0;
const MENU_CORNER_RADIUS: f32 = 7.0;
const ITEM_CORNER_RADIUS: f32 = 4.0;
const MENU_MIN_WIDTH: f32 = 160.0;
/// AppKit draws an item it cannot act on at about this share of its text.
const DISABLED_TEXT_OPACITY: f32 = 0.35;
const HEADING_TEXT_OPACITY: f32 = 0.6;
const DETAIL_TEXT_OPACITY: f32 = 0.6;
const KEYS_GAP: f32 = 18.0;
const HEADING_SIZE_BELOW_ITEMS: f32 = 2.0;
/// Kept off the window's edges, as a menu near one opens back toward the middle.
const WINDOW_MARGIN: f32 = 8.0;

/// What a menu item does to the view that opened the menu.
pub(crate) type ViewAction<V> = Box<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// Closes a menu, shared by the items that another view made for it.
pub(crate) type MenuClose = Rc<dyn Fn(&mut Window, &mut App)>;

pub(crate) enum ContextMenuItem {
    Action {
        label: SharedString,
        mark: Option<AnyElement>,
        /// `None` for an item of a menu that chooses nothing.
        is_checked: Option<bool>,
        /// Drawn between the mark and the label, as an AppKit item's image.
        icon: Option<AnyElement>,
        /// Dimmed after the label.
        detail: Option<SharedString>,
        /// At the row's end, as a menu bar draws an item's keys.
        keys: Option<SharedString>,
        /// `None` draws the item dimmed and leaves it inert.
        on_click: Option<Choose>,
    },
    Separator,
    /// Names the items under it and takes no click.
    Heading(SharedString),
}

impl ContextMenuItem {
    pub(crate) fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> ContextMenuItem {
        ContextMenuItem::Action {
            label: label.into(),
            mark: None,
            is_checked: None,
            icon: None,
            detail: None,
            keys: None,
            on_click: Some(Rc::new(on_click)),
        }
    }

    /// Shown, as AppKit shows an item whose action does not apply, but inert.
    pub(crate) fn disabled(mut self, is_disabled: bool) -> ContextMenuItem {
        if let ContextMenuItem::Action { on_click, .. } = &mut self
            && is_disabled
        {
            *on_click = None;
        }
        self
    }

    /// Closes the menu of the view it is drawn in before it acts on another.
    pub(crate) fn closing(mut self, close: MenuClose) -> ContextMenuItem {
        if let ContextMenuItem::Action { on_click, .. } = &mut self
            && let Some(act) = on_click.take()
        {
            *on_click = Some(Rc::new(move |event, window, cx| {
                close(window, cx);
                act(event, window, cx);
            }));
        }
        self
    }

    /// A glyph before the label, in a square of its own.
    pub(crate) fn with_mark(mut self, element: AnyElement) -> ContextMenuItem {
        if let ContextMenuItem::Action { mark, .. } = &mut self {
            *mark = Some(element);
        }
        self
    }

    /// A menu's chosen item is ticked; one not chosen keeps the tick's room.
    pub(crate) fn with_check(mut self, is_chosen: bool, size: f32, color: Hsla) -> ContextMenuItem {
        if let ContextMenuItem::Action {
            mark, is_checked, ..
        } = &mut self
        {
            *mark = Some(check_mark(is_chosen, size, color));
            *is_checked = Some(is_chosen);
        }
        self
    }

    /// An image after the mark, before the label.
    pub(crate) fn with_icon(mut self, element: AnyElement) -> ContextMenuItem {
        if let ContextMenuItem::Action { icon, .. } = &mut self {
            *icon = Some(element);
        }
        self
    }

    pub(crate) fn with_detail(mut self, text: impl Into<SharedString>) -> ContextMenuItem {
        if let ContextMenuItem::Action { detail, .. } = &mut self {
            *detail = Some(text.into());
        }
        self
    }

    pub(crate) fn with_keys(mut self, text: impl Into<SharedString>) -> ContextMenuItem {
        if let ContextMenuItem::Action { keys, .. } = &mut self {
            *keys = Some(text.into());
        }
        self
    }

    fn keyboard_row(&self) -> MenuRow {
        match self {
            ContextMenuItem::Action {
                label,
                is_checked,
                on_click,
                ..
            } => MenuRow {
                label: label.clone(),
                is_checked: *is_checked == Some(true),
                choose: on_click.clone(),
            },
            ContextMenuItem::Separator | ContextMenuItem::Heading(_) => MenuRow::default(),
        }
    }
}

#[cfg(test)]
impl ContextMenuItem {
    pub(crate) fn label_for_test(&self) -> Option<&str> {
        match self {
            ContextMenuItem::Action { label, .. } | ContextMenuItem::Heading(label) => Some(label),
            ContextMenuItem::Separator => None,
        }
    }

    pub(crate) fn click_for_test(&self, window: &mut Window, cx: &mut App) {
        let ContextMenuItem::Action {
            on_click: Some(on_click),
            ..
        } = self
        else {
            panic!("the item takes no click");
        };
        on_click(&ClickEvent::default(), window, cx);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ContextMenuColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
    /// Under the item the pointer or the arrow keys are on.
    pub(crate) highlight: Hsla,
}

impl ContextMenuColors {
    /// The quick switcher's: a panel floating over the window, as a menu is.
    pub(crate) fn of(theme: &Theme) -> ContextMenuColors {
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        ContextMenuColors {
            background: color(InterfaceColorKey::Background),
            border: color(InterfaceColorKey::Border),
            text: color(InterfaceColorKey::Text),
            highlight: color(InterfaceColorKey::SelectionBackground),
        }
    }
}

/// Where the menu opens: at a point in window coordinates, as a right click
/// asks, or where the element holding it is laid out, under a menu button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MenuPlacement {
    At(Point<Pixels>),
    InPlace,
    /// As `InPlace`, opened on its chosen item as a pop-up's list is.
    PopUp,
    /// As `InPlace`, its foot there: over a menu button at a window's foot.
    Above,
}

fn check_mark(is_checked: bool, size: f32, color: Hsla) -> AnyElement {
    if !is_checked {
        return div().into_any_element();
    }
    svg()
        .path(Icon::Checkmark.path())
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

pub(crate) trait MenuButton: StatefulInteractiveElement + Sized {
    /// Opens or closes a menu on the press: the press dismisses an open one, so
    /// a click, which comes at the release, would open it again.
    fn on_menu_press(self, toggle: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        let toggle = Rc::new(toggle);
        let toggle_for_screen_reader = toggle.clone();
        self.on_mouse_down(MouseButton::Left, move |_, window, cx| {
            toggle(&(), window, cx);
        })
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            toggle_for_screen_reader(&(), window, cx);
        })
    }
}

impl<E: StatefulInteractiveElement> MenuButton for E {}

/// A menu's `dismiss` for a view that keeps its open menu in `menu_of`: it
/// closes `shown` only, so the click that opened another menu keeps that one.
pub(crate) fn dismissing<V: 'static, M: PartialEq + 'static>(
    shown: M,
    menu_of: fn(&mut V) -> &mut Option<M>,
    cx: &Context<V>,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let dismiss = cx.listener(move |view: &mut V, _: &(), _, cx| {
        let menu = menu_of(view);
        if menu.as_ref() == Some(&shown) {
            *menu = None;
            cx.notify();
        }
    });
    move |window, cx| dismiss(&(), window, cx)
}

/// `dismiss` runs on a click outside it, after that click's own handlers, so
/// the button that opened it can close it; an item's own handler closes it.
pub(crate) fn context_menu(
    placement: MenuPlacement,
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Menu {
        placement,
        items,
        colors,
        font_size,
        dismiss: Rc::new(dismiss),
        max_height: None,
    }
    .into_any_element()
}

/// A pop-up's list of more items than a window holds, such as every font,
/// scrolling past `max_height`.
pub(crate) fn scrolling_context_menu(
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    max_height: f32,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Menu {
        placement: MenuPlacement::PopUp,
        items,
        colors,
        font_size,
        dismiss: Rc::new(dismiss),
        max_height: Some(max_height),
    }
    .into_any_element()
}

#[derive(IntoElement)]
struct Menu {
    placement: MenuPlacement,
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    dismiss: Dismiss,
    max_height: Option<f32>,
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let keyboard = window.use_keyed_state("context-menu-keyboard", cx, MenuKeyboard::new);
        let rows = self.items.iter().map(ContextMenuItem::keyboard_row);
        let (highlighted, scroll) = keyboard.update(cx, |keyboard, _| {
            keyboard.redraw(self.placement, rows.collect(), self.dismiss.clone());
            (keyboard.highlighted(), keyboard.scroll().clone())
        });
        let look = ItemLook {
            colors: self.colors,
            font_size: self.font_size,
            has_marks: self
                .items
                .iter()
                .any(|item| matches!(item, ContextMenuItem::Action { mark: Some(_), .. })),
        };
        let rows = self
            .items
            .into_iter()
            .enumerate()
            .map(|(index, item)| item_row(index, item, highlighted == Some(index), look));
        let (moved, left, scrolled) = (keyboard.clone(), keyboard.clone(), keyboard);
        let dismiss = self.dismiss;
        let menu = div()
            .id("context-menu")
            .role(Role::Menu)
            .track_scroll(&scroll)
            .when_some(self.max_height, |menu, height| {
                menu.max_h(px(height)).overflow_y_scroll()
            })
            .occlude()
            .min_w(px(MENU_MIN_WIDTH))
            .p(px(MENU_PADDING))
            .flex()
            .flex_col()
            .rounded(px(MENU_CORNER_RADIUS))
            .border_1()
            .border_color(self.colors.border)
            .bg(self.colors.background)
            .shadow_md()
            .children(rows)
            .on_mouse_move(move |_, window, cx| {
                moved.update(cx, |menu, cx| menu.point_at_row_under_pointer(window, cx));
            })
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(move |is_over, _, cx| {
                if !is_over {
                    left.update(cx, |menu, cx| menu.point_at(None, cx));
                }
            })
            .on_scroll(move |_, window, _| {
                let scrolled = scrolled.clone();
                window.on_next_frame(move |window, cx| {
                    scrolled.update(cx, |menu, cx| menu.point_at_row_under_pointer(window, cx));
                });
            })
            .on_mouse_down_out(move |_, window, cx| {
                let dismiss = dismiss.clone();
                window.defer(cx, move |window, cx| dismiss(window, cx));
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        let anchored = match self.placement {
            MenuPlacement::At(position) => anchored().position(position),
            MenuPlacement::InPlace | MenuPlacement::PopUp => anchored(),
            MenuPlacement::Above => anchored().anchor(Anchor::BottomLeft),
        };
        deferred(
            anchored
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(menu),
        )
        .with_priority(1)
    }
}

#[derive(Clone, Copy)]
struct ItemLook {
    colors: ContextMenuColors,
    font_size: f32,
    /// Every item keeps a mark's room where any has one.
    has_marks: bool,
}

fn item_row(
    index: usize,
    item: ContextMenuItem,
    is_highlighted: bool,
    look: ItemLook,
) -> AnyElement {
    let colors = look.colors;
    match item {
        ContextMenuItem::Separator => div()
            .flex_none()
            .h(px(SEPARATOR_HEIGHT))
            .flex()
            .items_center()
            .px(px(ITEM_SIDE_INSET))
            .child(div().w_full().h(px(1.0)).bg(colors.border))
            .into_any_element(),
        ContextMenuItem::Heading(label) => div()
            .id(("context-menu-heading", index))
            .reads_as(label.clone())
            .flex_none()
            .flex()
            .items_center()
            .h(px(ITEM_HEIGHT))
            .px(px(ITEM_SIDE_INSET))
            .text_size(px(look.font_size - HEADING_SIZE_BELOW_ITEMS))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .opacity(HEADING_TEXT_OPACITY)
            .child(label)
            .into_any_element(),
        ContextMenuItem::Action {
            label,
            mark,
            is_checked,
            icon,
            detail,
            keys,
            on_click,
        } => {
            let row = div()
                .id(("context-menu-item", index))
                .debug_selector(move || format!("context-menu-item {index}"))
                .map(|row| match is_checked {
                    Some(is_checked) => row
                        .role(Role::MenuItemCheckBox)
                        .aria_toggled(Toggled::from(is_checked)),
                    None => row.role(Role::MenuItem),
                })
                .aria_label(label.clone())
                .flex()
                .items_center()
                .gap(px(MARK_GAP))
                .h(px(ITEM_HEIGHT))
                .px(px(ITEM_SIDE_INSET))
                .rounded(px(ITEM_CORNER_RADIUS))
                .text_size(px(look.font_size))
                .text_color(colors.text)
                .when(is_highlighted, |row| row.bg(colors.highlight))
                .when(look.has_marks, |row| {
                    row.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(MARK_SIDE))
                            .children(mark),
                    )
                })
                .children(icon)
                .child(label)
                .children(detail.map(|it| div().opacity(DETAIL_TEXT_OPACITY).child(it)))
                .children(keys.map(|it| {
                    div()
                        .ml_auto()
                        .pl(px(KEYS_GAP))
                        .opacity(DETAIL_TEXT_OPACITY)
                        .child(it)
                }));
            match on_click {
                Some(on_click) => row
                    .on_click(move |event, window, cx| on_click(event, window, cx))
                    .into_any_element(),
                None => row
                    .opacity(DISABLED_TEXT_OPACITY)
                    .a11y_synthetic_children(|row| row.parent_node().set_disabled())
                    .into_any_element(),
            }
        }
    }
}

#[cfg(test)]
mod in_use;

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, hsla, point};

    use super::*;

    struct TwoRows {
        menu: Option<usize>,
    }

    impl Render for TwoRows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = ContextMenuColors {
                background: hsla(0., 0., 0., 1.),
                border: hsla(0., 0., 0.5, 1.),
                text: hsla(0., 0., 1., 1.),
                highlight: hsla(0.6, 0.5, 0.5, 1.),
            };
            let row = |index: usize, cx: &mut Context<Self>| {
                div()
                    .id(("row", index))
                    .h(px(40.0))
                    .w(px(200.0))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |view, _, _, cx| {
                            view.menu = Some(index);
                            cx.notify();
                        }),
                    )
            };
            let menu = self.menu.map(|index| {
                context_menu(
                    MenuPlacement::At(point(px(400.0), px(40.0 * index as f32))),
                    vec![ContextMenuItem::new("Item", |_, _, _| {})],
                    colors,
                    13.0,
                    dismissing(index, |view: &mut TwoRows| &mut view.menu, cx),
                )
            });
            div()
                .size_full()
                .child(row(0, cx))
                .child(row(1, cx))
                .children(menu)
        }
    }

    #[test]
    fn a_right_click_on_another_row_while_a_menu_is_open_opens_that_rows_menu() {
        let mut cx = TestAppContext::single();
        let (view, cx) = cx.add_window_view(|_, _| TwoRows { menu: None });
        cx.simulate_mouse_down(
            point(px(10.0), px(10.0)),
            MouseButton::Right,
            Modifiers::none(),
        );
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.menu), Some(0));

        cx.simulate_mouse_down(
            point(px(10.0), px(50.0)),
            MouseButton::Right,
            Modifiers::none(),
        );
        cx.run_until_parked();

        assert_eq!(view.read_with(cx, |view, _| view.menu), Some(1));
    }

    #[test]
    fn a_click_outside_every_row_closes_the_open_menu() {
        let mut cx = TestAppContext::single();
        let (view, cx) = cx.add_window_view(|_, _| TwoRows { menu: None });
        cx.simulate_mouse_down(
            point(px(10.0), px(10.0)),
            MouseButton::Right,
            Modifiers::none(),
        );
        cx.run_until_parked();

        cx.simulate_mouse_down(
            point(px(10.0), px(300.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.run_until_parked();

        assert_eq!(view.read_with(cx, |view, _| view.menu), None);
    }
}
