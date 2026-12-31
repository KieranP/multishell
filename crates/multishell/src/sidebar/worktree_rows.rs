//! The rows under a project: its worktrees', the selected one's panes' and the Hidden section's.
use gpui::{
    AnyElement, App, Context, IntoElement, MouseButton, MouseDownEvent, SharedString, Window,
    prelude::*,
};
use multishell_core::model::project::Project;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::SessionState;
use multishell_ui::components::screen_reader::undrawn_button;
use multishell_ui::metrics::Metrics;
use multishell_ui::text_width::TextWidth;
use multishell_ui::theme::Theme;

use super::hidden_section_row::hidden_section_row;
use super::listing::ListingEntry;
use super::pane_row::pane_row;
use super::worktree_row::{drop_target_mark, worktree_row};
use super::worktree_row_look::{RowMeasure, WorktreeRowFacts, row_look};
use super::worktree_row_width::badge_room;
use super::{MenuRow, Sidebar, SidebarEvent};
use crate::services::{self, ServiceMarks};
use crate::shared_settings::turned_to_selected_worktree;
use crate::tabs::DraggedTab;
use crate::words::t;
use crate::workspace::uncovered_selected_worktree;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{self};

#[derive(Clone, Copy)]
pub(super) enum RowPart {
    Shown,
    Hidden,
}

