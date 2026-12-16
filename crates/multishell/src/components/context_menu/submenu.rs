//! A menu's item that opens more items beside it, as AppKit's submenu does.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, App, Bounds, Context, Div, Pixels, Point, Role, SharedString, Stateful, Task, Window,
    anchored, canvas, deferred, div, point, prelude::*, px, svg,
};

use super::{
    ContextMenuColors, ContextMenuItem, DISABLED_TEXT_OPACITY, KEYS_GAP, MENU_PADDING, MenuButton,
    WINDOW_MARGIN, menu_card, menu_rows,
};
use crate::icons::Icon;

/// For the pointer to cross to the panel by way of another row.
const CLOSES_AFTER: Duration = Duration::from_millis(250);
const CHEVRON_SHARE_OF_TEXT: f32 = 0.7;

/// Where something was drawn last frame, shared by the closures that ask.
#[derive(Clone, Default)]
pub(super) struct PanelBounds(Rc<Cell<Option<Bounds<Pixels>>>>);

impl PanelBounds {
    pub(super) fn holds(&self, position: Point<Pixels>) -> bool {
        self.0.get().is_some_and(|it| it.contains(&position))
    }

    /// Fills the element it is put in, which must be positioned.
    fn measured(&self) -> impl IntoElement {
        let bounds = self.0.clone();
        canvas(move |drawn, _, _| bounds.set(Some(drawn)), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }
}

#[derive(Default)]
struct SubmenuState {
    is_open: bool,
    is_pointer_on_row: bool,
    is_pointer_on_panel: bool,
    row: PanelBounds,
    _closing: Option<Task<()>>,
}

impl SubmenuState {
    fn open(&mut self, cx: &mut Context<SubmenuState>) {
        self.is_open = true;
        self._closing = None;
        cx.notify();
    }

    fn pointer_on_row(&mut self, is_on_row: bool, cx: &mut Context<SubmenuState>) {
        self.is_pointer_on_row = is_on_row;
        if is_on_row {
            self.open(cx);
        }
        self.close_unless_pointed_at(cx);
    }

    fn pointer_on_panel(&mut self, is_on_panel: bool, cx: &mut Context<SubmenuState>) {
        self.is_pointer_on_panel = is_on_panel;
        self.close_unless_pointed_at(cx);
    }

    fn close_unless_pointed_at(&mut self, cx: &mut Context<SubmenuState>) {
        if self.is_pointer_on_row || self.is_pointer_on_panel {
            self._closing = None;
            return;
        }
        self._closing = Some(cx.spawn(async move |state, cx| {
            cx.background_executor().timer(CLOSES_AFTER).await;
            let _menu_gone = state.update(cx, |state, cx| {
                state.is_open = false;
                cx.notify();
            });
        }));
    }
}

#[derive(IntoElement)]
pub(super) struct SubmenuRow {
    pub(super) row: Stateful<Div>,
    pub(super) label: SharedString,
    pub(super) items: Vec<ContextMenuItem>,
    pub(super) is_disabled: bool,
    pub(super) colors: ContextMenuColors,
    pub(super) font_size: f32,
    /// Told of the panel, so that the menu stays up for a press there.
    pub(super) open_panel: PanelBounds,
}

impl RenderOnce for SubmenuRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let SubmenuRow {
            row,
            label,
            items,
            is_disabled,
            colors,
            font_size,
            open_panel,
        } = self;
        let state = window.use_keyed_state(label.clone(), cx, |_, _| SubmenuState::default());
        let chevron = svg()
            .path(Icon::ChevronRight.path())
            .size(px(font_size * CHEVRON_SHARE_OF_TEXT))
            .text_color(colors.text);
        let row = row
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .child(label)
            .child(div().ml_auto().pl(px(KEYS_GAP)).child(chevron));
        if is_disabled {
            return row
                .opacity(DISABLED_TEXT_OPACITY)
                .a11y_synthetic_children(|row| row.parent_node().set_disabled());
        }
        let (is_open, measured_row) = {
            let state = state.read(cx);
            (state.is_open, state.row.clone())
        };
        let panel = measured_row.0.get().filter(|_| is_open).map(|beside| {
            let rows = menu_rows("submenu-item", items, colors, font_size, &open_panel);
            let hovered = state.clone();
            let card = menu_card("submenu", rows, colors)
                .child(open_panel.measured())
                .on_hover(move |is_hovered, _, cx| {
                    hovered.update(cx, |state, cx| state.pointer_on_panel(*is_hovered, cx));
                });
            // Its first row level with this one, its edge on the menu's.
            let offset = point(px(MENU_PADDING), px(-MENU_PADDING));
            deferred(
                anchored()
                    .attach(beside, Anchor::TopRight)
                    .offset(offset)
                    .snap_to_window_with_margin(px(WINDOW_MARGIN))
                    .child(card),
            )
            .with_priority(1)
        });
        let pressed = state.clone();
        row.relative()
            .aria_expanded(is_open)
            .when(is_open, |row| row.bg(colors.highlight))
            .on_hover(move |is_hovered, _, cx| {
                state.update(cx, |state, cx| state.pointer_on_row(*is_hovered, cx));
            })
            .on_menu_press(move |_, _, cx| pressed.update(cx, SubmenuState::open))
            .child(measured_row.measured())
            .children(panel)
    }
}
