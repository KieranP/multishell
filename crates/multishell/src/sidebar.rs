//! The project column: the band under the traffic lights with New Project,
//! the Projects header, a row per project with its worktrees under it, and
//! the counts at its foot.

mod agents_row;
mod pane_row;
mod project_drag;
mod project_row;
mod sidebar_width;
mod worktree_menu;
mod worktree_row;

use std::collections::{BTreeSet, HashMap};

use gpui::{
    AnyElement, App, ClickEvent, Context, DragMoveEvent, EventEmitter, FontWeight, Hsla,
    IntoElement, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, PromptLevel,
    Render, Role, SharedString, Task, Window, div, prelude::*, px, svg,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::SessionState;
use uuid::Uuid;

use crate::agents::{self, BoardLane};
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, context_menu, dismissing,
};
use crate::git_state::{self, merged_summary, row_badge_fit, shows_merged_badge, status_summary};
use crate::hosts::{HostState, Hosts};
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, HEADER_GLYPH_BUTTON_GAP,
    HEADER_GLYPH_BUTTON_SIDE, HEADER_GLYPH_SIDE, HEADER_HEIGHT, Metrics, PANEL_FOOTER_HEIGHT,
    PANEL_SIDE_INSET, SECTION_HEADER_HEIGHT, SIDEBAR_LIST_SIDE_INSET, SIDEBAR_LIST_TOP_GAP,
    SIDEBAR_ROW_BUTTON_WIDTH, SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
};
use crate::projects;
use crate::spoken::{self, SpokenProject, SpokenWorktree};
use crate::tabs::{DraggedTab, PaneRow};
use crate::text_width::{TextFace, TextWidth, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{
    self, WorktreeStage, WorktreeTabs, pending_creations, show_creation, shown_creation,
    stage_wording,
};
use agents_row::{AGENTS_ROW_BOTTOM_GAP, agents_row};
use pane_row::pane_row;
use project_drag::{DraggedProject, ProjectInsertion, drop_placement};
use project_row::{
    ClickHandler, HostLabel, ToggleFacts, collapsed_state, host_label, project_row,
    project_row_look, toggle_area,
};
use worktree_menu::WorktreeNaming;
use worktree_row::{
    RowGitState, WorktreeRowLook, badge_room, badges_width, name_room, row_activities, worktree_row,
};

pub(crate) use project_row::{DIMMED_PROJECT_ICON_OPACITY, icon_tint_slot, project_icon};
pub(crate) use sidebar_width::{
    INITIAL_SIDEBAR_WIDTH, dragged_sidebar_width, save_sidebar_width, saved_sidebar_width,
    sidebar_width_range, widths_file,
};
pub(crate) use worktree_row::{
    BranchNameForm, branch_name_form, git_counts, git_counts_width, split_branch_name,
};

/// Below the Projects label, before the first row.
const SECTION_HEADER_BOTTOM_GAP: f32 = 2.0;
/// Under the last row, so it never sits against the footer.
const LIST_BOTTOM_GAP: f32 = 12.0;
/// The sort glyph rests dimmer than the label beside it.
const SORT_GLYPH_OPACITY: f32 = 0.7;
/// SF Symbols' arrow.up.arrow.down at the badge size is this much wider than
/// the badge size, measured on the Swift baseline.
const SORT_GLYPH_SCALE: f32 = 1.4;
const INSERTION_LINE_THICKNESS: f32 = 2.0;
const INSERTION_LINE_SIDE_INSET: f32 = 4.0;

pub(crate) struct Sidebar {
    width: f32,
    menu: Option<RowMenu>,
    naming: Option<WorktreeNaming>,
    insertion: Option<ProjectInsertion>,
    /// Set by the workspace, which holds the tab areas.
    worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
    selected_rows: Vec<PaneRow>,
    board_counts: Vec<(BoardLane, usize)>,
    _clock: Task<()>,
}

/// What the sidebar asks of the workspace around it.
pub(crate) enum SidebarEvent {
    NewWorktree(ProjectId),
    NewRemoteProject,
    ShowPane(Uuid),
    /// The worktree menu's Clear Status: every pane's dot and the worktree's own.
    ClearWorktreeState(WorktreeId),
}

impl EventEmitter<SidebarEvent> for Sidebar {}

/// A row's context menu, open where it was asked for.
#[derive(Clone, PartialEq)]
struct RowMenu {
    row: MenuRow,
    position: Point<Pixels>,
}

#[derive(Clone, PartialEq)]
enum MenuRow {
    Project(ProjectId),
    Worktree(WorktreeId),
}

/// A project row following the pointer while it is dragged.
struct DraggedProjectPreview {
    name: SharedString,
}

impl Render for DraggedProjectPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let color = |key| {
            appearance
                .theme
                .interface_color(key, InterfaceSection::ProjectsPanel)
        };
        div()
            .px(px(SIDEBAR_ROW_SIDE_INSET))
            .py(px(4.0))
            .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Fill))
            .font_family(appearance.ui_font_family.clone())
            .text_size(px(appearance.metrics.body_size()))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(InterfaceColorKey::Text))
            .child(self.name.clone())
    }
}

