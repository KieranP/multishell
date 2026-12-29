//! A menu's item that opens more items beside it, as AppKit's submenu does.

use crate::components::icon_glyph::icon_glyph;
use gpui::{
    Anchor, App, Div, Entity, Role, SharedString, Stateful, Window, anchored, deferred, div, point,
    prelude::*, px,
};

use super::menu_state::MenuState;
use super::{
    ContextMenuItem, DISABLED_TEXT_OPACITY, KEYS_GAP, MENU_PADDING, MenuButton, MenuLook,
    menu_card, menu_rows, tallest_in,
};
use crate::components::screen_reader::DisabledControl;
use crate::icons::Icon;
use crate::metrics::FLOATING_WINDOW_MARGIN;

const CHEVRON_SHARE_OF_TEXT: f32 = 0.7;

#[derive(IntoElement)]
pub(super) struct SubmenuRow {
    pub(super) row: Stateful<Div>,
    pub(super) index: usize,
    pub(super) label: SharedString,
    pub(super) items: Vec<ContextMenuItem>,
    pub(super) is_disabled: bool,
    pub(super) look: MenuLook,
    pub(super) menu: Entity<MenuState>,
}

impl RenderOnce for SubmenuRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let SubmenuRow {
            row,
            index,
            label,
            items,
            is_disabled,
            look,
            menu,
        } = self;
        let chevron = icon_glyph(
            Icon::ChevronRight,
            look.font_size * CHEVRON_SHARE_OF_TEXT,
            look.colors.text,
        );
        let row = row
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .child(label)
            .child(div().ml_auto().pl(px(KEYS_GAP)).child(chevron));
        if is_disabled {
            return row.opacity(DISABLED_TEXT_OPACITY).reads_as_disabled();
        }
        let open = {
            let state = menu.read(cx);
            let open = state.submenu.as_ref().filter(|open| open.row == index);
            open.map(|open| (open.highlighted, open.drawn.clone()))
                .zip(state.submenu_row_bounds())
        };
        let is_open = open.is_some();
        let panel = open.map(|((highlighted, drawn), beside)| {
            let rows = menu_rows("submenu-item", items, highlighted, look, &menu);
            let card =
                menu_card("submenu", rows, &drawn, look.colors, &menu).max_h(tallest_in(window));
            // Its first row level with this one, its edge on the menu's.
            let offset = point(px(MENU_PADDING), px(-MENU_PADDING));
            deferred(
                anchored()
                    .attach(beside, Anchor::TopRight)
                    .offset(offset)
                    .snap_to_window_with_margin(px(FLOATING_WINDOW_MARGIN))
                    .child(card),
            )
            .with_priority(1)
        });
        row.aria_expanded(is_open)
            .when(is_open, |row| row.bg(look.colors.highlight))
            .on_menu_press(move |_, _, cx| {
                menu.update(cx, |menu, cx| menu.open_submenu(index, cx));
            })
            .children(panel)
    }
}
