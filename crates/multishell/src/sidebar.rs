//! The project column: the band under the traffic lights with New Project, the Projects header, a
//! row per project with its worktrees under it, and the counts at its foot.

mod agents_row;
mod drag_scroll;
mod filter;
mod fitted_width;
mod helper_requests;
mod hidden_section_row;
mod listing;
mod pane_row;
mod project_drag;
mod project_menu;
mod project_row;
mod row_metrics;
mod service_glyphs;
mod sidebar_width;
mod sort_menu;
mod worktree_menu;
mod worktree_naming;
mod worktree_row;
mod worktree_row_look;

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Axis, ClickEvent, Context, DragMoveEvent, Entity, EventEmitter, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, Render, Role,
    ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::SessionState;
use multishell_git::MergeState;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, ViewAction, context_menu, dismissing,
};
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, glyph_button, sized_glyph_button,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::panel_footer::{panel_footer, truncated_footer_text};
use multishell_ui::components::pointer_exit::pointer_left_for_a_system_window;
use multishell_ui::components::row_insertion::insertion_line;
use multishell_ui::components::screen_reader::{ScreenReaderText, undrawn_button};
use multishell_ui::components::scroll_bar::{scroll_bar, under_scroll_bar};
use multishell_ui::components::text_field::{TextField, TextFieldColors};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    HEADER_GLYPH_BUTTON_GAP, HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET, SECTION_HEADER_HEIGHT,
    SIDEBAR_LIST_SIDE_INSET, SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
};
use multishell_ui::periodic_redraw::redraw_every;
use multishell_ui::picker_glyphs::picker_glyph;
use multishell_ui::text_width::{TextWidth, line_width_in};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::agents::{self, BoardLane};
use crate::alert_words::AlertWords;
use crate::alerts::show_alert;
use crate::files_panel::{show_modified_files, show_panel_page_of};
use crate::git_state::{self, shows_merged_badge};
use crate::handoff::recipients::HandoffRecipient;
use crate::hosts::{HostState, Hosts};
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::projects;
use crate::services::{self, ServiceMarks};
use crate::shared_settings::row_settings_in_force;
use crate::shared_settings::turned_to_selected_worktree;
use crate::spoken::{self, SpokenProject};
use crate::tabs::{DraggedTab, OpenPanes, PaneRow};
use crate::words::t;
use crate::workspace::uncovered_selected_worktree;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{self, WorktreeStage, WorktreeTabs, select_or_alert, stage_wording};
use agents_row::{AGENTS_ROW_BOTTOM_GAP, agents_row};
use drag_scroll::DragScroll;
use hidden_section_row::hidden_section_row;
pub(crate) use listing::ListingState;
use listing::{ListingEntry, empty_message};
use pane_row::{pane_row, shows_time_in_state};
use project_drag::{DraggedProject, DraggedProjectPreview, ProjectInsertion, drop_placement};
use project_row::{
    ClickHandler, HostLabel, ProjectRowPicture, ToggleFacts, collapsed_state, host_label,
    project_row, project_row_look, project_row_slot, toggle_area,
};
use row_metrics::SIDEBAR_ROW_BUTTON_WIDTH;
use worktree_naming::WorktreeNaming;
use worktree_row::{RowGitState, StageText, badge_room, drop_target_mark, worktree_row};
use worktree_row_look::{RowMeasure, WorktreeRowFacts, row_look};

pub(crate) use sidebar_width::{INITIAL_SIDEBAR_WIDTH, MINIMUM_SIDEBAR_WIDTH, sidebar_width_range};
pub(crate) use sort_menu::order_name;
#[cfg(test)]
pub(crate) use worktree_row::NAME_FIELD_SELECTOR;
pub(crate) use worktree_row::{git_counts, git_counts_width};

/// Below the Projects label, before the first row.
const SECTION_HEADER_BOTTOM_GAP: f32 = 2.0;
/// Above the first row, so the gap holds with or without the filter.
const LIST_TOP_GAP: f32 = 10.0;
/// Under the last row, so it never sits against the footer.
const LIST_BOTTOM_GAP: f32 = 12.0;
const LIST_SCROLL_BAR: &str = "sidebar-scroll-bar";
/// The sort glyph rests dimmer than the label beside it.
const SORT_GLYPH_OPACITY: f32 = 0.7;
/// SF Symbols' arrow.up.arrow.down at the badge size is this much wider than
/// the badge size.
const SORT_GLYPH_SCALE: f32 = 1.4;

