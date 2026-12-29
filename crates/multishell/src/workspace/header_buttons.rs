//! What the detail header ends in: the selected worktree's actions and its
//! menu, and the Files panel's toggle where the panel is shut.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Div, Window, div, prelude::*, px};
use multishell_core::model::worktree::WorktreeId;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuClose, MenuPlacement, context_menu, dismissing,
};
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_menu_button};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{HEADER_GLYPH_BUTTON_SIDE, PANEL_SIDE_INSET};
use multishell_ui::theme::InterfaceSection;

use super::Workspace;
use super::worktree_header::HeaderContent;
use super::worktree_header::ITEM_GAP;
use crate::files_panel::files_panel_toggle;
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
        content: &HeaderContent,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        let theme = cx.global::<Appearance>().theme;
        let worktree = &content.worktree;
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ITEM_GAP))
            .pr(px(PANEL_SIDE_INSET))
            .child(self.play_button(worktree, content.is_action_running, cx))
            .child(self.worktree_menu_button(worktree, cx))
            .when(content.shows_toggle, |buttons| {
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
        let button = glyph_menu_button(
            WORKTREE_MENU_BUTTON,
            Icon::EllipsisCircle,
            t!("action-worktree-actions"),
            self.header_menu.as_ref() == Some(worktree),
            GlyphButtonColors::of(appearance.theme, InterfaceSection::Header),
            toggling(worktree, |workspace| &mut workspace.header_menu, cx),
        );
        let menu = self.header_menu.as_ref().and_then(|worktree| {
            let items = self
                .sidebar
                .read(cx)
                .worktree_menu_items(&self.sidebar, worktree, cx)?;
            let close = dismissing(
                worktree.clone(),
                |workspace: &mut Workspace| &mut workspace.header_menu,
                cx,
            );
            Some(header_menu(items, close, appearance))
        });
        div().relative().child(button).children(menu)
    }
}

/// Opens the menu that `menu_of` holds for `worktree`, or closes the one open.
pub(super) fn toggling(
    worktree: &WorktreeId,
    menu_of: fn(&mut Workspace) -> &mut Option<WorktreeId>,
    cx: &Context<Workspace>,
) -> impl Fn(&(), &mut Window, &mut App) + 'static {
    let pressed = worktree.clone();
    cx.listener(move |workspace, _: &(), _, cx| {
        let menu = menu_of(workspace);
        *menu = match menu {
            Some(_) => None,
            None => Some(pressed.clone()),
        };
        cx.notify();
    })
}

/// The menu of one of the header's buttons, right under it; any item chosen closes it.
pub(super) fn header_menu(
    items: Vec<ContextMenuItem>,
    close: impl Fn(&mut Window, &mut App) + 'static,
    appearance: &Appearance,
) -> Div {
    let close: MenuClose = Rc::new(close);
    let items = items
        .into_iter()
        .map(|item| item.closing(close.clone()))
        .collect();
    div().absolute().top_full().left_0().child(context_menu(
        MenuPlacement::InPlace,
        items,
        ContextMenuColors::of(appearance.theme),
        appearance.metrics.body_size(),
        move |window, cx| close(window, cx),
    ))
}
