//! The project column: the band under the traffic lights with New Project, the Projects header, a
//! row per project with its worktrees under it, and the counts at its foot.

mod agents_row;
mod badge_fit;
mod drag_scroll;
mod filter;
mod fitted_width;
mod helper_requests;
mod hidden_section_row;
mod listing;
mod pane_row;
mod project_block;
mod project_drag;
mod project_menu;
mod project_row;
mod row_metrics;
mod service_glyphs;
mod sidebar_width;
mod sort_menu;
mod worktree_menu;
mod worktree_rename;
mod worktree_row;
mod worktree_row_look;
mod worktree_row_width;
mod worktree_rows;

use std::collections::HashMap;

use agents_row::{AGENTS_ROW_BOTTOM_GAP, agents_row};
use drag_scroll::DragScroll;
use gpui::{
    AnyElement, Axis, Context, Entity, EventEmitter, FontWeight, IntoElement, MouseDownEvent,
    Pixels, Point, Render, Role, ScrollHandle, SharedString, Subscription, Task, WeakEntity,
    Window, div, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_core::shared::id::PaneId;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, ViewAction, context_menu, dismissing,
    menu_at_click,
};
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, glyph_button, sized_glyph_button,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::panel_footer::{panel_footer, truncated_footer_text};
use multishell_ui::components::screen_reader::ScreenReaderText;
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
use multishell_ui::text_width::line_width_in;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::agents::{self, BoardLane};
use crate::files_panel::{show_modified_files, show_panel_page_of};
use crate::handoff::recipients::HandoffRecipient;
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::tabs::{DraggedTab, OpenPanes, PaneRow};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{self, WorktreeTabs, select_or_alert};
use crate::{git_state, projects};
pub(crate) use listing::ListingState;
use listing::empty_message;
use pane_row::shows_time_in_state;
use project_drag::{DraggedProject, DraggedProjectPreview, ProjectInsertion};
use row_metrics::SIDEBAR_ROW_BUTTON_WIDTH;
use worktree_rename::WorktreeRename;
use worktree_rows::RowPart;

pub(crate) use sidebar_width::{INITIAL_SIDEBAR_WIDTH, MINIMUM_SIDEBAR_WIDTH, sidebar_width_range};
pub(crate) use sort_menu::order_name;
#[cfg(test)]
pub(crate) use worktree_row::NAME_FIELD_SELECTOR;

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
    rename: Option<WorktreeRename>,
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

#[derive(Clone, Copy, PartialEq)]
struct OpenSortMenu;

struct FilterField {
    field: Entity<TextField>,
    _heard: [Subscription; 2],
}

/// What the sidebar asks of the workspace around it.
pub(crate) enum SidebarEvent {
    /// The filter closed or a row was acted on, so the active pane gets the keyboard back.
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
    Worktree(WorktreeRowId),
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
            rename: None,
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
        self.begin_renaming(id, window, cx);
    }

    pub(crate) fn worktree_being_renamed(&self) -> Option<&WorktreeId> {
        self.rename.as_ref().map(|rename| &rename.worktree)
    }

    #[cfg(test)]
    pub(crate) fn listed_for_test(&self, cx: &gpui::App) -> Vec<WorktreeId> {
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
        is_row_kept: impl Fn(&WorktreeRowId) -> bool,
    ) {
        self.menu.take_if(|menu| match &menu.row {
            MenuRow::Project(id) => !is_project_kept(id),
            MenuRow::Worktree(row) => !is_row_kept(row),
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

    fn open_menu(&mut self, row: MenuRow, event: &MouseDownEvent, cx: &mut Context<Sidebar>) {
        self.menu = Some(RowMenu {
            row,
            position: event.position,
        });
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
                .on_click(|_, window, cx| projects::pick_and_add_project(window, cx)),
            )
    }

    fn menu(&self, theme: &Theme, metrics: Metrics, cx: &Context<Sidebar>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let items = match &menu.row {
            MenuRow::Project(id) => self.project_menu_items(id, cx)?,
            MenuRow::Worktree(row) => self.row_menu_items(&cx.entity(), row, cx)?,
        };
        Some(menu_at_click(
            menu.position,
            items,
            menu.clone(),
            |sidebar: &mut Sidebar| &mut sidebar.menu,
            theme,
            metrics,
            cx,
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

/// A field typed into in the sidebar, as the filter and a worktree's name are.
fn field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors::of(theme, InterfaceSection::ProjectsPanel)
}

#[cfg(test)]
mod tests;
