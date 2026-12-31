//! What a menu holds: each item, its label and marks, and what choosing it does.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Context, Hsla, SharedString, Window, div, prelude::*};

use super::menu_state::{Choose, MenuRow, RowAct};
use crate::components::icon_glyph::icon_glyph;
use crate::icons::Icon;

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
    pub(super) label: SharedString,
    pub(super) mark: Option<AnyElement>,
    /// `None` for an item of a menu that chooses nothing.
    pub(super) is_checked: Option<bool>,
    /// Drawn between the mark and the label, as an AppKit item's image.
    pub(super) icon: Option<AnyElement>,
    /// Small and dimmed under the label.
    pub(super) subtitle: Option<SharedString>,
    /// At the row's end, as a menu bar draws an item's keys.
    pub(super) keys: Option<SharedString>,
    /// `None` draws the item dimmed and leaves it inert.
    pub(super) on_click: Option<Choose>,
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

    pub(super) fn state_row(&self) -> MenuRow {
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

    pub fn is_checked_for_test(&self) -> Option<bool> {
        match self {
            ContextMenuItem::Action(action) => action.is_checked,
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

fn check_mark(is_checked: bool, size: f32, color: Hsla) -> AnyElement {
    if !is_checked {
        return div().into_any_element();
    }
    icon_glyph(Icon::Checkmark, size, color).into_any_element()
}

pub(super) fn spoken_item(action: &MenuAction) -> String {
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