impl Sidebar {
    pub(crate) fn new(cx: &mut Context<Sidebar>) -> Sidebar {
        Sidebar {
            width: INITIAL_SIDEBAR_WIDTH,
            menu: None,
            naming: None,
            insertion: None,
            worktree_tabs: HashMap::new(),
            selected_rows: Vec::new(),
            board_counts: Vec::new(),
            _clock: agents::redraw_every(agents::ELAPSED_TICK, cx),
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub(crate) fn set_worktree_tabs(
        &mut self,
        worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
        selected_rows: Vec<PaneRow>,
    ) {
        self.worktree_tabs = worktree_tabs;
        self.selected_rows = selected_rows;
    }

    pub(crate) fn set_board_counts(&mut self, counts: Vec<(BoardLane, usize)>) {
        self.board_counts = counts;
    }

    /// Worktrees with a shell at work or waiting, which the sort can put first.
    fn active_worktrees(&self) -> BTreeSet<WorktreeId> {
        self.worktree_tabs
            .iter()
            .filter(|(_, tabs)| {
                matches!(
                    tabs.state,
                    Some(SessionState::Running | SessionState::Waiting)
                )
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The folder picker, then the repository holding the folder picked; a
    /// folder in none is said so in an alert, as Swift's New Project did.
    fn new_project(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("sidebar-new-project").into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            let folder = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    log_error("opening the folder picker", &error);
                    None
                }
                _ => None,
            };
            let Some(folder) = folder else { return };
            let Ok(adding) = cx.update(|_, cx| projects::add_project(folder.clone(), None, cx))
            else {
                return;
            };
            let Err(refusal) = adding.await else {
                return;
            };
            let _closed = cx.update(|window, cx| {
                let path = folder.display().to_string();
                let (title, message) = projects::not_added_alert(&refusal, &path, None);
                let ok = t!("action-ok");
                drop(window.prompt(
                    PromptLevel::Critical,
                    &title,
                    Some(&message),
                    &[ok.as_str()],
                    cx,
                ));
            });
        })
        .detach();
    }

    /// Asks first, naming what goes and what stays on disk.
    fn confirm_removal(
        &mut self,
        project: &Project,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        let id = project.id().clone();
        let remove = t!("project-removal-remove");
        let cancel = t!("action-cancel");
        let answer = window.prompt(
            PromptLevel::Warning,
            &t!("project-removal-title", name = project.name()),
            Some(&t!("project-removal-message")),
            &[remove.as_str(), cancel.as_str()],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(0) {
                cx.update(|cx| projects::remove_project(&id, cx));
            }
        })
        .detach();
    }

    fn open_menu(&mut self, row: MenuRow, event: &MouseDownEvent, cx: &mut Context<Sidebar>) {
        self.menu = Some(RowMenu {
            row,
            position: event.position,
        });
        cx.notify();
    }

    fn track_drag(
        &mut self,
        project: &ProjectId,
        event: &DragMoveEvent<DraggedProject>,
        cx: &mut Context<Sidebar>,
    ) {
        let bounds = event.bounds;
        if !bounds.contains(&event.event.position) {
            return;
        }
        let next = ProjectInsertion {
            project: project.clone(),
            placement: drop_placement(
                f32::from(event.event.position.y - bounds.top()),
                f32::from(bounds.size.height),
            ),
        };
        if self.insertion.as_ref() != Some(&next) {
            self.insertion = Some(next);
            cx.notify();
        }
    }

    fn drop_project(&mut self, moving: &ProjectId, anchor: &ProjectId, cx: &mut Context<Sidebar>) {
        let insertion = self.insertion.take();
        if let Some(insertion) = insertion.filter(|insertion| insertion.project == *anchor) {
            projects::move_project(moving, insertion.placement, anchor, cx);
        }
        cx.notify();
    }

