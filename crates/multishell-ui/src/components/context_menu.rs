//! A menu a right click or a menu button opens, as GPUI draws none: a column
//! of items over everything, gone on a click outside it or on an item.

mod menu_keyboard;
mod menu_state;
mod submenu;

use std::rc::Rc;

use gpui::{
    AccessibleAction, Anchor, AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight,
    HoverListenerMode, Hsla, MouseButton, MouseUpEvent, Pixels, Point, Role, ScrollHandle,
    SharedString, Stateful, Toggled, Window, anchored, deferred, div, prelude::*, px, svg,
};

pub use self::menu_keyboard::has_open_menu;
#[cfg(any(test, feature = "test-support"))]
pub use self::menu_keyboard::open_menu_for_test;
use self::menu_state::{Choose, Dismiss, MenuRow, MenuState, RowAct};
use self::submenu::SubmenuRow;
use super::screen_reader::{DisabledControl, ScreenReaderText, announcement};
use crate::components::window_cover::WindowCover;
use crate::icons::Icon;
use crate::metrics::text_line_height;
use crate::sized_text::SizedText;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// As an AppKit menu sets its items: a row's height and its text's inset.
const ITEM_HEIGHT: f32 = 24.0;
const ITEM_SIDE_INSET: f32 = 11.0;
/// What AppKit adds to an item's height for a subtitle.
const SUBTITLE_HEIGHT: f32 = 12.0;
/// What AppKit leaves of that item above and below its two lines.
const SUBTITLED_ITEM_CLEARANCE: f32 = 4.0;
const MARK_GAP: f32 = 6.0;
const MARK_SIDE: f32 = 14.0;
const SEPARATOR_HEIGHT: f32 = 11.0;
const MENU_PADDING: f32 = 5.0;
const MENU_CORNER_RADIUS: f32 = 12.0;
const ITEM_CORNER_RADIUS: f32 = MENU_CORNER_RADIUS - MENU_PADDING;
/// AppKit's tertiary label over its label, for an item it cannot act on and for a heading.
const DISABLED_TEXT_OPACITY: f32 = 0.3;
const HEADING_TEXT_OPACITY: f32 = 0.3;
const SUBTITLE_TEXT_OPACITY: f32 = 0.6;
const KEYS_TEXT_OPACITY: f32 = 0.6;
const KEYS_GAP: f32 = 18.0;
const SMALL_SIZE_BELOW_ITEMS: f32 = 2.0;
/// Kept off the window's edges, as a menu near one opens back toward the middle.
const WINDOW_MARGIN: f32 = 8.0;

/// What a menu item does to the view that opened the menu.
pub type ViewAction<V> = Box<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// Closes a menu, shared by the items that another view made for it.
pub type MenuClose = Rc<dyn Fn(&mut Window, &mut App)>;

pub enum ContextMenuItem {
    Action(MenuAction),
    Separator,
    /// Names the items under it and takes no click.
    Heading(SharedString),
    /// Opens `items` beside its row, for the pointer on either or by key.
    Submenu {
        label: SharedString,
        items: Vec<ContextMenuItem>,
        is_disabled: bool,
    },
}

/// An item that does something, and what is drawn beside its label.
pub struct MenuAction {
    label: SharedString,
    mark: Option<AnyElement>,
    /// `None` for an item of a menu that chooses nothing.
    is_checked: Option<bool>,
    /// Drawn between the mark and the label, as an AppKit item's image.
    icon: Option<AnyElement>,
    /// Small and dimmed under the label.
    subtitle: Option<SharedString>,
    /// At the row's end, as a menu bar draws an item's keys.
    keys: Option<SharedString>,
    /// `None` draws the item dimmed and leaves it inert.
    on_click: Option<Choose>,
}

impl MenuAction {
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> MenuAction {
        MenuAction {
            label: label.into(),
            mark: None,
            is_checked: None,
            icon: None,
            subtitle: None,
            keys: None,
            on_click: Some(Rc::new(on_click)),
        }
    }

    /// A glyph before the label, in a square of its own.
    pub fn with_mark(mut self, mark: AnyElement) -> MenuAction {
        self.mark = Some(mark);
        self
    }

    /// A menu's chosen item is ticked; one not chosen keeps the tick's room.
    pub fn with_check(mut self, is_chosen: bool, size: f32, color: Hsla) -> MenuAction {
        self.mark = Some(check_mark(is_chosen, size, color));
        self.is_checked = Some(is_chosen);
        self
    }