pub(crate) struct Sidebar {
    width: f32,
    list_scroll: ScrollHandle,
    menu: Option<RowMenu>,
    sort_menu: Option<OpenSortMenu>,
    naming: Option<WorktreeNaming>,
    listing: ListingState,
    /// Up while the magnifier has opened it; closing clears its text.
    filter_field: Option<FilterField>,
    insertion: Option<ProjectInsertion>,
    /// Alive only while a project is held.
    drag_preview: WeakEntity<DraggedProjectPreview>,
    drag_scroll: DragScroll,
    /// Set by the workspace, which holds the tab areas.
    worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
    selected_rows: Vec<PaneRow>,
    board_counts: Vec<(BoardLane, usize)>,
    /// The workspace's own, for the agents a menu can send conflicts to.
    panes: Entity<OpenPanes>,
    #[cfg(test)]
    pub(crate) draw_count: usize,
    /// Runs only while a row shows a time: each redraw makes the GPU's driver
    /// take about 110 MB for a second.
    clock: Option<Task<()>>,
    _auto_renames: Subscription,
}

/// The sort glyph's menu, open.
#[derive(Clone, Copy, PartialEq)]
struct OpenSortMenu;

struct FilterField {
    field: Entity<TextField>,
    _heard: [Subscription; 2],
}