    fn header(&self, theme: &Theme, cx: &Context<Sidebar>) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let button = |id: &'static str, icon: Icon| {
            div()
                .id(id)
                .group(id)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(HEADER_GLYPH_BUTTON_SIDE))
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                .hover(|button| button.bg(color(InterfaceColorKey::Fill)))
                .child(
                    svg()
                        .path(icon.path())
                        .size(px(HEADER_GLYPH_SIDE))
                        .text_color(color(InterfaceColorKey::TextSecondary))
                        .group_hover(id, |glyph| glyph.text_color(color(InterfaceColorKey::Text))),
                )
        };
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(HEADER_GLYPH_BUTTON_GAP))
            .h(px(HEADER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .child(button("filter-projects", Icon::MagnifyingGlass))
            .child(
                button("new-remote-project", Icon::Globe)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::NewRemoteProject))),
            )
            .child(
                button("new-project", Icon::FolderPlus).on_click(
                    cx.listener(|sidebar, _, window, cx| sidebar.new_project(window, cx)),
                ),
            )
    }

    fn project_block(
        &self,
        index: usize,
        project: &Project,
        is_dragging: bool,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Sidebar>,
    ) -> impl IntoElement + use<> {
        let id = project.id().clone();
        let host_state = project
            .host
            .as_deref()
            .and_then(|host| Hosts::state_of(host, cx));
        let is_reachable = project.host.is_none() || host_state == Some(HostState::Connected);
        let is_missing = projects::is_missing(&id, cx);
        let look = project_row_look(project.is_expanded, is_missing, is_reachable);
        let host = project.host.clone().map(|host| HostLabel {
            text: host_label(&host, host_state.as_ref()),
            on_click: match &host_state {
                Some(HostState::Unreachable(reason)) => {
                    let reason = reason.clone();
                    Some(
                        Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            say_unreachable(&host, &reason, window, cx);
                        }) as ClickHandler,
                    )
                }
                _ => None,
            },
        });
        let worktrees_here: Vec<&WorktreeId> = saved_workspace(cx)
            .map(|workspace| {
                workspace
                    .worktrees
                    .iter()
                    .filter(|worktree| worktree.project_id == id)
                    .map(|worktree| worktree.id())
                    .collect()
            })
            .unwrap_or_default();
        let state = SessionState::most_urgent(
            worktrees_here
                .iter()
                .filter_map(|worktree| self.worktree_tabs.get(*worktree)?.state),
        );
        let shown_state = collapsed_state(project.is_expanded, state);
        let spoken = spoken::project(SpokenProject {
            name: &project.name(),
            is_expanded: project.is_expanded,
            is_missing,
            state: shown_state,
            worktree_count: worktrees_here.len(),
        });
        let toggle = {
            let id = id.clone();
            let is_expanded = project.is_expanded;
            let facts = ToggleFacts {
                is_expanded,
                folder: project.id().display().to_string(),
                is_missing,
                tint: icon_tint_slot(project.settings.icon_tint()),
                collapsed_state: shown_state,
            };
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
            .on_click(move |_, _, cx| projects::set_expanded(&id, !is_expanded, cx))
        };
        let new_worktree_for = id.clone();
        let new_worktree = cx.listener(move |_, _, _, cx| {
            cx.emit(SidebarEvent::NewWorktree(new_worktree_for.clone()));
        });
        let row = project_row(
            toggle,
            ("new-worktree", index),
            new_worktree,
            theme,
            metrics,
        );
        let insertion = self
            .insertion
            .as_ref()
            .and_then(|insertion| insertion.placement_on(&id, is_dragging));
        let line_color = theme.interface_color(
            InterfaceColorKey::Selection,
            InterfaceSection::ProjectsPanel,
        );
        let (menu_id, move_id, drop_id) = (id.clone(), id.clone(), id);
        let name = SharedString::from(project.name());
        div()
            .id(("project-block", index))
            .relative()
            .child(row)
            .when_some(insertion, |block, placement| {
                block.child(insertion_line(placement, line_color))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |sidebar, event: &MouseDownEvent, _, cx| {
                    sidebar.open_menu(MenuRow::Project(menu_id.clone()), event, cx);
                }),
            )
            .on_drag(DraggedProject(move_id.clone()), move |_, _, _, cx| {
                let name = name.clone();
                cx.new(|_| DraggedProjectPreview { name })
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

    fn menu(&self, theme: &Theme, metrics: Metrics, cx: &Context<Sidebar>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let items = match &menu.row {
            MenuRow::Project(id) => self.project_menu_items(id, cx)?,
            MenuRow::Worktree(id) => self.worktree_menu_items(id, cx)?,
        };
        let dismiss = dismissing(menu.clone(), |sidebar: &mut Sidebar| &mut sidebar.menu, cx);
        Some(context_menu(
            MenuPlacement::At(menu.position),
            items,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismiss,
        ))
    }

    fn project_menu_items(
        &self,
        id: &ProjectId,
        cx: &Context<Sidebar>,
    ) -> Option<Vec<ContextMenuItem>> {
        let project = saved_workspace(cx)?.project(id)?.clone();
        let new_worktree_for = id.clone();
        let new_worktree = ContextMenuItem::new(
            t!("menu-new-worktree"),
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.menu = None;
                cx.emit(SidebarEvent::NewWorktree(new_worktree_for.clone()));
                cx.notify();
            }),
        );
        let remove = ContextMenuItem::new(
            t!("action-remove-project"),
            cx.listener(move |sidebar, _, window, cx| {
                sidebar.menu = None;
                sidebar.confirm_removal(&project, window, cx);
                cx.notify();
            }),
        );
        Some(vec![new_worktree, remove])
    }

    /// The project's worktrees in sort order, its creations under way after
    /// them, and the selected worktree's tabs under its row.
    fn worktree_rows(
        &self,
        workspace: &SavedWorkspace,
        project: &Project,
        theme: &Theme,
        metrics: Metrics,
        width_of: TextWidth,
        cx: &Context<Sidebar>,
    ) -> Vec<AnyElement> {
        let row_width = self.width - 2.0 * SIDEBAR_LIST_SIDE_INSET;
        let room = badge_room(row_width, metrics, width_of);
        let name_width = |text: &str| width_of(text, TextFace::Monospaced, metrics.branch_name());
        let name_form = |name: &str, badges: f32| {
            branch_name_form(name, name_room(row_width, metrics, badges), &name_width)
        };
        let active = self.active_worktrees();
        let selected = workspace.selected_worktree_id.as_ref();
        let drop_fill = theme.interface_color(
            InterfaceColorKey::Selection,
            InterfaceSection::ProjectsPanel,
        );
        let showing_creation = shown_creation(cx).map(|it| it.to_path_buf());
        let mut rows = Vec::new();
        let trunk = git_state::trunk_of(project.id(), cx);
        for worktree in worktrees::shown_worktrees(workspace, project.id(), &active, trunk) {
            let id = worktree.id().clone();
            let tabs = self.worktree_tabs.get(&id).copied().unwrap_or_default();
            // The board stands in for the selected worktree as a stage does.
            let is_selected =
                showing_creation.is_none() && !agents::is_board_shown(cx) && selected == Some(&id);
            let status = git_state::status_of(&id, cx);
            let merge_state = git_state::merge_state_of(worktree, cx);
            let git = RowGitState {
                is_locked: worktree.is_locked,
                shows_merged: shows_merged_badge(merge_state, status),
                status: status.cloned(),
            };
            let auto_rename = worktrees::auto_rename_state(&id, cx);
            let stage = worktrees::stage_of(&id, cx).map(stage_title);
            let activities = row_activities(stage.clone(), auto_rename);
            let badges = |fit| {
                badges_width(
                    &git,
                    tabs.terminal_count,
                    activities.len(),
                    fit,
                    metrics,
                    width_of,
                )
            };
            let fit = row_badge_fit(room, badges);
            let custom_name = workspace.custom_worktree_names.get(&id).cloned();
            let branch = worktree.name();
            let name = name_form(&branch, badges(fit));
            let merged_tooltip = merged_summary(merge_state).filter(|_| git.shows_merged);
            let spoken = spoken::worktree(SpokenWorktree {
                branch: &branch,
                custom_name: custom_name.as_deref(),
                kind_in_sentence: worktrees::kind_text(worktree, true),
                is_selected,
                state: tabs.state,
                running: stage
                    .clone()
                    .filter(|(_, failed)| !failed)
                    .map(|(it, _)| it),
                failed: stage.filter(|(_, failed)| *failed).map(|(it, _)| it),
                is_auto_renaming: auto_rename == Some(&worktrees::AutoRenameState::Running),
                has_auto_rename_failed: matches!(
                    auto_rename,
                    Some(worktrees::AutoRenameState::Failed(_))
                ),
                is_locked: worktree.is_locked,
                merged: merged_tooltip.clone(),
                git_summary: git
                    .status
                    .as_ref()
                    .filter(|status| !status.is_clean_and_in_sync())
                    .map(status_summary),
                terminal_count: tabs.terminal_count,
            });
            let name_field = self
                .naming
                .as_ref()
                .filter(|naming| naming.worktree == id)
                .map(|naming| naming.field.clone());
            let look = WorktreeRowLook {
                name,
                custom_name,
                name_field,
                branch: branch.clone(),
                kind: worktrees::kind_text(worktree, false),
                state: tabs.state,
                activities,
                merged_tooltip,
                spoken,
                tab_count: tabs.terminal_count,
                is_selected,
                git,
                fit,
            };
            let (select, menu_id, cleared) = (id.clone(), id.clone(), id.clone());
            rows.push(
                worktree_row(
                    SharedString::from(format!("worktree-{}", id.display())),
                    look,
                    move |cx| {
                        worktrees::clear_auto_rename_failure(&cleared, cx);
                        cx.refresh_windows();
                    },
                    theme,
                    metrics,
                )
                .on_click(move |_, _, cx| {
                    show_creation(None, cx);
                    agents::set_board_shown(false, cx);
                    worktrees::clear_auto_rename_failure(&select, cx);
                    change(cx, |store| store.select_worktree(Some(&select)));
                })
                .can_drop({
                    let id = id.clone();
                    move |dragged, _, cx| {
                        dragged
                            .downcast_ref::<DraggedTab>()
                            .is_some_and(|dragged| takes_dragged_tab(dragged, &id, cx))
                    }
                })
                .drag_over::<DraggedTab>(move |row, _, _, _| row.bg(drop_fill))
                .on_drop({
                    let id = id.clone();
                    move |dragged: &DraggedTab, _, cx| {
                        let DraggedTab(tab) = *dragged;
                        if takes_dragged_tab(dragged, &id, cx) {
                            change(cx, |store| store.move_tab_to_worktree(tab, &id));
                        }
                    }
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |sidebar, event: &MouseDownEvent, _, cx| {
                        sidebar.open_menu(MenuRow::Worktree(menu_id.clone()), event, cx);
                    }),
                )
                .into_any_element(),
            );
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
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SidebarEvent::ShowPane(pane));
                    }))
                    .into_any_element()
                }));
            }
        }
        for (folder, stage) in pending_creations(project.id(), cx) {
            let (title, has_failed) = stage_title(&stage);
            let activities = row_activities(Some((title.clone(), has_failed)), None);
            let activity_width = badges_width(
                &RowGitState::default(),
                0,
                activities.len(),
                row_badge_fit(room, |_| 0.0),
                metrics,
                width_of,
            );
            let spoken = spoken::worktree(SpokenWorktree {
                branch: &stage.branch,
                custom_name: None,
                kind_in_sentence: t!("kind-linked-in-sentence"),
                is_selected: false,
                state: None,
                running: (!has_failed).then(|| title.clone()),
                failed: has_failed.then_some(title),
                is_auto_renaming: false,
                has_auto_rename_failed: false,
                is_locked: false,
                merged: None,
                git_summary: None,
                terminal_count: 0,
            });
            let look = WorktreeRowLook {
                name: name_form(&stage.branch, activity_width),
                custom_name: None,
                name_field: None,
                branch: stage.branch.clone(),
                kind: t!("kind-linked"),
                state: None,
                activities,
                merged_tooltip: None,
                spoken,
                tab_count: 0,
                is_selected: !agents::is_board_shown(cx)
                    && showing_creation.as_ref() == Some(&folder),
                git: RowGitState::default(),
                fit: row_badge_fit(room, |_| 0.0),
            };
            rows.push(
                worktree_row(
                    SharedString::from(format!("creating-{}", folder.display())),
                    look,
                    |_| {},
                    theme,
                    metrics,
                )
                .on_click(move |_, _, cx| {
                    agents::set_board_shown(false, cx);
                    show_creation(Some(&folder), cx);
                })
                .into_any_element(),
            );
        }
        rows
    }
}