    pub fn with_icon(mut self, icon: AnyElement) -> MenuAction {
        self.icon = Some(icon);
        self
    }

    pub fn with_subtitle(mut self, subtitle: impl Into<SharedString>) -> MenuAction {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn with_keys(mut self, keys: impl Into<SharedString>) -> MenuAction {
        self.keys = Some(keys.into());
        self
    }
}

impl From<MenuAction> for ContextMenuItem {
    fn from(action: MenuAction) -> ContextMenuItem {
        ContextMenuItem::Action(action)
    }
}

impl ContextMenuItem {
    /// A `MenuAction` with nothing beside its label.
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> ContextMenuItem {
        MenuAction::new(label, on_click).into()
    }

    pub fn submenu(label: impl Into<SharedString>, items: Vec<ContextMenuItem>) -> ContextMenuItem {
        ContextMenuItem::Submenu {
            label: label.into(),
            items,
            is_disabled: false,
        }
    }

    /// Shown, as AppKit shows an item whose action does not apply, but inert.
    pub fn disabled(mut self, is_disabled: bool) -> ContextMenuItem {
        match &mut self {
            ContextMenuItem::Action(action) if is_disabled => action.on_click = None,
            ContextMenuItem::Submenu {
                is_disabled: is_row_disabled,
                ..
            } => *is_row_disabled = is_disabled,
            _ => {}
        }
        self
    }

    /// Closes the menu of the view it is drawn in before it acts on another.
    pub fn closing(mut self, close: MenuClose) -> ContextMenuItem {
        match &mut self {
            ContextMenuItem::Action(action) => {
                if let Some(act) = action.on_click.take() {
                    action.on_click = Some(Rc::new(move |event, window, cx| {
                        close(window, cx);
                        act(event, window, cx);
                    }));
                }
            }
            ContextMenuItem::Submenu { items, .. } => {
                let closing = std::mem::take(items).into_iter();
                *items = closing.map(|item| item.closing(close.clone())).collect();
            }
            ContextMenuItem::Separator | ContextMenuItem::Heading(_) => {}
        }
        self
    }

