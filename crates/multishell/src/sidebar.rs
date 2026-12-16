//! The project column: the band under the traffic lights with New Project,
//! the Projects header, a row per project with its worktrees under it, and
//! the counts at its foot.

mod agents_row;
mod fitted_width;
mod helper_requests;
mod hidden_section_row;
mod listing;
mod pane_row;
mod project_drag;
mod project_row;
mod service_glyphs;
mod sidebar_width;
mod sort_menu;
mod worktree_menu;
mod worktree_row;

use std::collections::HashMap;

use gpui::{
    AnyElement, App, ClickEvent, Context, DragMoveEvent, Entity, EventEmitter, Focusable,
    FontWeight, IntoElement, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, Render,
    Role, SharedString, Subscription, Task, Window, div, prelude::*, px, svg,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::SessionState;
use uuid::Uuid;

use crate::agents::{self, BoardLane};
use crate::alerts::show_alert;
use crate::app::log_error;
use crate::appearance::{Appearance, MEDIUM_WEIGHT};
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuButton, MenuPlacement, context_menu, dismissing,
};
use crate::components::field_well::{FieldWell, FieldWellColors, field_well};
use crate::components::glyph_button::{GlyphButtonColors, glyph_button};
use crate::components::panel_footer::{panel_footer, truncated_footer_text};
use crate::components::row_insertion::insertion_line;
use crate::components::screen_reader::{ScreenReaderText, undrawn_button};
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::components::title_bar::TitleBarElement;
use crate::components::tooltip::WithTooltip;
use crate::detail_cover::{is_detail_covered, uncover_detail};
use crate::files_panel::{show_modified_files, show_panel_page};
use crate::git_state::{self, merged_summary, row_badge_fit, shows_merged_badge};
use crate::handoff::recipients::HandoffRecipient;
use crate::hosts::{HostState, Hosts};
use crate::icons::Icon;
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HEADER_GLYPH_BUTTON_GAP, HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET,
    SECTION_HEADER_HEIGHT, SIDEBAR_LIST_SIDE_INSET, SIDEBAR_LIST_TOP_GAP, SIDEBAR_ROW_BUTTON_WIDTH,
    SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
};
use crate::platform;
use crate::project_glyphs::project_glyph;
use crate::projects;
use crate::questions::{Confirmation, confirm};
use crate::services::{self, ServiceMarks};
use crate::shared_settings::project_in_force;
use crate::shared_settings::turned_to_selected_worktree;
use crate::spoken::{self, SpokenProject, SpokenWorktree};
use crate::tabs::{DraggedTab, OpenPanes, PaneRow};
use crate::text_width::{TextWidth, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{
    self, WorktreeStage, WorktreeTabs, pending_creations, show_creation, shown_creation,
    stage_wording,
};
use agents_row::{AGENTS_ROW_BOTTOM_GAP, agents_row};
use hidden_section_row::hidden_section_row;
pub(crate) use listing::ListingState;
use listing::{ListingEntry, empty_message};
use pane_row::pane_row;
use project_drag::{DraggedProject, ProjectInsertion, drop_placement};
use project_row::{
    ClickHandler, HostLabel, ToggleFacts, collapsed_state, host_label, project_row,
    project_row_look, project_row_slot, toggle_area,
};
use worktree_menu::WorktreeNaming;
use worktree_row::{
    RowGitState, WorktreeRowLook, badge_room, badges_width, drop_target_mark, name_room,
    row_activities, row_branch_form, worktree_row,
};

pub(crate) use project_row::{DIMMED_PROJECT_ICON_OPACITY, icon_tint_slot, project_icon};
pub(crate) use sidebar_width::{INITIAL_SIDEBAR_WIDTH, MINIMUM_SIDEBAR_WIDTH, sidebar_width_range};
pub(crate) use sort_menu::order_name;
#[cfg(test)]
pub(crate) use worktree_row::NAME_FIELD_SELECTOR;
pub(crate) use worktree_row::{
    BranchNameForm, branch_name_text, fitted_name, git_counts, git_counts_width, split_branch_name,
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

pub(crate) struct Sidebar {
    width: f32,
    menu: Option<RowMenu>,
    sort_menu: Option<OpenSortMenu>,
    naming: Option<WorktreeNaming>,
    listing: ListingState,
    /// Up while the magnifier has opened it; closing clears its text.
    filter_field: Option<FilterField>,
    insertion: Option<ProjectInsertion>,
    /// Set by the workspace, which holds the tab areas.
    worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
    selected_rows: Vec<PaneRow>,
    board_counts: Vec<(BoardLane, usize)>,
    /// The workspace's own, for the agents a menu can send conflicts to.
    panes: Entity<OpenPanes>,
    #[cfg(test)]
    pub(crate) draw_count: usize,
    _clock: Task<()>,
    _auto_renames: Subscription,
}

/// The sort glyph's menu, open.
#[derive(Clone, Copy, PartialEq)]
struct OpenSortMenu;

struct FilterField {
    field: Entity<TextField>,
    _events: Subscription,
}

/// What the sidebar asks of the workspace around it.
pub(crate) enum SidebarEvent {
    /// The filter closed, so the keyboard goes back to the active pane.
    ReturnKeyboard,
    NewWorktree(ProjectId),
    NewRemoteProject,
    ShowPane(Uuid),
    /// The worktree menu's Clear Status: every pane's dot and the worktree's own.
    ClearWorktreeState(WorktreeId),
    /// The worktree menu's Send Conflicts To, an agent there picked.
    SendConflicts(HandoffRecipient),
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
            .font_weight(MEDIUM_WEIGHT)
            .text_color(color(InterfaceColorKey::Text))
            .child(self.name.clone())
    }
}

impl Sidebar {
    pub(crate) fn new(panes: Entity<OpenPanes>, cx: &mut Context<Sidebar>) -> Sidebar {
        Sidebar {
            width: INITIAL_SIDEBAR_WIDTH,
            menu: None,
            sort_menu: None,
            naming: None,
            listing: ListingState::default(),
            filter_field: None,
            insertion: None,
            worktree_tabs: HashMap::new(),
            selected_rows: Vec::new(),
            board_counts: Vec::new(),
            panes,
            #[cfg(test)]
            draw_count: 0,
            _clock: agents::redraw_every(agents::ELAPSED_TICK, cx),
            _auto_renames: worktrees::redraw_with_auto_renames(cx),
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    /// Whether they differ from those it last drew.
    pub(crate) fn set_worktree_tabs(
        &mut self,
        worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
        selected_rows: Vec<PaneRow>,
    ) -> bool {
        let has_changed =
            self.worktree_tabs != worktree_tabs || self.selected_rows != selected_rows;
        self.worktree_tabs = worktree_tabs;
        self.selected_rows = selected_rows;
        has_changed
    }

    pub(crate) fn set_board_counts(
        &mut self,
        counts: Vec<(BoardLane, usize)>,
        cx: &mut Context<Sidebar>,
    ) {
        if self.board_counts != counts {
            self.board_counts = counts;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn rename_for_test(
        &mut self,
        id: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        self.begin_naming(id, window, cx);
    }

    pub(crate) fn worktree_being_named(&self) -> Option<&WorktreeId> {
        self.naming.as_ref().map(|naming| &naming.worktree)
    }

    #[cfg(test)]
    pub(crate) fn open_filter_for_test(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        self.toggle_filter(window, cx);
    }

    #[cfg(test)]
    pub(crate) fn filter_text_for_test(&self) -> &str {
        &self.listing.filter_text
    }

    #[cfg(test)]
    pub(crate) fn listed_for_test(&self, cx: &App) -> Vec<WorktreeId> {
        let Some(workspace) = saved_workspace(cx) else {
            return Vec::new();
        };
        self.listing
            .shown_rows(workspace)
            .into_iter()
            .cloned()
            .collect()
    }

    /// The magnifier: the field up with the keyboard in it, or closed.
    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        if self.filter_field.is_some() {
            self.close_filter(cx);
        } else {
            self.filter_projects(window, cx);
        }
    }

    /// Filter Projects: the field up with the keyboard in it, its text kept.
    pub(crate) fn filter_projects(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let field = self.open_filter_field(window, cx);
        window.focus(&field.focus_handle(cx), cx);
    }

    fn open_filter_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) -> Entity<TextField> {
        if let Some(filter) = &self.filter_field {
            return filter.field.clone();
        }
        let colors = field_colors(cx.global::<Appearance>().theme);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx).with_placeholder(t!("sidebar-filter").into())
        });
        let events = cx.subscribe(&field, |sidebar, _, event, cx| match event {
            TextFieldEvent::Changed(text) => {
                sidebar.listing.set_filter_text(text.clone());
                sidebar.listing_changed(cx);
            }
            TextFieldEvent::Cancel => sidebar.close_filter(cx),
            TextFieldEvent::Commit(_) => {}
        });
        self.filter_field = Some(FilterField {
            field: field.clone(),
            _events: events,
        });
        cx.notify();
        field
    }

    /// Closing clears the text, so no row is missing with nothing saying why.
    fn close_filter(&mut self, cx: &mut Context<Sidebar>) {
        self.filter_field = None;
        self.listing.set_filter_text(String::new());
        cx.emit(SidebarEvent::ReturnKeyboard);
        self.listing_changed(cx);
    }

    /// A click on a worktree's row, which hands its tabs the keyboard even
    /// where it was already selected and the filter or a rename held it.
    pub(crate) fn show_worktree_row(&mut self, worktree: &WorktreeId, cx: &mut Context<Sidebar>) {
        if show_worktree(worktree, cx) {
            cx.emit(SidebarEvent::ReturnKeyboard);
        }
    }

    /// The rows in view follow the listing, and git reads only those.
    fn listing_changed(&self, cx: &mut Context<Sidebar>) {
        git_state::set_sidebar_listing(&self.listing, cx);
        cx.notify();
    }

    /// Opens what hides `worktree`'s row: its Hidden section, the project
    /// collapsed under the filter, or the filter's text where it leaves the row out.
    pub(crate) fn reveal(&mut self, worktree: &WorktreeId, cx: &mut Context<Sidebar>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let Some(project) = workspace.worktree(worktree).map(|it| it.project_id.clone()) else {
            return;
        };
        if workspace.hidden_worktree_ids.contains(worktree) {
            self.listing
                .expanded_hidden_sections
                .insert(project.clone());
        }
        let is_listed = self.listing.entries(workspace).iter().any(|entry| {
            entry
                .worktrees
                .iter()
                .chain(&entry.hidden)
                .any(|it| it.id() == worktree)
        });
        if !is_listed && let Some(filter) = &self.filter_field {
            filter.field.update(cx, |field, cx| field.clear(cx));
        }
        self.listing.collapsed_while_filtering.remove(&project);
        self.listing_changed(cx);
    }

    /// The chevron: the stored flag, or while filtering a collapse for that text alone.
    fn toggle_expansion(
        &mut self,
        project: &ProjectId,
        is_expanded: bool,
        cx: &mut Context<Sidebar>,
    ) {
        if self.listing.is_filtering() {
            self.listing.toggle_while_filtering(project);
            self.listing_changed(cx);
        } else {
            projects::set_expanded(project, !is_expanded, cx);
        }
    }

    /// The folder picker, then the repository holding the folder picked; a
    /// folder in none is said so in an alert, as Swift's New Project did.
    pub(crate) fn new_project(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("sidebar-new-project", keys = "").into()),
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
                drop(show_alert(&title, &message, window, cx));
            });
        })
        .detach();
    }

    /// Asks first, naming what goes, the shells it closes, and what stays on disk.
    fn confirm_removal(
        &mut self,
        project: &Project,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        let id = project.id().clone();
        let live_terminals = saved_workspace(cx)
            .map(|workspace| {
                projects::worktrees_closed_by_removing(workspace, &id)
                    .into_iter()
                    .filter_map(|worktree| self.worktree_tabs.get(worktree))
                    .map(|tabs| tabs.terminal_count)
                    .sum()
            })
            .unwrap_or(0);
        let answer = confirm(
            Confirmation::RemoveProject(id.clone()),
            &t!("project-removal-title", name = project.name()),
            &projects::removal_message(live_terminals),
            &t!("project-removal-remove"),
            window,
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await {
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
        let shortcuts = shortcuts_in_force(cx);
        let keys = keys_in_parentheses(ShortcutCommand::FilterProjects, &shortcuts);
        let filter_projects_help = t!("sidebar-filter-projects", keys = keys);
        let keys = keys_in_parentheses(ShortcutCommand::NewProject, &shortcuts);
        let new_project_help = t!("sidebar-new-project", keys = keys);
        let button = |id: &'static str, icon: Icon, is_lit: bool| {
            let glyph = if is_lit {
                color(InterfaceColorKey::Text)
            } else {
                color(InterfaceColorKey::TextSecondary)
            };
            glyph_button(
                id,
                icon,
                GlyphButtonColors {
                    glyph,
                    hovered_glyph: color(InterfaceColorKey::Text),
                    hover_fill: color(InterfaceColorKey::Fill),
                },
            )
        };
        div()
            .id("sidebar-header")
            .acts_as_title_bar()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(HEADER_GLYPH_BUTTON_GAP))
            .h(px(HEADER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .child(
                button(
                    "filter-projects",
                    Icon::MagnifyingGlass,
                    self.filter_field.is_some(),
                )
                .role(Role::Button)
                .aria_label(t!("sidebar-filter-projects", keys = ""))
                .with_tooltip(filter_projects_help)
                .on_click(cx.listener(|sidebar, _, window, cx| sidebar.toggle_filter(window, cx))),
            )
            .child(
                button("new-remote-project", Icon::Globe, false)
                    .role(Role::Button)
                    .aria_label(t!("sidebar-new-remote-project"))
                    .with_tooltip(t!("sidebar-new-remote-project"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::NewRemoteProject))),
            )
            .child(
                button("new-project", Icon::FolderPlus, false)
                    .role(Role::Button)
                    .aria_label(t!("sidebar-new-project", keys = ""))
                    .with_tooltip(new_project_help)
                    .on_click(
                        cx.listener(|sidebar, _, window, cx| sidebar.new_project(window, cx)),
                    ),
            )
    }

    /// A drop over the project's row or any row under it lands by the block's
    /// halves; only the project's own row starts a drag or opens its menu.
    fn project_block(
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
        let is_missing = projects::is_missing(&id, cx);
        let look = project_row_look(is_expanded, is_missing, is_reachable);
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
        let shown_state = collapsed_state(is_expanded, state);
        let is_fetching = projects::is_fetching(&id, cx);
        let spoken = spoken::project(SpokenProject {
            name: &project.name(),
            is_expanded,
            is_missing,
            is_fetching,
            state: shown_state,
            worktree_count: entry.worktrees.len(),
        });
        let toggle = {
            let id = id.clone();
            let settings = project_in_force(project, cx).settings;
            let facts = ToggleFacts {
                is_expanded,
                folder: project.id().display().to_string(),
                is_missing,
                glyph: project_glyph(settings.icon_glyph.as_deref()),
                tint: icon_tint_slot(settings.icon_tint()),
                slot: project_row_slot(is_fetching, shown_state),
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
            .on_click(cx.listener(move |sidebar, _, _, cx| {
                sidebar.toggle_expansion(&id, is_expanded, cx);
            }))
        };
        let new_worktree_for = id.clone();
        let new_worktree = cx.listener(move |_, _, _, cx| {
            cx.emit(SidebarEvent::NewWorktree(new_worktree_for.clone()));
        });
        let selector = format!("project-row {}", id.display());
        let (menu_id, name) = (id.clone(), SharedString::from(project.name()));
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
            let name = name.clone();
            cx.new(|_| DraggedProjectPreview { name })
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

    fn menu(&self, theme: &Theme, metrics: Metrics, cx: &Context<Sidebar>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let items = match &menu.row {
            MenuRow::Project(id) => self.project_menu_items(id, cx)?,
            MenuRow::Worktree(id) => self.worktree_menu_items(&cx.entity(), id, cx)?,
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
        let fetched = id.clone();
        let fetch = ContextMenuItem::new(
            t!("action-fetch"),
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.menu = None;
                projects::fetch_from_menu(fetched.clone(), cx);
                cx.notify();
            }),
        )
        .disabled(projects::is_fetching(id, cx));
        let refreshed = id.clone();
        let refresh = ContextMenuItem::new(
            t!("action-refresh"),
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.menu = None;
                worktrees::refresh_project_on_request(refreshed.clone(), cx).detach();
                cx.notify();
            }),
        );
        let revealed = id.clone();
        let reveal = ContextMenuItem::new(
            platform::reveal_in_file_browser_label(),
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.menu = None;
                platform::reveal_in_file_browser(&revealed, cx);
                cx.notify();
            }),
        );
        let is_here = project.host.is_none();
        let settings_of = id.clone();
        let project_settings = ContextMenuItem::new(
            t!("action-project-settings"),
            cx.listener(move |sidebar, _, _, cx| {
                sidebar.menu = None;
                crate::settings::show_project(&settings_of, cx);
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
        let mut items = vec![
            new_worktree,
            refresh,
            fetch,
            ContextMenuItem::Separator,
            project_settings,
        ];
        items.extend(is_here.then_some(reveal));
        items.extend([ContextMenuItem::Separator, remove]);
        Some(items)
    }

    fn show_modified_files_of(&mut self, id: &WorktreeId, cx: &mut Context<Sidebar>) {
        self.show_worktree_row(id, cx);
        show_modified_files(id, cx);
    }

    fn show_page_of(&mut self, id: &WorktreeId, page: FilesPanelMode, cx: &mut Context<Sidebar>) {
        if show_panel_page_of(id, page, cx) {
            cx.emit(SidebarEvent::ReturnKeyboard);
        }
    }

    /// The Projects label, with the sort menu in the + column, beside the
    /// rows it orders.
    fn projects_section_header(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Sidebar>,
    ) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let menu = self.sort_menu.map(|open| {
            let colors = ContextMenuColors::of(theme);
            let items = self.sort_menu_items(colors.text, metrics.small(), cx);
            let dismiss = dismissing(open, |sidebar: &mut Sidebar| &mut sidebar.sort_menu, cx);
            div().absolute().top_full().right_0().child(context_menu(
                MenuPlacement::InPlace,
                items,
                colors,
                metrics.body_size(),
                dismiss,
            ))
        });
        let glyph_group = "sort-worktrees";
        let resting = color(InterfaceColorKey::TextTertiary).opacity(SORT_GLYPH_OPACITY);
        let lit = color(InterfaceColorKey::Text);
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
                    .id("projects-label")
                    .reads_as(t!("sidebar-projects"))
                    .text_size(px(metrics.caption()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(SharedString::from(t!("sidebar-projects"))),
            )
            .child(
                div()
                    .id(glyph_group)
                    .group(glyph_group)
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(SIDEBAR_ROW_BUTTON_WIDTH))
                    .h_full()
                    .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                    .hover(|button| button.bg(color(InterfaceColorKey::Fill)))
                    .role(Role::Button)
                    .aria_label(t!("sidebar-sort-worktrees"))
                    .aria_expanded(menu.is_some())
                    .with_tooltip(t!("sidebar-sort-worktrees"))
                    .on_menu_press(cx.listener(|sidebar, _, _, cx| {
                        sidebar.sort_menu = match sidebar.sort_menu {
                            Some(_) => None,
                            None => Some(OpenSortMenu),
                        };
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(Icon::Sort.path())
                            .size(px(metrics.badge() * SORT_GLYPH_SCALE))
                            .text_color(resting)
                            .group_hover(glyph_group, |glyph| glyph.text_color(lit)),
                    )
                    .children(menu),
            )
    }

    /// The Hidden row under a project's other worktrees.
    fn hidden_section(
        &self,
        index: usize,
        entry: &ListingEntry<'_>,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Sidebar>,
    ) -> AnyElement {
        let state = SessionState::most_urgent(
            entry
                .hidden
                .iter()
                .filter_map(|worktree| self.worktree_tabs.get(worktree.id())?.state),
        );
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

    /// The filter's field, in a well under the header while it is up.
    fn filter_well(&self, theme: &Theme, metrics: Metrics) -> Option<impl IntoElement + use<>> {
        let filter = self.filter_field.as_ref()?;
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let well = FieldWell {
            field: filter.field.clone(),
            leading_glyph: None,
            clear_label: self
                .listing
                .is_filtering()
                .then(|| t!("sidebar-clear-filter").into()),
            clear_takes_keyboard: true,
            accessories: Vec::new(),
            text_size: metrics.secondary(),
        };
        let colors = FieldWellColors {
            fill: color(InterfaceColorKey::Fill),
            glyph: color(InterfaceColorKey::TextTertiary),
        };
        Some(
            div()
                .flex_none()
                .px(px(SIDEBAR_LIST_SIDE_INSET))
                .child(field_well("clear-filter", well, colors, metrics)),
        )
    }

    fn in_drawn_order<'a>(
        &self,
        workspace: &SavedWorkspace,
        project: &Project,
        listed: &[&'a Worktree],
        cx: &App,
    ) -> Vec<&'a Worktree> {
        let active = worktrees::active_worktrees(&self.worktree_tabs);
        let trunk = git_state::trunk_of(project.id(), cx);
        let last_commit = |worktree: &Worktree| git_state::last_commit_time_of(worktree, cx);
        worktrees::sorted_worktrees(
            workspace,
            &project_in_force(project, cx).settings,
            listed,
            &active,
            trunk,
            last_commit,
        )
    }

    /// The entry's shown or hidden worktrees in sort order, the selected one's
    /// tabs under its row; the shown ones end with the creations under way.
    fn worktree_rows(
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
        let (listed, includes_creations) = match part {
            RowPart::Shown => (&entry.worktrees, true),
            RowPart::Hidden => (&entry.hidden, false),
        };
        let row_width = self.width - 2.0 * SIDEBAR_LIST_SIDE_INSET;
        let room = badge_room(row_width, metrics, width_of);
        let branch_form = |branch: &str, is_under_name: bool, badges: f32| {
            let room = name_room(row_width, metrics, badges);
            row_branch_form(branch, is_under_name, room, metrics, width_of)
        };
        let lit = lit_worktree(cx);
        let mark_drop_target = drop_target_mark(theme, metrics);
        let showing_creation = shown_creation(cx).map(|it| it.to_path_buf());
        let mut rows = Vec::new();
        for worktree in self.in_drawn_order(workspace, project, listed, cx) {
            let id = worktree.id().clone();
            let tabs = self.worktree_tabs.get(&id).copied().unwrap_or_default();
            let is_selected = lit == Some(&id);
            let git = row_git_state(worktree, cx);
            let services = services::marks_of(worktree, cx);
            let service_words = services::words_of(worktree, cx);
            let auto_rename = worktrees::auto_rename_state(&id, cx);
            let stage = worktrees::stage_of(&id, cx).map(stage_title);
            let activities = |crowded_stop| {
                let step = worktrees::base_update_step(&id, cx);
                row_activities(stage.clone(), step, crowded_stop, auto_rename)
            };
            let activity_count = activities(None).len();
            let badges = |fit| {
                badges_width(
                    &git,
                    services,
                    tabs.terminal_count,
                    activity_count,
                    fit,
                    metrics,
                    width_of,
                )
            };
            let (fit, badges_width) = row_badge_fit(room, badges);
            let activities = activities(git.crowded_stop(fit));
            let custom_name = workspace.custom_worktree_names.get(&id).cloned();
            let branch = worktree.name();
            let merged_tooltip = merged_summary(git_state::merge_state_of(worktree, cx).as_deref())
                .filter(|_| git.shows_merged);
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
                git_summary: git.summary(),
                services: service_words.as_ref().map(|it| it.spoken.clone()),
                terminal_count: tabs.terminal_count,
            });
            let spoken_hint = match auto_rename {
                Some(worktrees::AutoRenameState::Failed(reason)) => Some(reason.clone()),
                Some(worktrees::AutoRenameState::Running) | None => None,
            };
            let spoken_value = worktrees::base_update_step(&id, cx).map(worktrees::step_words);
            let name_field = self
                .naming
                .as_ref()
                .filter(|naming| naming.worktree == id)
                .map(|naming| naming.field.clone());
            let is_being_named = name_field.is_some();
            let is_under_name = custom_name.is_some() || is_being_named;
            let name = branch_form(&branch, is_under_name, badges_width);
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
                spoken_hint,
                spoken_value,
                tab_count: tabs.terminal_count,
                is_selected,
                git,
                services,
                service_words,
                fit,
            };
            let (select, menu_id, cleared) = (id.clone(), id.clone(), id.clone());
            let (modified, asked_modified, renamed) = (id.clone(), id.clone(), id.clone());
            let rename_button = undrawn_button(
                "rename",
                t!("action-rename-spoken"),
                cx.listener(move |sidebar, _: &(), window, cx| {
                    sidebar.begin_naming(&renamed, window, cx);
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
            rows.push(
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
                .when(!is_being_named, |row| row.child(rename_button))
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
                .on_drop({
                    let id = id.clone();
                    move |dragged: &DraggedTab, _, cx| {
                        let DraggedTab(tab) = *dragged;
                        if takes_dragged_tab(dragged, &id, cx) && worktrees::require_folder(&id, cx)
                        {
                            change(cx, |store| store.move_tab_to_worktree(tab, &id));
                            turned_to_selected_worktree(cx);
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
                    .debug_selector(move || format!("pane-row {index}"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SidebarEvent::ShowPane(pane));
                    }))
                    .into_any_element()
                }));
            }
        }
        let creations = if includes_creations {
            pending_creations(project.id(), cx)
        } else {
            Vec::new()
        };
        for (folder, stage) in creations {
            let (title, has_failed) = stage_title(&stage);
            let activities = row_activities(Some((title.clone(), has_failed)), None, None, None);
            let activity_width = badges_width(
                &RowGitState::default(),
                ServiceMarks::default(),
                0,
                activities.len(),
                row_badge_fit(room, |_| 0.0).0,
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
                services: None,
                terminal_count: 0,
            });
            let look = WorktreeRowLook {
                name: branch_form(&stage.branch, false, activity_width),
                custom_name: None,
                name_field: None,
                branch: stage.branch.clone(),
                kind: t!("kind-linked"),
                state: None,
                activities,
                merged_tooltip: None,
                spoken,
                spoken_hint: None,
                spoken_value: None,
                tab_count: 0,
                is_selected: !is_detail_covered(cx) && showing_creation.as_ref() == Some(&folder),
                git: RowGitState::default(),
                services: ServiceMarks::default(),
                service_words: None,
                fit: row_badge_fit(room, |_| 0.0).0,
            };
            let selector = format!("creation-row {}", folder.display());
            rows.push(
                worktree_row(
                    SharedString::from(format!("creating-{}", folder.display())),
                    look,
                    |_| {},
                    |_, _, _| {},
                    |_, _, _| {},
                    theme,
                    metrics,
                )
                .debug_selector(move || selector)
                .on_click(move |_, _, cx| {
                    uncover_detail(cx);
                    show_creation(Some(&folder), cx);
                })
                .into_any_element(),
            );
        }
        rows
    }
}