/// On the side of the block the dragged project would land.
fn insertion_line(placement: ProjectPlacement, color: Hsla) -> impl IntoElement {
    let line = div()
        .absolute()
        .left(px(INSERTION_LINE_SIDE_INSET))
        .right(px(INSERTION_LINE_SIDE_INSET))
        .h(px(INSERTION_LINE_THICKNESS))
        .rounded_full()
        .bg(color);
    let shift = px(-INSERTION_LINE_THICKNESS / 2.0);
    match placement {
        ProjectPlacement::Above => line.top(shift),
        ProjectPlacement::Below => line.bottom(shift),
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let is_dragging = cx.has_active_drag();
        let cx: &Context<Self> = cx;
        let empty = SavedWorkspace::default();
        let workspace = saved_workspace(cx).unwrap_or(&empty);
        let listed = &workspace.projects;
        let worktrees = workspace.worktrees.len();
        let terminals: usize = self
            .worktree_tabs
            .values()
            .map(|tabs| tabs.terminal_count)
            .sum();
        let mut blocks: Vec<AnyElement> = Vec::new();
        for (index, project) in listed.iter().enumerate() {
            blocks.push(
                self.project_block(index, project, is_dragging, theme, metrics, cx)
                    .into_any_element(),
            );
            if project.is_expanded {
                blocks
                    .extend(self.worktree_rows(workspace, project, theme, metrics, &width_of, cx));
            }
        }
        let empty_message = listed.is_empty().then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(t!("sidebar-no-projects")))
        });
        let list = div()
            .id("project-list")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(SIDEBAR_LIST_TOP_GAP))
            .pb(px(LIST_BOTTOM_GAP))
            .px(px(SIDEBAR_LIST_SIDE_INSET))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SIDEBAR_ROW_SPACING))
                    .child(
                        agents_row(
                            &self.board_counts,
                            agents::is_board_shown(cx),
                            theme,
                            metrics,
                        )
                        .mb(px(AGENTS_ROW_BOTTOM_GAP))
                        .on_click(|_, _, cx| agents::set_board_shown(true, cx)),
                    )
                    .child(projects_section_header(theme, metrics))
                    .children(blocks),
            )
            .children(empty_message);
        let counts = t!(
            "sidebar-counts",
            worktrees = worktrees,
            terminals = terminals
        );
        let footer = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(PANEL_FOOTER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .border_t(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .text_size(px(metrics.caption()))
            .text_color(color(InterfaceColorKey::TextTertiary))
            .child(SharedString::from(counts));
        let menu = self.menu(theme, metrics, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.width))
            .h_full()
            .bg(color(InterfaceColorKey::Background))
            .child(self.header(theme, cx))
            .child(list)
            .child(footer)
            .children(menu)
    }
}