/// What the sidebar asks of the workspace around it.
pub(crate) enum SidebarEvent {
    /// The filter closed, so the keyboard goes back to the active pane.
    ReturnKeyboard,
    NewWorktree(ProjectId),
    NewRemoteProject,
    ShowPane(PaneId),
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

/// A row menu's item, which closes the menu before it acts.
fn menu_action(
    sidebar: &Entity<Sidebar>,
    label: String,
    act: ViewAction<Sidebar>,
) -> ContextMenuItem {
    let sidebar = sidebar.clone();
    ContextMenuItem::new(label, move |_, window, cx| {
        sidebar.update(cx, |sidebar, cx| {
            sidebar.menu = None;
            act(sidebar, window, cx);
            cx.notify();
        });
    })
}

impl Sidebar {
    pub(crate) fn new(panes: Entity<OpenPanes>, cx: &mut Context<Sidebar>) -> Sidebar {
        Sidebar {
            width: INITIAL_SIDEBAR_WIDTH,
            list_scroll: ScrollHandle::new(),
            menu: None,
            sort_menu: None,
            naming: None,
            listing: ListingState::default(),
            filter_field: None,
            insertion: None,
            drag_preview: WeakEntity::new_invalid(),
            drag_scroll: DragScroll::default(),
            worktree_tabs: HashMap::new(),
            selected_rows: Vec::new(),
            board_counts: Vec::new(),
            panes,
            #[cfg(test)]
            draw_count: 0,
            clock: None,
            _auto_renames: worktrees::redraw_with_auto_renames(cx),
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn row_width(&self) -> f32 {
        self.width - 2.0 * SIDEBAR_LIST_SIDE_INSET
    }

    /// Whether they differ from those it last drew.
    pub(crate) fn set_worktree_tabs(
        &mut self,
        worktree_tabs: HashMap<WorktreeId, WorktreeTabs>,
        selected_rows: Vec<PaneRow>,
        cx: &mut Context<Sidebar>,
    ) -> bool {
        let has_changed =
            self.worktree_tabs != worktree_tabs || self.selected_rows != selected_rows;
        self.worktree_tabs = worktree_tabs;
        self.selected_rows = selected_rows;
        if self.selected_rows.iter().any(shows_time_in_state) {
            self.clock
                .get_or_insert_with(|| redraw_every(agents::ELAPSED_TICK, cx));
        } else {
            self.clock = None;
        }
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

    /// A click on a worktree's row, which hands its tabs the keyboard even
    /// where it was already selected and the filter or a rename held it.
    pub(crate) fn show_worktree_row(&mut self, worktree: &WorktreeId, cx: &mut Context<Sidebar>) {
        if select_or_alert(worktree, cx) {
            cx.emit(SidebarEvent::ReturnKeyboard);
        }
    }

    /// The rows in view follow the listing, and git reads only those.
    fn listing_changed(&self, cx: &mut Context<Sidebar>) {
        git_state::set_sidebar_listing(&self.listing, cx);
        cx.notify();
    }

    /// A menu goes with its row, or it would come back with a row made again there.
    pub(crate) fn forget_rows_but(
        &mut self,
        is_project_kept: impl Fn(&ProjectId) -> bool,
        is_worktree_kept: impl Fn(&WorktreeId) -> bool,
    ) {
        self.menu.take_if(|menu| match &menu.row {
            MenuRow::Project(id) => !is_project_kept(id),
            MenuRow::Worktree(id) => !is_worktree_kept(id),
        });
        self.listing.forget_projects_but(is_project_kept);
    }

    /// Opens what hides `worktree`'s row: its Hidden section, the filter's text where it leaves
    /// the row out, and its project. Under a filter that lists the row, only for that text.
    pub(crate) fn reveal(&mut self, worktree: &WorktreeId, cx: &mut Context<Sidebar>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let Some(listed) = workspace.worktree(worktree) else {
            return;
        };
        let project = listed.project_id.clone();
        if workspace.is_hidden(listed) {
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
        if !(is_listed && self.listing.is_filtering()) {
            projects::set_expanded(&project, true, cx);
        }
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
    /// folder in none is said so in an alert.
    pub(crate) fn new_project(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("sidebar-new-project", keys = "").into()),
        });
        pointer_left_for_a_system_window(window, cx);
        cx.spawn_in(window, async move |_, cx| {
            let folder = match picked.await.map(projects::picked_folder) {
                Ok(Ok(Some(folder))) => folder,
                Ok(Err(words)) => {
                    let _closed = cx.update(|window, cx| drop(show_alert(&words, window, cx)));
                    return;
                }
                _ => return,
            };
            let Ok(adding) = cx.update(|_, cx| projects::add_project(folder.clone(), None, cx))
            else {
                return;
            };
            let Err(refusal) = adding.await else {
                return;
            };
            let _closed = cx.update(|window, cx| {
                let path = folder.display().to_string();
                let words = projects::not_added_alert(&refusal, &path, None);
                drop(show_alert(&words, window, cx));
            });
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
        let (bounds, position) = (event.bounds, event.event.position);
        // A block runs on behind the footer where the list is scrolled.
        let is_over = bounds.contains(&position) && self.list_scroll.bounds().contains(&position);
        if !is_over {
            let insertion = self.insertion.as_ref();
            if insertion.is_some_and(|it| it.project == *project) {
                self.insertion = None;
                cx.notify();
            }
            return;
        }
        let next = ProjectInsertion {
            project: project.clone(),
            placement: drop_placement(
                f32::from(position.y - bounds.top()),
                f32::from(bounds.size.height),
            ),
        };
        if self.insertion.as_ref() != Some(&next) {
            self.insertion = Some(next);
            cx.notify();
        }
    }

    pub(crate) fn is_dragging_a_project(&self) -> bool {
        self.drag_preview.upgrade().is_some()
    }

    fn drop_project(&mut self, moving: &ProjectId, anchor: &ProjectId, cx: &mut Context<Sidebar>) {
        let insertion = self.insertion.take();
        if let Some(insertion) = insertion.filter(|insertion| insertion.project == *anchor) {
            projects::move_project(moving, insertion.placement, anchor, cx);
        }
        cx.notify();
    }

    fn header(&self, theme: &Theme, cx: &Context<Sidebar>) -> impl IntoElement + use<> {
        let shortcuts = shortcuts_in_force(cx);
        let keys = keys_in_parentheses(ShortcutCommand::FilterProjects, &shortcuts);
        let filter_projects_help = t!("sidebar-filter-projects", keys = keys);
        let keys = keys_in_parentheses(ShortcutCommand::NewProject, &shortcuts);
        let new_project_help = t!("sidebar-new-project", keys = keys);
        let button = |id: &'static str, icon: Icon, label: String, is_lit: bool| {
            let mut colors = GlyphButtonColors::of(theme, InterfaceSection::ProjectsPanel);
            if is_lit {
                colors.glyph = colors.hovered_glyph;
            }
            glyph_button(id, icon, label, colors)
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
                    t!("sidebar-filter-projects", keys = ""),
                    self.filter_field.is_some(),
                )
                .with_tooltip(filter_projects_help)
                .on_click(cx.listener(|sidebar, _, window, cx| sidebar.toggle_filter(window, cx))),
            )
            .child(
                button(
                    "new-remote-project",
                    Icon::Globe,
                    t!("sidebar-new-remote-project"),
                    false,
                )
                .with_tooltip(t!("sidebar-new-remote-project"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::NewRemoteProject))),
            )
            .child(
                button(
                    "new-project",
                    Icon::FolderPlus,
                    t!("sidebar-new-project", keys = ""),
                    false,
                )
                .with_tooltip(new_project_help)
                .on_click(cx.listener(|sidebar, _, window, cx| sidebar.new_project(window, cx))),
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
        let look = project_row_look(is_missing, is_reachable);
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
            .map(|workspace| workspace.worktrees_of(&id).map(Worktree::id).collect())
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
        let settings = row_settings_in_force(project, cx);
        let facts = ToggleFacts {
            is_expanded,
            folder: project.id().display().to_string(),
            is_missing,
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

    pub(crate) fn show_modified_files_of(&mut self, id: &WorktreeId, cx: &mut Context<Sidebar>) {
        if show_modified_files(id, cx) {
            cx.emit(SidebarEvent::ReturnKeyboard);
        }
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
        let sort_size = GlyphButtonSize {
            side: SIDEBAR_ROW_BUTTON_WIDTH,
            glyph_side: metrics.badge() * SORT_GLYPH_SCALE,
            line_width: None,
        };
        let sort_colors = GlyphButtonColors {
            glyph: color(InterfaceColorKey::TextTertiary).opacity(SORT_GLYPH_OPACITY),
            ..GlyphButtonColors::of(theme, InterfaceSection::ProjectsPanel)
        };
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
                sized_glyph_button("sort-worktrees", Icon::Sort, sort_size, sort_colors)
                    .relative()
                    .h_full()
                    .role(Role::Button)
                    .aria_label(t!("sidebar-sort-worktrees"))
                    .aria_expanded(menu.is_some())
                    .with_tooltip(t!("sidebar-sort-worktrees"))
                    .on_menu_press_or_key(cx.listener(|sidebar, _, _, cx| {
                        sidebar.sort_menu = match sidebar.sort_menu {
                            Some(_) => None,
                            None => Some(OpenSortMenu),
                        };
                        cx.notify();
                    }))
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
            row_settings_in_force(project, cx),
            listed,
            &active,
            trunk,
            last_commit,
        )
    }

    /// The entry's shown or hidden worktrees in sort order, the selected one's
    /// tabs under its row.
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
            rows.push(self.row_of_worktree(workspace, worktree, is_selected, measure, theme, cx));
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
        workspace: &SavedWorkspace,
        worktree: &Worktree,
        is_selected: bool,
        measure: RowMeasure<'_>,
        theme: &Theme,
        cx: &Context<Sidebar>,
    ) -> AnyElement {
        let metrics = measure.metrics;
        let mark_drop_target = drop_target_mark(theme, metrics);
        let id = worktree.id().clone();
        let tabs = self.worktree_tabs.get(&id).copied().unwrap_or_default();
        let services = services::marks_of(worktree, cx);
        let merge_state = git_state::merge_state_of(worktree, cx);
        let name_field = self
            .naming
            .as_ref()
            .filter(|naming| naming.worktree == id)
            .map(|naming| naming.field.clone());
        let is_being_named = name_field.is_some();
        let facts = WorktreeRowFacts {
            worktree,
            custom_name: workspace.custom_worktree_names.get(&id).map(String::as_str),
            name_field,
            is_selected,
            tabs,
            git: row_git_state(worktree, services, merge_state.as_deref(), cx),
            merge_state: merge_state.as_deref(),
            services,
            service_words: services::words_of(worktree, cx),
            stage: worktrees::stage_of(&id, cx).map(stage_text),
            base_update: worktrees::base_update_step(&id, cx),
            auto_rename: worktrees::auto_rename_state(&id, cx),
        };
        let look = row_look(facts, measure);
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
                if takes_dragged_tab(dragged, &id, cx) && worktrees::require_folder(&id, cx) {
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
        .into_any_element()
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
        let ui_font_family = appearance.ui_font_family.clone();
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let list_bar = scroll_bar(
            LIST_SCROLL_BAR,
            Axis::Vertical,
            self.list_scroll.clone(),
            color(InterfaceColorKey::TextTertiary),
            window,
            cx,
        );
        let width_of = line_width_in(window, ui_font_family);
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
                .debug_selector(|| "empty-list-message".to_owned())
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
            .track_scroll(&self.list_scroll)
            .pt(px(LIST_TOP_GAP))
            .pb(px(LIST_BOTTOM_GAP))
            .px(px(SIDEBAR_LIST_SIDE_INSET))
            .on_drag_move(cx.listener(Self::scroll_under_drag::<DraggedProject>))
            .on_drag_move(cx.listener(Self::scroll_under_drag::<DraggedTab>))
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
            );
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
            // In the list it would count as content to scroll to.
            .child(under_scroll_bar(list, Some(list_bar)).children(empty_message))
            .child(footer)
            .children(menu)
    }
}

fn row_git_state(
    worktree: &Worktree,
    services: ServiceMarks,
    merge_state: Option<&MergeState>,
    cx: &App,
) -> RowGitState {
    let status = git_state::status_of(worktree.id(), cx);
    RowGitState {
        is_locked: worktree.is_locked,
        // A pull request's own glyph says it merged, and how.
        shows_merged: services.pull_request.is_none() && shows_merged_badge(merge_state, status),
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

fn stage_text(stage: &WorktreeStage) -> StageText {
    let (title, _) = stage_wording(stage);
    match stage.failure {
        Some(_) => StageText::Failed(title),
        None => StageText::Running(title),
    }
}

/// Why the host could not be reached, in ssh's or its own words.
fn say_unreachable(host: &str, reason: &str, window: &mut Window, cx: &mut App) {
    let title = t!("error-host-unreachable-title", host = host);
    let words = AlertWords::new(title, reason.to_owned());
    drop(show_alert(&words, window, cx));
}

fn takes_dragged_tab(dragged: &DraggedTab, worktree: &WorktreeId, cx: &App) -> bool {
    let DraggedTab(tab) = *dragged;
    saved_workspace(cx).is_some_and(|workspace| {
        crate::tabs::worktree_takes_dragged_tab(workspace, tab, worktree, |id| {
            worktrees::stage_of(id, cx).is_some()
        })
    })
}

/// A field typed into in the sidebar, as the filter and a worktree's name are.
fn field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::of(theme, InterfaceSection::ProjectsPanel)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, size};
    use multishell_core::shared::continuous_instant::ContinuousInstant;
    use multishell_core::store::WorkspaceStore;
    use multishell_ui::autoscroll::AUTOSCROLL_INTERVAL;
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
    use multishell_ui::nodes_for_test::SpokenNodes;

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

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

    #[gpui::test]
    fn the_sidebar_is_redrawn_by_its_clock_only_while_a_row_shows_a_time(cx: &mut TestAppContext) {
        let panes = cx.new(|_| OpenPanes::default());
        let sidebar = cx.new(|cx| Sidebar::new(panes, cx));
        let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = redraws.clone();
        let _observing =
            cx.update(|cx| cx.observe(&sidebar, move |_, _| counted.set(counted.get() + 1)));
        let idle = PaneRow {
            pane: PaneId::new(),
            number: None,
            pane_count: 1,
            title: "zsh".to_owned(),
            state: None,
            is_focused: true,
            agent: None,
            is_action: false,
            since: None,
            workers: Vec::new(),
        };
        let running = PaneRow {
            state: Some(SessionState::Running),
            since: Some(ContinuousInstant::now()),
            ..idle.clone()
        };
        let mut redraws_in_two_ticks_of = |rows: Vec<PaneRow>| {
            sidebar.update(cx, |it, cx| it.set_worktree_tabs(HashMap::new(), rows, cx));
            let before = redraws.get();
            for _ in 0..2 {
                cx.executor().advance_clock(agents::ELAPSED_TICK);
                cx.run_until_parked();
            }
            redraws.get() - before
        };

        assert_eq!(redraws_in_two_ticks_of(Vec::new()), 0);
        assert_eq!(redraws_in_two_ticks_of(vec![idle.clone()]), 0);
        assert_eq!(redraws_in_two_ticks_of(vec![idle.clone(), running]), 2);
        assert_eq!(redraws_in_two_ticks_of(vec![idle]), 0);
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

        fn drag_onto(&mut self, place: gpui::Point<gpui::Pixels>) {
            let left = MouseButton::Left;
            self.cx.simulate_mouse_move(place, left, Modifiers::none());
            self.cx.run_until_parked();
        }

        fn has_insertion(&self) -> bool {
            self.sidebar
                .read_with(&self.cx, |sidebar, _| sidebar.insertion.is_some())
        }
    }

    #[test]
    fn a_dragged_projects_line_goes_as_the_pointer_leaves_the_blocks_in_view() {
        for (window_height, up_from_the_foot) in [(600.0, 100.0), (170.0, 6.0)] {
            let mut app = opened(|_| {});
            app.cx.simulate_resize(size(px(1000.0), px(window_height)));
            app.cx.run_until_parked();
            let project = app.cx.debug_bounds("project-row /repos/demo").unwrap();
            let outside = point(px(100.0), px(window_height - up_from_the_foot));
            let feature = app.cx.debug_bounds("worktree-row /repos/feature").unwrap();
            assert_eq!(feature.bottom() > outside.y, window_height == 170.0);
            let left = MouseButton::Left;
            app.cx
                .simulate_mouse_down(project.center(), left, Modifiers::none());
            for down in [9.0, 10.0] {
                app.drag_onto(project.center() + point(px(0.0), px(down)));
            }
            assert!(app.has_insertion());

            app.drag_onto(outside);

            assert!(!app.has_insertion(), "{window_height}");
        }
    }

    const MANY: usize = 40;

    fn opened_with_many_projects() -> Opened {
        opened(|store| {
            for index in 0..MANY {
                store.add_project(Path::new(&format!("/repos/other-{index:02}")), None);
            }
        })
    }

    impl Opened {
        fn hold_the_first_project(
            &mut self,
            place: impl Fn(gpui::Bounds<Pixels>) -> Point<Pixels>,
        ) {
            let project = self.cx.debug_bounds("project-row /repos/demo").unwrap();
            let list = self.list();
            self.cx
                .simulate_mouse_down(project.center(), MouseButton::Left, Modifiers::none());
            self.drag_onto(project.center() + point(px(0.0), px(9.0)));
            self.drag_onto(place(list));
        }

        fn list(&self) -> gpui::Bounds<Pixels> {
            self.sidebar
                .read_with(&self.cx, |sidebar, _| sidebar.list_scroll.bounds())
        }

        fn scrolled_by(&self) -> f32 {
            self.sidebar.read_with(&self.cx, |sidebar, _| {
                -f32::from(sidebar.list_scroll.offset().y)
            })
        }

        fn wait_out_scroll_steps(&mut self, count: usize) {
            for _ in 0..count {
                self.cx.executor().advance_clock(AUTOSCROLL_INTERVAL);
                self.cx.run_until_parked();
            }
        }
    }

    fn at_the_foot(list: gpui::Bounds<Pixels>) -> Point<Pixels> {
        point(list.center().x, list.bottom() - px(20.0))
    }

    #[test]
    fn a_project_held_still_at_the_lists_foot_scrolls_to_the_last_one_and_drops_below_it() {
        let mut app = opened_with_many_projects();
        app.hold_the_first_project(at_the_foot);

        app.wait_out_scroll_steps(1500);

        let last = format!("project-row /repos/other-{:02}", MANY - 1);
        let last_row = app.cx.debug_bounds(last.leak()).unwrap();
        let held_at = at_the_foot(app.list());
        assert!(last_row.contains(&held_at), "{last_row:?} {held_at:?}");
        let left = MouseButton::Left;
        app.cx.simulate_mouse_up(held_at, left, Modifiers::none());
        let moved_last = app.cx.update(|_, cx| {
            let projects = &saved_workspace(cx).unwrap().projects;
            projects.last().unwrap().id().clone()
        });
        assert_eq!(moved_last, ProjectId::new(PROJECT));
    }

    #[test]
    fn a_held_project_scrolls_the_list_back_up_at_its_head() {
        let mut app = opened_with_many_projects();
        app.hold_the_first_project(at_the_foot);
        app.wait_out_scroll_steps(50);
        assert!(app.scrolled_by() > 0.0);

        let list = app.list();
        app.drag_onto(point(list.center().x, list.top() + px(2.0)));
        app.wait_out_scroll_steps(1500);

        assert_eq!(app.scrolled_by(), 0.0);
    }

    #[test]
    fn the_list_stops_scrolling_as_a_held_project_leaves_its_ends_or_is_let_go() {
        type LetGo = fn(&mut Opened);
        let to_the_middle: LetGo = |app| app.drag_onto(app.list().center());
        let off_the_side: LetGo = |app| {
            let list = app.list();
            app.drag_onto(point(list.right() + px(40.0), list.bottom() - px(20.0)));
        };
        let escaped: LetGo = |app| app.cx.simulate_keystrokes("escape");
        let dropped: LetGo = |app| {
            let place = at_the_foot(app.list());
            app.cx
                .simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
        };
        for let_go in [to_the_middle, off_the_side, escaped, dropped] {
            let mut app = opened_with_many_projects();
            app.hold_the_first_project(at_the_foot);
            app.wait_out_scroll_steps(20);
            let_go(&mut app);
            let scrolled_by = app.scrolled_by();
            assert!(scrolled_by > 0.0);

            app.wait_out_scroll_steps(20);

            assert_eq!(app.scrolled_by(), scrolled_by);
        }
    }

    #[test]
    fn a_dragged_project_is_drawn_as_its_whole_row_at_the_rows_own_size() {
        let mut app = opened(|_| {});
        let row = app.cx.debug_bounds("project-row /repos/demo").unwrap();
        let picked_up = row.center();
        app.cx
            .simulate_mouse_down(picked_up, MouseButton::Left, Modifiers::none());
        let drag_began = picked_up + point(px(0.0), px(9.0));
        app.drag_onto(drag_began);

        let by = point(px(30.0), px(40.0));
        app.drag_onto(drag_began + by);

        let dragged = app.cx.debug_bounds("dragged-project-row").unwrap();
        assert_eq!(dragged.size, row.size);
        assert_eq!(dragged.origin, row.origin + by);
    }

    #[test]
    fn a_dragged_project_moves_where_it_is_dropped_unless_escape_lets_go_of_it_first() {
        const OTHER: &str = "/repos/other";
        for (presses_escape, order) in [(false, [OTHER, PROJECT]), (true, [PROJECT, OTHER])] {
            let mut app = opened(|store| {
                store.add_project(Path::new(OTHER), None);
            });
            let from = app.cx.debug_bounds("project-row /repos/demo").unwrap();
            let onto = app.cx.debug_bounds("project-row /repos/other").unwrap();
            let below = onto.center() + point(px(0.0), px(6.0));
            let left = MouseButton::Left;
            app.cx
                .simulate_mouse_down(from.center(), left, Modifiers::none());
            for place in [from.center() + point(px(0.0), px(9.0)), below, below] {
                app.drag_onto(place);
            }

            if presses_escape {
                app.cx.simulate_keystrokes("escape");
            }
            app.drag_onto(below);
            app.cx.simulate_mouse_up(below, left, Modifiers::none());

            let projects = app.cx.update(|_, cx| {
                let projects = &saved_workspace(cx).unwrap().projects;
                projects
                    .iter()
                    .map(|it| it.id().clone())
                    .collect::<Vec<_>>()
            });
            assert_eq!(projects, order.map(ProjectId::new), "{presses_escape}");
        }
    }

    #[test]
    fn a_worktree_being_created_has_no_row_until_git_lists_it() {
        let mut opened = opened(|store| {
            store.add_project(Path::new("/repos/other"), None);
        });
        let before = opened.cx.debug_bounds("project-row /repos/other").unwrap();

        opened.cx.update(|_, cx| {
            worktrees::begin_stage_for_test(
                &WorktreeId::new("/repos/creating"),
                &ProjectId::new(PROJECT),
                "fix",
                worktrees::Stage::AddingWorktree,
                cx,
            );
        });
        opened.cx.run_until_parked();

        let after = opened.cx.debug_bounds("project-row /repos/other").unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn only_a_projects_own_row_opens_its_menu_and_a_worktrees_row_opens_the_worktrees() {
        let mut opened = opened(|store| {
            store.open_tab(&WorktreeId::new(PROJECT), None, None);
            store.select_worktree(Some(&WorktreeId::new(PROJECT)));
            store.set_shows_all_terminals(true);
            store.set_hidden(&WorktreeId::new(FEATURE), true);
        });
        opened.cx.run_until_parked();

        let project = MenuRow::Project(ProjectId::new(PROJECT));
        let worktree = MenuRow::Worktree(WorktreeId::new(PROJECT));
        assert!(opened.right_click("project-row /repos/demo") == Some(project));
        assert!(opened.right_click("worktree-row /repos/demo") == Some(worktree));
        assert!(opened.right_click("pane-row 0").is_none());
        assert!(opened.right_click("hidden-section /repos/demo").is_none());
    }

    #[test]
    fn a_menu_whose_row_went_stays_closed_though_the_row_comes_back() {
        for row in ["worktree-row /repos/feature", "project-row /repos/demo"] {
            let mut opened = opened(|_| {});
            let place = opened.cx.debug_bounds(row).unwrap().center();
            let right = MouseButton::Right;
            opened
                .cx
                .simulate_mouse_down(place, right, Modifiers::none());
            opened.cx.simulate_mouse_up(place, right, Modifiers::none());
            opened.cx.run_until_parked();
            let is_menu_up =
                |cx: &mut VisualTestContext| cx.debug_bounds("context-menu-item 0").is_some();
            assert!(is_menu_up(&mut opened.cx), "{row}");
            let listed = opened
                .cx
                .update(|_, cx| saved_workspace(cx).unwrap().worktrees.clone());
            let project = &ProjectId::new(PROJECT);

            opened.cx.update(|_, cx| {
                change(cx, |store| match row.starts_with("project") {
                    true => drop(store.remove_project(project)),
                    false => {
                        let kept = listed.iter().filter(|it| it.folder() != Path::new(FEATURE));
                        let kept = kept.cloned().collect();
                        drop(store.replace_worktrees(kept, project, &Default::default()));
                    }
                });
            });
            opened.cx.run_until_parked();
            opened.cx.update(|_, cx| {
                change(cx, |store| {
                    store.add_project(project, None);
                    store.replace_worktrees(listed, project, &Default::default());
                });
            });
            opened.cx.run_until_parked();

            assert!(opened.cx.debug_bounds(row).is_some(), "{row}");
            assert!(!is_menu_up(&mut opened.cx), "{row}");
        }
    }

    #[test]
    fn a_project_is_dragged_by_its_own_row_and_not_by_the_rows_under_it() {
        let mut opened = opened(|_| {});
        assert!(opened.has_drag_after_pulling("project-row /repos/demo"));
        assert!(!opened.has_drag_after_pulling("worktree-row /repos/feature"));
    }

    #[test]
    fn a_list_longer_than_the_sidebar_has_a_scroll_bar_that_moves_it_and_a_short_one_none() {
        let Opened {
            _folder, mut cx, ..
        } = opened(|_| {});
        let last_row_top = |cx: &mut VisualTestContext| {
            cx.debug_bounds("worktree-row /repos/feature")
                .unwrap()
                .top()
        };
        assert!(!is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut cx));

        cx.simulate_resize(size(px(900.0), px(150.0)));
        cx.run_until_parked();
        assert!(is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut cx));

        let before = last_row_top(&mut cx);
        drag_thumb_for_test(LIST_SCROLL_BAR, 200.0, &mut cx);
        assert!(last_row_top(&mut cx) < before);
    }

    #[test]
    fn a_list_with_no_projects_to_show_has_its_message_and_no_scroll_bar() {
        let mut opened = opened(|_| {});
        opened.sidebar.update(&mut opened.cx, |sidebar, cx| {
            sidebar
                .listing
                .set_filter_text("no such project".to_owned());
            cx.notify();
        });
        opened.cx.run_until_parked();

        assert!(opened.cx.debug_bounds("empty-list-message").is_some());
        assert!(!is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut opened.cx));
    }