impl Sidebar {
    pub(super) fn most_urgent_state<'a>(
        &self,
        worktrees: impl IntoIterator<Item = &'a Worktree>,
    ) -> Option<SessionState> {
        let state_of = |worktree: &Worktree| self.worktree_tabs.get(worktree.id())?.state;
        SessionState::most_urgent(worktrees.into_iter().filter_map(state_of))
    }

    /// The Hidden row under a project's other worktrees.
    pub(super) fn hidden_section(
        &self,
        index: usize,
        entry: &ListingEntry<'_>,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Sidebar>,
    ) -> AnyElement {
        let state = self.most_urgent_state(entry.hidden.iter().copied());
        let project = entry.project.id().clone();
        let selector = format!("hidden-section {}", project.display());
        hidden_section_row(
            ("hidden-section", index),
            entry.is_hidden_section_expanded,
            entry.hidden.len(),
            state,
            theme,
            metrics,
        )
        .debug_selector(move || selector)
        .on_click(cx.listener(move |sidebar, _, _, cx| {
            sidebar.listing.toggle_hidden_section(&project);
            sidebar.listing_changed(cx);
        }))
        .into_any_element()
    }

    pub(super) fn in_drawn_order<'a>(
        &self,
        workspace: &SavedWorkspace,
        project: &Project,
        listed: &[&'a Worktree],
        cx: &App,
    ) -> Vec<&'a Worktree> {
        let active = worktrees::active_worktrees(&self.worktree_tabs);
        worktrees::in_drawn_order(workspace, project, listed, &active, cx)
    }

    /// The entry's shown or hidden worktrees in sort order, the selected one's
    /// tabs under its row.
    pub(super) fn worktree_rows(
        &self,
        entry: &ListingEntry<'_>,
        part: RowPart,
        theme: &Theme,
        metrics: Metrics,
        width_of: TextWidth,
        cx: &Context<Sidebar>,
    ) -> Vec<AnyElement> {
        let Some(workspace) = saved_workspace(cx) else {
            return Vec::new();
        };
        let project = entry.project;
        let listed = match part {
            RowPart::Shown => &entry.worktrees,
            RowPart::Hidden => &entry.hidden,
        };
        let row_width = self.row_width();
        let measure = RowMeasure {
            row_width,
            badge_room: badge_room(row_width, metrics, width_of),
            metrics,
            width_of,
        };
        let lit = uncovered_selected_worktree(cx);
        let mut rows = Vec::new();
        for worktree in self.in_drawn_order(workspace, project, listed, cx) {
            let is_selected = lit == Some(worktree.id());
            rows.push(self.row_of_worktree(worktree, measure, theme, cx));
            if is_selected {
                rows.extend(self.selected_rows.iter().enumerate().map(|(index, row)| {
                    let pane = row.pane;
                    pane_row(
                        ("pane-row", index),
                        row,
                        row_width,
                        theme,
                        metrics,
                        width_of,
                        cx,
                    )
                    .debug_selector(move || format!("pane-row {index}"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SidebarEvent::ShowPane(pane));
                    }))
                    .into_any_element()
                }));
            }
        }
        rows
    }

    fn row_of_worktree(
        &self,
        worktree: &Worktree,
        measure: RowMeasure<'_>,
        theme: &Theme,
        cx: &Context<Sidebar>,
    ) -> AnyElement {
        let metrics = measure.metrics;
        let mark_drop_target = drop_target_mark(theme, metrics);
        let id = worktree.id().clone();
        let name_field = self
            .rename
            .as_ref()
            .filter(|rename| rename.worktree == id)
            .map(|rename| rename.field.clone());
        let is_being_renamed = name_field.is_some();
        let facts = WorktreeRowFacts {
            name_field,
            service_words: services::words_of(worktree, cx),
            ..self.row_facts(worktree, cx)
        };
        let services = facts.services;
        let look = row_look(facts, measure);
        let (select, menu_row, cleared) = (id.clone(), worktree.row_id(), id.clone());
        let (modified, asked_modified, renamed) = (id.clone(), id.clone(), id.clone());
        let rename_button = undrawn_button(
            "rename",
            t!("action-rename-spoken"),
            cx.listener(move |sidebar, _: &(), window, cx| {
                sidebar.begin_renaming(&renamed, window, cx);
            }),
        );
        let modified_files_button = undrawn_button(
            "show-modified-files",
            t!("action-show-modified-files"),
            cx.listener(move |sidebar, _: &(), _, cx| {
                sidebar.show_modified_files_of(&asked_modified, cx);
            }),
        );
        let show_page = {
            let (sidebar, id) = (cx.entity(), id.clone());
            move |page, _: &mut Window, cx: &mut App| {
                sidebar.update(cx, |sidebar, cx| sidebar.show_page_of(&id, page, cx));
            }
        };
        let page_buttons = spoken_pages(services).map(|(button, label, page)| {
            let show_page = show_page.clone();
            undrawn_button(button, label, move |_, window, cx| {
                show_page(page, window, cx);
            })
        });
        let selector = format!("worktree-row {}", id.display());
        worktree_row(
            SharedString::from(format!("worktree-{}", id.display())),
            look,
            move |cx| {
                worktrees::clear_auto_rename_failure(&cleared, cx);
                cx.refresh_windows();
            },
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.show_modified_files_of(&modified, cx);
            }),
            show_page.clone(),
            theme,
            metrics,
        )
        .when(!is_being_renamed, |row| row.child(rename_button))
        .child(modified_files_button)
        .children(page_buttons)
        .debug_selector(move || selector)
        .on_click(cx.listener(move |sidebar, _, _, cx| {
            sidebar.show_worktree_row(&select, cx);
        }))
        // `can_drop` ends a refused drag with no redraw, and the tab area
        // puts the tab back on one.
        .drag_over({
            let id = id.clone();
            move |row, dragged: &DraggedTab, _, cx| {
                if takes_dragged_tab(dragged, &id, cx) {
                    mark_drop_target(row)
                } else {
                    row
                }
            }
        })
        .on_drop(move |dragged: &DraggedTab, _, cx| {
            let DraggedTab(tab) = *dragged;
            if takes_dragged_tab(dragged, &id, cx) && worktrees::require_folder(&id, cx) {
                change(cx, |store| store.move_tab_to_worktree(tab, &id));
                turned_to_selected_worktree(cx);
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |sidebar, event: &MouseDownEvent, _, cx| {
                sidebar.open_menu(MenuRow::Worktree(menu_row.clone()), event, cx);
            }),
        )
        .into_any_element()
    }
}

/// The pages a reader is offered from a row: one for each glyph it may draw,
/// though a crowded row draws neither.
fn spoken_pages(
    marks: ServiceMarks,
) -> impl Iterator<Item = (&'static str, String, FilesPanelMode)> {
    let pull_request = marks.pull_request.map(|_| {
        (
            "show-pull-request",
            t!("action-show-pull-request"),
            FilesPanelMode::PullRequest,
        )
    });
    let ci_runs = marks.ci_run.map(|_| {
        (
            "show-ci-runs",
            t!("action-show-ci-runs"),
            FilesPanelMode::CiRuns,
        )
    });
    pull_request.into_iter().chain(ci_runs)
}

fn takes_dragged_tab(dragged: &DraggedTab, worktree: &WorktreeId, cx: &App) -> bool {
    let DraggedTab(tab) = *dragged;
    saved_workspace(cx).is_some_and(|workspace| {
        crate::tabs::worktree_takes_dragged_tab(workspace, tab, worktree, |id| {
            worktrees::has_stage(id, cx)
        })
    })
}