/// The Projects label, with the sort glyph in the + column; the glyph's menu
/// of worktree orders is not in this build yet.
fn projects_section_header(theme: &Theme, metrics: Metrics) -> impl IntoElement + use<> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(SECTION_HEADER_HEIGHT))
        .mb(px(SECTION_HEADER_BOTTOM_GAP))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .child(
            div()
                .text_size(px(metrics.caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(t!("sidebar-projects"))),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .w(px(SIDEBAR_ROW_BUTTON_WIDTH))
                .h_full()
                .child(
                    svg()
                        .path(Icon::Sort.path())
                        .size(px(metrics.badge() * SORT_GLYPH_SCALE))
                        .text_color(
                            color(InterfaceColorKey::TextTertiary).opacity(SORT_GLYPH_OPACITY),
                        ),
                ),
        )
}

/// What the row's glyph for a stage says, and whether it failed.
fn stage_title(stage: &WorktreeStage) -> (String, bool) {
    (stage_wording(stage).0, stage.failure.is_some())
}

/// Why the host could not be reached, in ssh's or its own words.
fn say_unreachable(host: &str, reason: &str, window: &mut Window, cx: &mut App) {
    let ok = t!("action-ok");
    drop(window.prompt(
        PromptLevel::Warning,
        &t!("error-host-unreachable-title", host = host),
        Some(reason),
        &[ok.as_str()],
        cx,
    ));
}

fn takes_dragged_tab(dragged: &DraggedTab, worktree: &WorktreeId, cx: &App) -> bool {
    let DraggedTab(tab) = *dragged;
    saved_workspace(cx).is_some_and(|workspace| {
        crate::tabs::worktree_takes_dragged_tab(workspace, tab, worktree, |id| {
            worktrees::stage_of(id, cx).is_some()
        })
    })
}