    fn state_row(&self) -> MenuRow {
        match self {
            ContextMenuItem::Action(action) => MenuRow {
                label: action.label.clone(),
                spoken: spoken_item(action).into(),
                is_checked: action.is_checked == Some(true),
                act: (action.on_click.clone()).map_or(RowAct::Inert, RowAct::Choose),
            },
            ContextMenuItem::Submenu {
                label,
                items,
                is_disabled: false,
            } => MenuRow {
                label: label.clone(),
                spoken: label.clone(),
                is_checked: false,
                act: RowAct::OpenSubmenu(items.iter().map(ContextMenuItem::state_row).collect()),
            },
            _ => MenuRow::default(),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
#[expect(clippy::panic, reason = "only tests call these")]
impl ContextMenuItem {
    pub fn label_for_test(&self) -> Option<&str> {
        match self {
            ContextMenuItem::Action(MenuAction { label, .. })
            | ContextMenuItem::Heading(label)
            | ContextMenuItem::Submenu { label, .. } => Some(label),
            ContextMenuItem::Separator => None,
        }
    }

    pub fn submenu_items_for_test(&self) -> Option<&[ContextMenuItem]> {
        match self {
            ContextMenuItem::Submenu { items, .. } => Some(items),
            _ => None,
        }
    }

    pub fn is_disabled_for_test(&self) -> bool {
        match self {
            ContextMenuItem::Action(action) => action.on_click.is_none(),
            ContextMenuItem::Submenu { is_disabled, .. } => *is_disabled,
            ContextMenuItem::Separator | ContextMenuItem::Heading(_) => false,
        }
    }

    pub fn click_for_test(&self, window: &mut Window, cx: &mut App) {
        let ContextMenuItem::Action(MenuAction {
            on_click: Some(on_click),
            ..
        }) = self
        else {
            panic!("the item takes no click");
        };
        on_click(&ClickEvent::default(), window, cx);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMenuColors {
    pub background: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    /// Under the item the pointer or the arrow keys are on.
    pub highlight: Hsla,
}

impl ContextMenuColors {
    /// The quick switcher's: a panel floating over the window, as a menu is.
    pub fn of(theme: &Theme) -> ContextMenuColors {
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
pub enum MenuPlacement {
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
pub fn dismissing<V: 'static, M: PartialEq + 'static>(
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
pub fn context_menu(
    placement: MenuPlacement,
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Menu {
        placement,
        items,
        look: MenuLook { colors, font_size },
        dismiss: Rc::new(dismiss),
        max_height: None,
    }
    .into_any_element()
}

/// A pop-up's list of more items than a window holds, such as every font,
/// scrolling past `max_height`.
pub fn scrolling_context_menu(
    items: Vec<ContextMenuItem>,
    colors: ContextMenuColors,
    font_size: f32,
    max_height: f32,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Menu {
        placement: MenuPlacement::PopUp,
        items,
        look: MenuLook { colors, font_size },
        dismiss: Rc::new(dismiss),
        max_height: Some(max_height),
    }
    .into_any_element()
}

#[derive(Clone, Copy)]
struct MenuLook {
    colors: ContextMenuColors,
    font_size: f32,
}

#[derive(IntoElement)]
struct Menu {
    placement: MenuPlacement,
    items: Vec<ContextMenuItem>,
    look: MenuLook,
    dismiss: Dismiss,
    max_height: Option<f32>,
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state("context-menu-state", cx, MenuState::new);
        let state_rows = self.items.iter().map(ContextMenuItem::state_row).collect();
        let (highlighted, drawn, said) = state.update(cx, |state, _| {
            state.redraw(self.placement, state_rows, self.dismiss.clone());
            let said = state.said.clone();
            (state.highlighted, state.drawn.clone(), said)
        });
        let rows = menu_rows(
            "context-menu-item",
            self.items,
            highlighted,
            self.look,
            &state,
        );
        let dismiss = self.dismiss;
        let tallest = tallest_in(window);
        let tallest = self
            .max_height
            .map_or(tallest, |height| tallest.min(px(height)));
        let menu = menu_card("context-menu", rows, &drawn, self.look.colors, &state)
            .max_h(tallest)
            .child(WindowCover)
            .children(said.map(|(count, spoken)| {
                announcement(("context-menu-key-press", count), spoken.to_string())
            }))
            .on_mouse_down_out(move |event, window, cx| {
                // A submenu's panel is the menu's own, though it is drawn outside it.
                if state.read(cx).is_over_submenu(event.position) {
                    return;
                }
                state.update(cx, |state, _| state.note_press(event.position));
                let dismiss = dismiss.clone();
                window.defer(cx, move |window, cx| dismiss(window, cx));
            });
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

/// A menu of more items than this scrolls.
fn tallest_in(window: &Window) -> Pixels {
    window.viewport_size().height - px(WINDOW_MARGIN * 2.0)
}

/// `drawn` learns where the card and each of its rows are.
fn menu_card(
    id: &'static str,
    rows: Vec<AnyElement>,
    drawn: &ScrollHandle,
    colors: ContextMenuColors,
    state: &Entity<MenuState>,
) -> Stateful<Div> {
    let follow = {
        let state = state.clone();
        move |window: &Window, cx: &mut App| {
            let position = window.mouse_position();
            state.update(cx, |state, cx| state.follow_pointer(position, cx));
        }
    };
    let (moved, left, scrolled) = (follow.clone(), follow.clone(), follow);
    let pressed = state.clone();
    let let_go = {
        let state = state.clone();
        move |event: &MouseUpEvent, window: &mut Window, cx: &mut App| {
            let taken = state.update(cx, |state, _| state.let_go(event.position));
            if let Some(choose) = taken {
                choose(&ClickEvent::default(), window, cx);
            }
        }
    };
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Menu)
        .track_scroll(drawn)
        .overflow_y_scroll()
        .occlude()
        .p(px(MENU_PADDING))
        .flex()
        .flex_col()
        .rounded(px(MENU_CORNER_RADIUS))
        .border_1()
        .border_color(colors.border)
        .bg(colors.background)
        .shadow_md()
        .children(rows)
        .on_mouse_move(move |_, window, cx| moved(window, cx))
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_hover(move |is_over, window, cx| {
            if !is_over {
                left(window, cx);
            }
        })
        .on_scroll(move |_, window, _| {
            let scrolled = scrolled.clone();
            window.on_next_frame(move |window, cx| scrolled(window, cx));
        })
        .capture_any_mouse_down(move |event, _, cx| {
            pressed.update(cx, |state, _| state.note_press(event.position));
        })
        .on_mouse_up(MouseButton::Left, let_go.clone())
        .on_mouse_up(MouseButton::Right, let_go)
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}

/// `name` tells a submenu's rows from those of the menu around it.
fn menu_rows(
    name: &'static str,
    items: Vec<ContextMenuItem>,
    highlighted: Option<usize>,
    look: MenuLook,
    state: &Entity<MenuState>,
) -> Vec<AnyElement> {
    let MenuLook { colors, font_size } = look;
    let has_marks = items
        .iter()
        .any(|item| matches!(item, ContextMenuItem::Action(action) if action.mark.is_some()));
    let item_row = |index: usize| {
        item_row(name, index, colors, font_size)
            .when(highlighted == Some(index), |row| row.bg(colors.highlight))
    };
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| match item {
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
                .text_size(px(font_size - SMALL_SIZE_BELOW_ITEMS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text)
                .opacity(HEADING_TEXT_OPACITY)
                .child(label)
                .into_any_element(),
            ContextMenuItem::Action(action) => {
                let spoken = spoken_item(&action);
                let MenuAction {
                    label,
                    mark,
                    is_checked,
                    icon,
                    subtitle,
                    keys,
                    on_click,
                } = action;
                let row = item_row(index)
                    .map(|row| match is_checked {
                        Some(is_checked) => row
                            .role(Role::MenuItemCheckBox)
                            .aria_toggled(Toggled::from(is_checked)),
                        None => row.role(Role::MenuItem),
                    })
                    .aria_label(spoken)
                    .when(has_marks, |row| row.child(mark_square(mark)))
                    .children(icon)
                    .map(|row| match subtitle {
                        Some(subtitle) => row
                            .h(px(subtitled_item_height(font_size)))
                            .child(label_over_subtitle(label, subtitle, font_size)),
                        None => row.child(label),
                    })
                    .children(keys.map(|it| {
                        div()
                            .ml_auto()
                            .pl(px(KEYS_GAP))
                            .opacity(KEYS_TEXT_OPACITY)
                            .child(it)
                    }));
                match on_click {
                    Some(on_click) => row
                        .on_click(move |event, window, cx| on_click(event, window, cx))
                        .into_any_element(),
                    None => row
                        .opacity(DISABLED_TEXT_OPACITY)
                        .reads_as_disabled()
                        .into_any_element(),
                }
            }
            ContextMenuItem::Submenu {
                label,
                items,
                is_disabled,
            } => SubmenuRow {
                row: item_row(index).when(has_marks, |row| row.child(mark_square(None))),
                index,
                label,
                items,
                is_disabled,
                look,
                menu: state.clone(),
            }
            .into_any_element(),
        })
        .collect()
}

/// AppKit's at its own menu font, taller once the lines need it.
fn subtitled_item_height(font_size: f32) -> f32 {
    let lines = text_line_height(font_size) + text_line_height(font_size - SMALL_SIZE_BELOW_ITEMS);
    (lines + SUBTITLED_ITEM_CLEARANCE).max(ITEM_HEIGHT + SUBTITLE_HEIGHT)
}

fn label_over_subtitle(label: SharedString, subtitle: SharedString, font_size: f32) -> Div {
    div().sized_text(font_size).child(label).child(
        div()
            .debug_selector(|| "context-menu-subtitle".to_owned())
            .sized_text(font_size - SMALL_SIZE_BELOW_ITEMS)
            .opacity(SUBTITLE_TEXT_OPACITY)
            .child(subtitle),
    )
}

fn spoken_item(action: &MenuAction) -> String {
    let parts = [
        Some(&action.label),
        action.subtitle.as_ref(),
        action.keys.as_ref(),
    ];
    let parts = parts.into_iter().flatten();
    parts
        .map(SharedString::as_ref)
        .collect::<Vec<_>>()
        .join(", ")
}

fn item_row(
    name: &'static str,
    index: usize,
    colors: ContextMenuColors,
    font_size: f32,
) -> Stateful<Div> {
    div()
        .id((name, index))
        .debug_selector(move || format!("{name} {index}"))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(MARK_GAP))
        .h(px(ITEM_HEIGHT))
        .px(px(ITEM_SIDE_INSET))
        .rounded(px(ITEM_CORNER_RADIUS))
        .text_size(px(font_size))
        .text_color(colors.text)
}

fn mark_square(mark: Option<AnyElement>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(MARK_SIDE))
        .children(mark)
}

#[cfg(test)]
mod drawn_menu_tests;
#[cfg(test)]
mod press_tests;
#[cfg(test)]
mod submenu_tests;

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, hsla, point};

    use super::*;

    fn menu_colors() -> ContextMenuColors {
        ContextMenuColors {
            background: hsla(0., 0., 0., 1.),
            border: hsla(0., 0., 0.5, 1.),
            text: hsla(0., 0., 1., 1.),
            highlight: hsla(0.6, 0.5, 0.5, 1.),
        }
    }

    struct TwoRows {
        menu: Option<usize>,
    }

    impl Render for TwoRows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = menu_colors();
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

    const ROW: &str = "context-menu-item 1";
    const INNER: &str = "submenu-item 0";

    struct WithSubmenu {
        left: f32,
        is_open: bool,
        picked: usize,
    }

    impl Render for WithSubmenu {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = menu_colors();
            let pick = cx.listener(|view: &mut WithSubmenu, _: &ClickEvent, _, _| view.picked += 1);
            let close: MenuClose = {
                let view = cx.entity();
                Rc::new(move |_, cx| {
                    view.update(cx, |view, cx| {
                        view.is_open = false;
                        cx.notify();
                    });
                })
            };
            let items = vec![
                ContextMenuItem::new("First", |_, _, _| {}),
                ContextMenuItem::submenu("More", vec![ContextMenuItem::new("Inner", pick)]),
            ];
            let items = items
                .into_iter()
                .map(|item| item.closing(close.clone()))
                .collect();
            let menu = self.is_open.then(|| {
                context_menu(
                    MenuPlacement::At(point(px(self.left), px(40.0))),
                    items,
                    colors,
                    13.0,
                    move |window, cx| close(window, cx),
                )
            });
            div().size_full().children(menu)
        }
    }

    fn with_submenu(
        left: f32,
        test: impl FnOnce(gpui::Entity<WithSubmenu>, &mut gpui::VisualTestContext),
    ) {
        let mut cx = TestAppContext::single();
        let (view, cx) = cx.add_window_view(|_, _| WithSubmenu {
            left,
            is_open: true,
            picked: 0,
        });
        cx.run_until_parked();
        test(view, cx);
    }

    pub(super) fn point_at(selector: &'static str, cx: &mut gpui::VisualTestContext) {
        let place = cx.debug_bounds(selector).unwrap().center();
        cx.simulate_mouse_move(place, None, Modifiers::none());
        cx.run_until_parked();
    }

    #[test]
    fn a_submenu_opens_beside_its_row_and_closes_once_the_pointer_has_left_both() {
        with_submenu(100.0, |_, cx| {
            assert_eq!(cx.debug_bounds(INNER), None);

            point_at(ROW, cx);
            let (row, inner) = (
                cx.debug_bounds(ROW).unwrap(),
                cx.debug_bounds(INNER).unwrap(),
            );
            assert!(inner.left() > row.right(), "{inner:?} {row:?}");
            assert_eq!(inner.top(), row.top() + px(1.0));

            point_at("context-menu-item 0", cx);
            point_at(INNER, cx);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            assert!(cx.debug_bounds(INNER).is_some());

            point_at("context-menu-item 0", cx);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds(INNER), None);
            assert!(cx.debug_bounds(ROW).is_some());
        });
    }

    #[test]
    fn a_press_in_a_submenu_keeps_the_menu_up_for_its_click_which_then_closes_it() {
        with_submenu(100.0, |view, cx| {
            point_at(ROW, cx);
            let inner = cx.debug_bounds(INNER).unwrap().center();

            cx.simulate_mouse_down(inner, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
            assert!(view.read_with(cx, |view, _| view.is_open));
            cx.simulate_mouse_up(inner, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();

            let after = view.read_with(cx, |view, _| (view.is_open, view.picked));
            assert_eq!(after, (false, 1));
            assert_eq!(cx.debug_bounds(INNER), None);
        });
    }

    #[test]
    fn a_submenu_with_no_room_on_the_right_opens_on_the_left_of_its_row() {
        let mut cx = TestAppContext::single();
        let width = {
            let (_, cx) = cx.add_window_view(|_, _| TwoRows { menu: None });
            cx.update(|window, _| f32::from(window.viewport_size().width))
        };
        with_submenu(width - 120.0, |_, cx| {
            point_at(ROW, cx);

            let (row, inner) = (
                cx.debug_bounds(ROW).unwrap(),
                cx.debug_bounds(INNER).unwrap(),
            );
            assert!(inner.right() < row.left(), "{inner:?} {row:?}");
        });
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