#[derive(Clone, Copy)]
enum RowPart {
    Shown,
    Hidden,
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.draw_count += 1;
        }
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let cx: &Context<Self> = cx;
        let empty = SavedWorkspace::default();
        let workspace = saved_workspace(cx).unwrap_or(&empty);
        let entries = self.listing.entries(workspace);
        let worktrees = workspace.worktrees.len();
        let terminals: usize = self
            .worktree_tabs
            .values()
            .map(|tabs| tabs.terminal_count)
            .sum();
        let mut blocks: Vec<AnyElement> = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let mut rows = Vec::new();
            if entry.is_expanded {
                rows.extend(self.worktree_rows(
                    entry,
                    RowPart::Shown,
                    theme,
                    metrics,
                    &width_of,
                    cx,
                ));
                if entry.shows_hidden_section_row() {
                    rows.push(self.hidden_section(index, entry, theme, metrics, cx));
                }
                if entry.shows_hidden_worktrees() {
                    rows.extend(self.worktree_rows(
                        entry,
                        RowPart::Hidden,
                        theme,
                        metrics,
                        &width_of,
                        cx,
                    ));
                }
            }
            blocks.push(
                self.project_block(index, entry, rows, theme, metrics, cx)
                    .into_any_element(),
            );
        }
        let message = empty_message(!workspace.projects.is_empty(), entries.len());
        let empty_message = message.map(|message| {
            div()
                .id("empty-list-message")
                .reads_as(message.clone())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(message))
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
                    .child(self.projects_section_header(theme, metrics, cx))
                    .children(blocks),
            )
            .children(empty_message);
        let counts = t!(
            "sidebar-counts",
            worktrees = worktrees,
            terminals = terminals
        );
        let footer = panel_footer(
            color(InterfaceColorKey::Border),
            color(InterfaceColorKey::TextTertiary),
            metrics,
        )
        .id("sidebar-counts")
        .reads_as(counts.clone())
        .child(truncated_footer_text(counts));
        let menu = self.menu(theme, metrics, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.width))
            .h_full()
            .bg(color(InterfaceColorKey::Background))
            .child(self.header(theme, cx))
            .children(self.filter_well(theme, metrics))
            .child(list)
            .child(footer)
            .children(menu)
    }
}

