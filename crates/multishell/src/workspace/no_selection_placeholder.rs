//! The detail area with no worktree selected: where to click, or, with no
//! project yet, a button that adds one.

use gpui::{Context, IntoElement, div, prelude::*, px, svg};

use super::Workspace;
use crate::appearance::Appearance;
use crate::components::block_button::{BUTTON_TEXT_SIZE, block_button};
use crate::components::placeholder::{placeholder, placeholder_button_colors};
use crate::icons::Icon;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(super) fn render(cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    let theme = cx.global::<Appearance>().theme;
    let has_projects = saved_workspace(cx).is_some_and(|saved| !saved.projects.is_empty());
    if has_projects {
        return placeholder(
            Icon::Branch,
            1.0,
            t!("empty-select-worktree"),
            t!("empty-select-worktree-detail"),
            None,
            theme,
        );
    }
    let colors = placeholder_button_colors(theme);
    let plus = svg()
        .path(Icon::Plus.path())
        .size(px(BUTTON_TEXT_SIZE))
        .text_color(colors.text)
        .into_any_element();
    let new_project = block_button(
        "placeholder-new-project",
        t!("menu-new-project"),
        Some(plus),
        colors,
    )
    .on_click(cx.listener(|workspace, _, window, cx| {
        workspace
            .sidebar
            .update(cx, |sidebar, cx| sidebar.new_project(window, cx));
    }));
    placeholder(
        Icon::Branch,
        1.0,
        t!("empty-add-project"),
        t!("empty-add-project-detail"),
        Some(div().child(new_project)),
        theme,
    )
}
