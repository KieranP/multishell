//! The detail area with no worktree selected: where to click, or, with no
//! project yet, a button that adds one.

use gpui::{Context, IntoElement, Window, prelude::*, px};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::placeholder::{placeholder, placeholder_symbol};
use multishell_ui::components::system_button::{
    SystemButtonSize, SystemButtonStyle, system_button,
};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::PLACEHOLDER_FOOTER_GAP;

use super::Workspace;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(super) fn render(window: &Window, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    let theme = cx.global::<Appearance>().theme;
    let has_projects = saved_workspace(cx).is_some_and(|saved| !saved.projects.is_empty());
    let symbol = placeholder_symbol(Icon::Branch, theme);
    if has_projects {
        return placeholder(
            symbol,
            t!("empty-select-worktree"),
            t!("empty-select-worktree-detail"),
            theme,
        );
    }
    let new_project = system_button(
        "placeholder-new-project",
        t!("menu-new-project"),
        Some(Icon::Plus),
        SystemButtonSize::Regular,
        SystemButtonStyle::Prominent,
        theme,
        window,
    )
    .mt(px(PLACEHOLDER_FOOTER_GAP))
    .on_click(cx.listener(|workspace, _, window, cx| {
        workspace
            .sidebar
            .update(cx, |sidebar, cx| sidebar.new_project(window, cx));
    }));
    placeholder(
        symbol,
        t!("empty-add-project"),
        t!("empty-add-project-detail"),
        theme,
    )
    .child(new_project)
}
