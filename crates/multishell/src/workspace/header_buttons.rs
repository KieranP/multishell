//! What the detail header ends in: the selected worktree's actions and its
//! menu, and the Files panel's toggle where the panel is shut.

use std::rc::Rc;

use gpui::{AnyElement, Context, Role, div, prelude::*, px};
use multishell_core::model::worktree::WorktreeId;

use super::Workspace;
use super::worktree_header::ITEM_GAP;
use crate::appearance::Appearance;
use crate::components::context_menu::{
    ContextMenuColors, MenuButton, MenuClose, MenuPlacement, context_menu, dismissing,
};
use crate::components::glyph_button::{GlyphButtonColors, glyph_button};
use crate::components::tooltip::WithTooltip;
use crate::files_panel::files_panel_toggle;
use crate::icons::Icon;
use crate::metrics::{HEADER_GLYPH_BUTTON_SIDE, PANEL_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

pub(super) const WORKTREE_MENU_BUTTON: &str = "worktree-actions";

/// The buttons' width with the header's end after them.
pub(super) fn header_buttons_width(shows_toggle: bool) -> f32 {
    let toggle = if shows_toggle {
        ITEM_GAP + HEADER_GLYPH_BUTTON_SIDE
    } else {
        0.0
    };
    let play_and_menu = HEADER_GLYPH_BUTTON_SIDE * 2.0 + ITEM_GAP;
    play_and_menu + toggle + PANEL_SIDE_INSET
}

impl Workspace {
    pub(super) fn header_buttons(
        &self,
        worktree: &WorktreeId,
        shows_toggle: bool,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        let theme = cx.global::<Appearance>().theme;
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ITEM_GAP))
            .pr(px(PANEL_SIDE_INSET))
            .child(self.play_button(worktree, cx))
            .child(self.worktree_menu_button(worktree, cx))
            .when(shows_toggle, |buttons| {
                buttons.child(files_panel_toggle(false, theme))
            })
            .into_any_element()
    }

    fn worktree_menu_button(
        &self,
        worktree: &WorktreeId,
        cx: &Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let color = |key| {
            appearance
                .theme
                .interface_color(key, InterfaceSection::Header)
        };
        let is_open = self.header_menu.as_ref() == Some(worktree);
        let fill = color(InterfaceColorKey::Fill);
        let label = t!("action-worktree-actions");
        let pressed = worktree.clone();
        let button = glyph_button(
            WORKTREE_MENU_BUTTON,
            Icon::EllipsisCircle,
            GlyphButtonColors {
                glyph: color(InterfaceColorKey::TextSecondary),
                hovered_glyph: color(InterfaceColorKey::Text),
                hover_fill: fill,
            },
        )
        .when(is_open, |button| button.bg(fill))
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_expanded(is_open)
        .when(!is_open, |button| button.with_tooltip(label))
        .on_menu_press(cx.listener(move |workspace, _: &(), _, cx| {
            workspace.header_menu = match workspace.header_menu {
                Some(_) => None,
                None => Some(pressed.clone()),
            };
            cx.notify();
        }));
        let menu = self.header_menu.as_ref().and_then(|worktree| {
            let close: MenuClose = Rc::new(dismissing(
                worktree.clone(),
                |workspace: &mut Workspace| &mut workspace.header_menu,
                cx,
            ));
            let items = self
                .sidebar
                .read(cx)
                .worktree_menu_items(&self.sidebar, worktree, cx)?
                .into_iter()
                .map(|item| item.closing(close.clone()))
                .collect();
            Some(div().absolute().top_full().left_0().child(context_menu(
                MenuPlacement::InPlace,
                items,
                ContextMenuColors::of(appearance.theme),
                appearance.metrics.body_size(),
                move |window, cx| close(window, cx),
            )))
        });
        div().relative().child(button).children(menu)
    }
}