/// The worktree whose row is lit: none while a cover or a creation stands
/// in for the selected one.
fn lit_worktree(cx: &App) -> Option<&WorktreeId> {
    if shown_creation(cx).is_some() || is_detail_covered(cx) {
        return None;
    }
    saved_workspace(cx)?.selected_worktree_id.as_ref()
}

fn row_git_state(worktree: &Worktree, cx: &App) -> RowGitState {
    let status = git_state::status_of(worktree.id(), cx);
    RowGitState {
        is_locked: worktree.is_locked,
        // A pull request's own glyph says it merged, and how.
        shows_merged: services::marks_of(worktree, cx).pull_request.is_none()
            && shows_merged_badge(git_state::merge_state_of(worktree, cx).as_deref(), status),
        stop: worktrees::update_stop(worktree.id(), cx),
        status: status.cloned(),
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

/// What the row's glyph for a stage says, and whether it failed.
fn stage_title(stage: &WorktreeStage) -> (String, bool) {
    (stage_wording(stage).0, stage.failure.is_some())
}

/// Why the host could not be reached, in ssh's or its own words.
fn say_unreachable(host: &str, reason: &str, window: &mut Window, cx: &mut App) {
    drop(show_alert(
        &t!("error-host-unreachable-title", host = host),
        reason,
        window,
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

/// Selects the worktree with its tabs in view, the board or a creation taken
/// down; `false` where its folder is refused.
pub(crate) fn show_worktree(worktree: &WorktreeId, cx: &mut App) -> bool {
    if !worktrees::require_folder(worktree, cx) {
        return false;
    }
    select_in_view(worktree, cx);
    true
}

/// `false`, the panel left as it was, where the worktree's folder is refused.
pub(crate) fn show_panel_page_of(
    worktree: &WorktreeId,
    page: FilesPanelMode,
    cx: &mut App,
) -> bool {
    let is_in_view = show_worktree(worktree, cx);
    if is_in_view {
        show_panel_page(page, cx);
    }
    is_in_view
}

/// The same for a worktree whose folder was just asked about.
pub(crate) fn select_in_view(worktree: &WorktreeId, cx: &mut App) {
    show_creation(None, cx);
    uncover_detail(cx);
    change(cx, |store| store.select_worktree(Some(worktree)));
    turned_to_selected_worktree(cx);
}

/// A field typed into in the sidebar, as the filter and a worktree's name are.
fn field_colors(theme: &Theme) -> TextFieldColors {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    TextFieldColors {
        text: color(InterfaceColorKey::Text),
        placeholder: color(InterfaceColorKey::TextTertiary),
        selection: color(InterfaceColorKey::SelectionBackground),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use multishell_core::store::WorkspaceStore;

    use super::*;
    use crate::workspace::tests::{store_with_a_project_on, store_with_one_project, window_over};

    const PROJECT: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    struct Opened {
        _folder: tempfile::TempDir,
        sidebar: Entity<Sidebar>,
        cx: VisualTestContext,
    }

    fn opened(prepare: impl FnOnce(&mut WorkspaceStore)) -> Opened {
        let (folder, mut store) = store_with_one_project();
        prepare(&mut store);
        let (mut cx, window) = window_over(store);
        let sidebar = window
            .update(&mut cx, |workspace, _, _| workspace.sidebar().clone())
            .unwrap();
        let cx = VisualTestContext::from_window(window.into(), &cx);
        cx.run_until_parked();
        Opened {
            _folder: folder,
            sidebar,
            cx,
        }
    }

    impl Opened {
        fn right_click(&mut self, selector: &'static str) -> Option<MenuRow> {
            let place = self.cx.debug_bounds(selector).unwrap().center();
            let right = MouseButton::Right;
            self.cx.simulate_mouse_down(place, right, Modifiers::none());
            self.cx.simulate_mouse_up(place, right, Modifiers::none());
            self.cx.run_until_parked();
            self.sidebar.update(&mut self.cx, |sidebar, cx| {
                cx.notify();
                sidebar.menu.take().map(|menu| menu.row)
            })
        }

        fn has_drag_after_pulling(&mut self, selector: &'static str) -> bool {
            let place = self.cx.debug_bounds(selector).unwrap().center();
            let left = MouseButton::Left;
            self.cx.simulate_mouse_down(place, left, Modifiers::none());
            self.cx
                .simulate_mouse_move(place + point(px(0.0), px(9.0)), left, Modifiers::none());
            let has_drag = self.cx.update(|_, cx| cx.has_active_drag());
            self.cx.simulate_mouse_up(place, left, Modifiers::none());
            has_drag
        }
    }

    #[test]
    fn only_a_projects_own_row_opens_its_menu_and_a_worktrees_row_opens_the_worktrees() {
        let mut opened = opened(|store| {
            store.open_tab(Path::new(PROJECT), None, None);
            store.select_worktree(Some(Path::new(PROJECT)));
            store.set_shows_all_terminals(true);
            store.set_hidden(Path::new(FEATURE), true);
        });
        opened.cx.update(|_, cx| {
            worktrees::begin_stage_for_test(
                Path::new("/repos/creating"),
                &PathBuf::from(PROJECT),
                "fix",
                worktrees::Stage::AddingWorktree,
                cx,
            );
        });
        opened.cx.run_until_parked();

        let project = MenuRow::Project(PathBuf::from(PROJECT));
        let worktree = MenuRow::Worktree(PathBuf::from(PROJECT));
        assert!(opened.right_click("project-row /repos/demo") == Some(project));
        assert!(opened.right_click("worktree-row /repos/demo") == Some(worktree));
        assert!(opened.right_click("pane-row 0").is_none());
        assert!(opened.right_click("hidden-section /repos/demo").is_none());
        assert!(opened.right_click("creation-row /repos/creating").is_none());
    }

    #[test]
    fn a_project_is_dragged_by_its_own_row_and_not_by_the_rows_under_it() {
        let mut opened = opened(|_| {});
        assert!(opened.has_drag_after_pulling("project-row /repos/demo"));
        assert!(!opened.has_drag_after_pulling("worktree-row /repos/feature"));
    }

    #[test]
    fn a_click_on_a_row_leaves_the_failed_auto_rename_on_its_badge() {
        let mut opened = opened(|_| {});
        let feature = PathBuf::from(FEATURE);
        let failed = worktrees::AutoRenameState::Failed("no reply".to_owned());
        let state = failed.clone();
        opened
            .cx
            .update(|_, cx| worktrees::set_auto_rename_state_for_test(&feature, state, cx));
        opened.cx.run_until_parked();
        let row = opened
            .cx
            .debug_bounds("worktree-row /repos/feature")
            .unwrap();

        opened
            .cx
            .simulate_click(row.origin + point(px(40.0), px(8.0)), Modifiers::none());
        opened.cx.run_until_parked();

        let (selected, state) = opened.cx.update(|_, cx| {
            let selected = saved_workspace(cx).unwrap().selected_worktree_id.clone();
            let state = worktrees::auto_rename_state(&feature, cx).cloned();
            (selected, state)
        });
        assert_eq!(selected, Some(feature));
        assert_eq!(state, Some(failed));
    }

    #[test]
    fn a_merged_branchs_badge_gives_way_to_its_pull_request_even_a_closed_one() {
        use multishell_daemon::{BranchServices, MergeEvidence, MergeState, PullRequestState};

        let mut worktree = Worktree::new(
            Path::new("/repos/feature"),
            PathBuf::from(PROJECT),
            "abc".to_owned(),
        );
        worktree.branch = Some("feature".to_owned());
        let merged = MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "main".to_owned(),
        };
        let cx = TestAppContext::single();
        cx.update(|cx| {
            git_state::hear_merge_for_test(&worktree, merged, cx);
            assert!(row_git_state(&worktree, cx).shows_merged);

            let services = BranchServices {
                pull_request: Some(services::samples::pull_request(
                    44,
                    PullRequestState::Closed,
                )),
                ..BranchServices::default()
            };
            services::hear_branch_for_test(&worktree, services, cx);

            assert!(!row_git_state(&worktree, cx).shows_merged);
        });
    }

    fn project_menu(
        host: Option<&str>,
    ) -> (
        tempfile::TempDir,
        TestAppContext,
        VisualTestContext,
        Vec<ContextMenuItem>,
    ) {
        let (folder, store) = store_with_a_project_on(host);
        let (cx, window) = window_over(store);
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let items = window
            .update(&mut visual, |workspace, _, cx| {
                workspace.sidebar().update(cx, |sidebar, cx| {
                    sidebar.project_menu_items(&PathBuf::from(PROJECT), cx)
                })
            })
            .unwrap()
            .unwrap();
        (folder, cx, visual, items)
    }

    fn labels(items: &[ContextMenuItem]) -> Vec<Option<&str>> {
        items.iter().map(ContextMenuItem::label_for_test).collect()
    }

    #[test]
    fn a_projects_menu_refreshes_and_reveals_it_where_this_machine_has_its_folder() {
        let reveal = platform::reveal_in_file_browser_label();
        let (_folder, _cx, mut visual, items) = project_menu(None);
        assert_eq!(
            labels(&items),
            [
                Some("New Worktree…"),
                Some("Refresh"),
                Some("Fetch"),
                None,
                Some("Project Settings…"),
                Some(reveal.as_str()),
                None,
                Some("Remove Project…"),
            ]
        );
        visual.update(|window, cx| items[5].click_for_test(window, cx));
        let revealed = visual.update(|_, cx| platform::revealed_paths_for_test(cx));
        assert_eq!(revealed, [PathBuf::from(PROJECT)]);

        let (_folder, _cx, _visual, remote) = project_menu(Some("build-box"));
        assert!(labels(&remote).contains(&Some("Refresh")));
        assert!(!labels(&remote).contains(&Some(reveal.as_str())));
    }
}
