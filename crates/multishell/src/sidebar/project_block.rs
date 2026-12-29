//! A project's row with the rows under it, as one block to drop another project on.
use gpui::{
    AnyElement, App, ClickEvent, Context, DragMoveEvent, IntoElement, MouseButton, MouseDownEvent,
    Role, Window, div, prelude::*, px,
};
use multishell_core::shared::layout::ProjectPlacement;
use multishell_ui::components::ClickHandler;
use multishell_ui::components::row_insertion::insertion_line;
use multishell_ui::metrics::{Metrics, SIDEBAR_ROW_SPACING};
use multishell_ui::picker_glyphs::picker_glyph;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::listing::ListingEntry;
use super::project_drag::{DraggedProject, DraggedProjectPreview};
use super::project_row::{
    HostLabel, ProjectRowPicture, ToggleFacts, collapsed_state, host_label, project_row,
    project_row_look, project_row_slot, toggle_area,
};
use super::{MenuRow, Sidebar, SidebarEvent};
use crate::dialogs::alert_words::host_unreachable;
use crate::dialogs::alerts::show_alert;
use crate::hosts::{HostState, Hosts};
use crate::projects;
use crate::shared_settings::row_settings_in_force;
use crate::spoken::{self, SpokenProject};
use crate::workspace_state::saved_workspace;

impl Sidebar {
    /// A drop over the project's row or any row under it lands by the block's
    /// halves; only the project's own row starts a drag or opens its menu.
    pub(super) fn project_block(
        &self,
        index: usize,
        entry: &ListingEntry<'_>,
        rows: Vec<AnyElement>,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Sidebar>,
    ) -> impl IntoElement + use<> {
        let is_dragging = cx.has_active_drag();
        let (project, is_expanded) = (entry.project, entry.is_expanded);
        let id = project.id().clone();
        let host_state = project
            .host
            .as_deref()
            .and_then(|host| Hosts::state_of(host, cx));
        let is_reachable = project.host.is_none() || host_state == Some(HostState::Connected);
        let is_unavailable = projects::is_unavailable(&id, cx);
        let look = project_row_look(is_unavailable, is_reachable);
        let host = project.host.clone().map(|host| HostLabel {
            text: host_label(&host, host_state.as_ref()),
            on_click: match &host_state {
                Some(HostState::Unreachable(reason)) => {
                    let reason = reason.clone();
                    Some(
                        Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            let words = host_unreachable(&host, reason.clone());
                            drop(show_alert(&words, window, cx));
                        }) as ClickHandler,
                    )
                }
                _ => None,
            },
        });
        let workspace = saved_workspace(cx).into_iter();
        let state = self.most_urgent_state(workspace.flat_map(|it| it.worktrees_of(&id)));
        let shown_state = collapsed_state(is_expanded, state);
        let is_fetching = projects::is_fetching(&id, cx);
        let spoken = spoken::project(SpokenProject {
            name: &project.name(),
            is_expanded,
            is_unavailable,
            is_fetching,
            state: shown_state,
            worktree_count: entry.worktrees.len(),
        });
        let settings = row_settings_in_force(project, cx);
        let facts = ToggleFacts {
            is_expanded,
            folder: project.id().display().to_string(),
            glyph: picker_glyph(settings.icon_glyph),
            tint: settings.icon_tint,
            slot: project_row_slot(is_fetching, shown_state),
        };
        let picture = {
            let (name, facts) = (project.name(), facts.clone());
            let host = host.as_ref().map(|host| host.text.clone());
            let width = self.row_width();
            move || ProjectRowPicture {
                name: name.clone(),
                host: host.clone(),
                look,
                facts: facts.clone(),
                width,
            }
        };
        let toggle = {
            let id = id.clone();
            toggle_area(
                ("toggle-project", index),
                project.name(),
                host,
                look,
                facts,
                theme,
                metrics,
            )
            .role(Role::Button)
            .aria_label(spoken)
            .aria_expanded(is_expanded)
            .on_click(cx.listener(move |sidebar, _, _, cx| {
                sidebar.toggle_expansion(&id, is_expanded, cx);
            }))
        };
        let new_worktree_for = id.clone();
        let new_worktree = cx.listener(move |_, _, _, cx| {
            cx.emit(SidebarEvent::NewWorktree(new_worktree_for.clone()));
        });
        let selector = format!("project-row {}", id.display());
        let menu_id = id.clone();
        let sidebar = cx.weak_entity();
        let row = project_row(
            toggle,
            ("new-worktree", index),
            new_worktree,
            theme,
            metrics,
        )
        .id(("project-row", index))
        .debug_selector(move || selector)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |sidebar, event: &MouseDownEvent, _, cx| {
                sidebar.open_menu(MenuRow::Project(menu_id.clone()), event, cx);
            }),
        )
        .on_drag(DraggedProject(id.clone()), move |_, _, _, cx| {
            let preview = cx.new(|_| DraggedProjectPreview(picture()));
            let _gone = sidebar.update(cx, |sidebar, _| {
                sidebar.drag_preview = preview.downgrade();
            });
            preview
        });
        let insertion = self
            .insertion
            .as_ref()
            .and_then(|insertion| insertion.placement_on(&id, is_dragging));
        let line_color = theme.interface_color(
            InterfaceColorKey::Selection,
            InterfaceSection::ProjectsPanel,
        );
        let (move_id, drop_id) = (id.clone(), id);
        div()
            .id(("project-block", index))
            .relative()
            .flex()
            .flex_col()
            .gap(px(SIDEBAR_ROW_SPACING))
            .child(row)
            .children(rows)
            .when_some(insertion, |block, placement| {
                block.child(insertion_line(
                    placement == ProjectPlacement::Below,
                    line_color,
                ))
            })
            .on_drag_move(cx.listener(
                move |sidebar, event: &DragMoveEvent<DraggedProject>, _, cx| {
                    sidebar.track_drag(&move_id, event, cx);
                },
            ))
            .on_drop(
                cx.listener(move |sidebar, dragged: &DraggedProject, _, cx| {
                    sidebar.drop_project(&dragged.0, &drop_id, cx);
                }),
            )
    }
}