    #[test]
    fn a_click_on_a_row_leaves_the_failed_auto_rename_on_its_badge() {
        let mut opened = opened(|_| {});
        let feature = WorktreeId::new(FEATURE);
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
        assert_eq!(selected, Some(WorktreeId::new(&feature)));
        assert_eq!(state, Some(failed));
    }

    #[test]
    fn a_merged_row_reads_out_where_it_landed_without_the_tooltips_advice() {
        use std::collections::BTreeSet;

        use multishell_git::MergeEvidence;

        let mut feature = Worktree::new(
            Path::new(FEATURE),
            ProjectId::new(PROJECT),
            "abc".to_owned(),
        );
        feature.branch = Some("feature".to_owned());
        let listed = vec![feature.clone()];
        let mut opened = opened(|store| {
            store.replace_worktrees(listed, &ProjectId::new(PROJECT), &BTreeSet::new());
        });
        let merged = MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "origin/main".to_owned(),
        };
        opened
            .cx
            .update(|_, cx| git_state::hear_merge_for_test(&feature, merged, cx));
        opened.sidebar.update(&mut opened.cx, |_, cx| cx.notify());

        let spoken = SpokenNodes::of(&mut opened.cx);

        let rows = spoken.labels("Button");
        let row = rows.iter().find(|it| it.contains("Merged into")).unwrap();
        assert!(row.ends_with(", Merged into origin/main"), "{row}");
    }

    #[test]
    fn a_merged_branchs_badge_gives_way_to_its_pull_request_even_a_closed_one() {
        use multishell_git::MergeEvidence;
        use multishell_services::{BranchServices, PullRequestState};

        let mut worktree = Worktree::new(
            Path::new("/repos/feature"),
            ProjectId::new(PROJECT),
            "abc".to_owned(),
        );
        worktree.branch = Some("feature".to_owned());
        let merged = MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "main".to_owned(),
        };
        let shows_merged = |cx: &App| {
            let services = services::marks_of(&worktree, cx);
            let merge_state = git_state::merge_state_of(&worktree, cx);
            row_git_state(&worktree, services, merge_state.as_deref(), cx).shows_merged
        };
        let cx = TestAppContext::single();
        cx.update(|cx| {
            git_state::hear_merge_for_test(&worktree, merged, cx);
            assert!(shows_merged(cx));

            let services = BranchServices {
                pull_request: Some(services::samples::pull_request(
                    44,
                    PullRequestState::Closed,
                )),
                ..BranchServices::default()
            };
            services::hear_branch_for_test(&worktree, services, cx);

            assert!(!shows_merged(cx));
        });
    }
}
