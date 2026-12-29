//! The workspace window's root: the sidebar, the selected worktree's header over its tabs, the
//! Files panel, and what may cover them.

mod clicked_files;
mod file_opening;
mod file_tab_showing;
mod header_buttons;
mod looks;
mod no_selection_placeholder;
mod panel_edges;
pub(crate) mod panel_widths;
mod play_button;
mod sheets;
mod side_columns;
mod switcher;
#[cfg(test)]
pub(crate) mod tests;
mod worktree_header;

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Div, DragMoveEvent, Entity, FocusHandle, Focusable,
    ModifiersChangedEvent, Pixels, StyleRefinement, Subscription, Window, WindowHandle, div,
    prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::tabs::{TabId, TabRef};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::PaneId;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::SessionState;
use multishell_platform::is_keyboard_navigation_on;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::activating_click::keeps_activating_clicks;
use multishell_ui::components::kept_drawing::KeptDrawing;
use multishell_ui::components::sheet::{sheet_layer, sheet_theme};
use multishell_ui::components::tab_stepping::{self, REST_KEY_CONTEXT};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::key_binding::is_escape_alone;
use multishell_ui::metrics::HAIRLINE_THICKNESS;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use crate::agent_launch::{open_default_tab, opens_tab_once_selected};
use crate::agents::{self, AgentBoard, AgentBoardEvent, AgentBoardView, BoardLane, board_cards};
use crate::app::log_failure;
use crate::debug_info::{DebugInfoView, SidebarQuickStats};
use crate::debug_tools::{DebugToolsSwitch, are_debug_tools_on, note_window_draw};
use crate::detail_cover::{DetailCover, ShownCover, is_detail_covered, shown_cover};
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::alert_in_main_window;
use crate::dialogs::presentations::PresentationKind;
use crate::dialogs::questions::QuestionHold;
use crate::files_panel::{FilesPanel, FilesPanelEvent, INITIAL_PANEL_WIDTH, PanelPage};
use crate::git_state::GitState;
use crate::hosts::Hosts;
use crate::projects::pick_and_add_project;
use crate::quick_switcher::{QuickSwitcher, SwitcherScope, note_selected};
use crate::quitting::request_quit;
use crate::shared_settings::SharedSettings;
use crate::sidebar::{INITIAL_SIDEBAR_WIDTH, Sidebar, SidebarEvent};
use crate::spare_buffers::SpareBuffers;
use crate::tabs::{OpenPanes, SessionLost, TabArea, TabPosition};
use crate::themes::follow_theme;
use crate::unlisted::forget_unlisted;
use crate::workspace_state::{
    WorkspaceState, is_worktree_listed, listed_worktree, saved_workspace, selected_worktree_id,
    yields_to_running_copy,
};
use crate::worktrees::{
    NewWorktreeSheet, WorktreeStages, WorktreeTabs, folder_refusal, has_stage, owe_first_tab,
    select_in_view_and, stage_of, stage_view, tabs_by_worktree, take_owed_first_tab,
};
use crate::{menus, notifications};
pub(crate) use clicked_files::{ClickedFile, open_clicked_file};
pub(crate) use file_opening::{open_file_in_tab, open_file_tab_for_helper, path_of_tab_showing};
#[cfg(test)]
pub(crate) use looks::set_app_in_front_for_test;
use looks::tell_looks;
pub(crate) use looks::{
    WindowLooks, always_read_as_in_front, is_looked_at, is_window_visible, reads_as_in_front,
    reads_shown_tabs, settings_came_or_left,
};
use panel_edges::{EdgeDrag, ResizedEdge, edge_line, panel_edge};
use panel_widths::{PanelEdge, saved_width, widths_file};
#[cfg(test)]
pub(crate) use play_button::PLAY_BUTTON;
pub(crate) use sheets::{SheetClosed, ask_before_pasting};
use side_columns::SideColumnWidths;
#[cfg(test)]
pub(crate) use side_columns::dragged_width;
use worktree_header::{HeaderContent, worktree_in_header};

/// What asking for a tab, pane or worktree came to.
#[derive(Debug, PartialEq)]
#[must_use = "its caller says why a folder was refused, in an alert or to the helper"]
pub(crate) enum Shown {
    InView,
    Gone,
    /// Its worktree's folder is missing or not answering.
    FolderRefused(AlertWords),
}

impl Shown {
    pub(crate) fn alert_if_refused(self, cx: &mut App) {
        if let Shown::FolderRefused(words) = self {
            alert_in_main_window(&words, cx);
        }
    }
}

/// Where a pane the helper names is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PanePlace {
    Nowhere,
    /// In a tab that is not shown, so nothing draws it.
    OffScreen,
    /// Shown, at these bounds in the window, once it has drawn.
    Shown(Option<Bounds<Pixels>>),
}

/// The window's root: the sidebar, the selected worktree's header over its
/// tab area, and the Files panel, each panel's edge draggable.
pub(crate) struct Workspace {
    spare_buffers: SpareBuffers,
    sidebar: Entity<Sidebar>,
    quick_stats: Entity<SidebarQuickStats>,
    /// Each worktree's tab area, made when it is first selected or asked for,
    /// which starts its shells, and dropped when it leaves the store.
    tab_areas: HashMap<WorktreeId, Entity<TabArea>>,
    panes: Entity<OpenPanes>,
    /// Built on each change of a pane or the store, drawn only while shown,
    /// since the Dock badge and the sidebar's counts read it either way.
    board: Entity<AgentBoardView>,
    /// Only while it is up, so it opens on its first range each time.
    debug_info: Option<Entity<DebugInfoView>>,
    header: KeptDrawing<Workspace, Option<HeaderContent>>,
    /// Whether the last draw gave every control a tab stop.
    had_keyboard_navigation: bool,
    /// The worktree whose menu is open under the header's button.
    header_menu: Option<WorktreeId>,
    play_menu: Option<WorktreeId>,
    /// The worktree whose area last took the keyboard.
    focused_worktree: Option<WorktreeId>,
    /// The worktree last told to its host as looked at, with that host.
    seen_worktree: Option<(Option<String>, WorktreeId)>,
    /// The pane last told it is looked at.
    seen_pane: Option<PaneId>,
    sheet: Option<Sheet>,
    quick_switcher: Option<(Entity<QuickSwitcher>, Subscription)>,
    files_panel: Entity<FilesPanel>,
    _sidebar_events: Subscription,
    _board_events: Subscription,
    _files_panel_events: Subscription,
    _settling: [Subscription; 4],
    _drag_escapes: Subscription,
    /// Has the keyboard once a control reached by Tab goes, with none round it.
    keyboard_rest: FocusHandle,
    _control_gone: Subscription,
    /// Not clamped: a window narrowed and widened again gets it back.
    sidebar_width: f32,
    files_panel_width: f32,
    edge_drag: Option<EdgeDrag>,
}

/// A form or a question over the whole window.
struct Sheet {
    title: String,
    view: AnyView,
    kind: PresentationKind,
    _events: Subscription,
    /// Only a sheet that asks: no other question is raised while it is up.
    _question: Option<QuestionHold>,
}

impl Workspace {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Workspace {
        follow_theme(window, cx);
        let panes = cx.new(|_| OpenPanes::default());
        let sidebar = cx.new(|cx| Sidebar::new(panes.clone(), cx));
        let sidebar_events = cx.subscribe_in(&sidebar, window, Workspace::hear_sidebar);
        cx.observe(&panes, |workspace, _, cx| {
            workspace.update_board(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&panes, window, Workspace::reopen_lost_pane)
            .detach();
        let files_panel = cx.new(|cx| FilesPanel::new(panes.clone(), window, cx));
        let files_panel_events = cx.subscribe_in(&files_panel, window, Workspace::hear_files_panel);
        let board = cx.new(|cx| AgentBoardView::new(sidebar.clone(), cx));
        let board_events = cx.subscribe(&board, Workspace::hear_board);
        // A card's git counts are read when the board is built.
        cx.observe_global::<GitState>(|workspace, cx| workspace.update_board(cx))
            .detach();
        cx.default_global::<ShownCover>();
        let cover_changes = cx.observe_global_in::<ShownCover>(window, Workspace::cover_changed);
        cx.observe_global::<DebugToolsSwitch>(|_, cx| cx.notify())
            .detach();
        tell_looks(window, cx);
        cx.observe_window_activation(window, Workspace::follow_looks)
            .detach();
        cx.observe_window_visibility(window, |workspace, _, window, cx| {
            workspace.follow_looks(window, cx);
        })
        .detach();
        // Settled on each change, not each frame: an unattended macOS window is
        // hidden and draws only for a screenshot, where Xvfb's draws every frame.
        let saved_changes =
            cx.observe_global_in::<WorkspaceState>(window, Workspace::follow_saved_workspace);
        let stage_changes = cx.observe_global_in::<WorktreeStages>(window, Workspace::settle);
        let file_changes =
            cx.observe_global_in::<SharedSettings>(window, Workspace::settle_trust_question);
        cx.defer_in(window, Workspace::settle);
        // A window covered by another draws nothing, and its menus still change.
        let itself = cx.entity();
        cx.observe_in(&itself, window, |workspace, _, window, cx| {
            menus::follow(workspace, window, cx);
        })
        .detach();
        let drag_escapes = Workspace::end_drags_on_escape(window, cx);
        let control_gone = cx.on_focus_lost(window, Workspace::rest_keyboard);
        // Left open until the quit, so a Cancel still has its window.
        let closed = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let has_sheet = closed.read_with(cx, |workspace, _| workspace.is_sheet_up());
            if !has_sheet.unwrap_or(false) {
                request_quit(cx);
            }
            false
        });
        // The sidebar keeps its last drawing, and reads what this view was told of.
        cx.observe_self(|workspace, cx| workspace.sidebar.update(cx, |_, cx| cx.notify()))
            .detach();
        Workspace {
            spare_buffers: SpareBuffers::default(),
            sidebar,
            quick_stats: cx.new(SidebarQuickStats::new),
            tab_areas: HashMap::new(),
            panes,
            board,
            debug_info: None,
            header: KeptDrawing::default(),
            had_keyboard_navigation: is_keyboard_navigation_on(),
            header_menu: None,
            play_menu: None,
            focused_worktree: None,
            seen_worktree: None,
            seen_pane: None,
            sheet: None,
            quick_switcher: None,
            files_panel,
            _sidebar_events: sidebar_events,
            _board_events: board_events,
            _files_panel_events: files_panel_events,
            _settling: [saved_changes, stage_changes, cover_changes, file_changes],
            _drag_escapes: drag_escapes,
            keyboard_rest: cx.focus_handle(),
            _control_gone: control_gone,
            sidebar_width: widths_file(cx)
                .and_then(|file| saved_width(&file, PanelEdge::Sidebar))
                .unwrap_or(INITIAL_SIDEBAR_WIDTH),
            files_panel_width: widths_file(cx)
                .and_then(|file| saved_width(&file, PanelEdge::FilesPanel))
                .unwrap_or(INITIAL_PANEL_WIDTH),
            edge_drag: None,
        }
    }

    fn hear_sidebar(
        &mut self,
        _: &Entity<Sidebar>,
        event: &SidebarEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match event {
            SidebarEvent::NewWorktree(project) => {
                self.open_new_worktree_sheet(Some(project.clone()), window, cx);
            }
            SidebarEvent::NewRemoteProject => {
                self.open_remote_project_sheet(window, cx);
            }
            SidebarEvent::ShowPane(pane) => {
                self.show_pane(*pane, cx).alert_if_refused(cx);
            }
            SidebarEvent::ClearWorktreeState(worktree) => {
                self.clear_worktree_state(worktree, cx);
            }
            SidebarEvent::SendConflicts(recipient) => {
                self.send_conflicts(recipient.clone(), window, cx);
            }
            SidebarEvent::ReturnKeyboard => self.return_keyboard(window, cx),
        }
    }

    fn hear_files_panel(
        &mut self,
        _: &Entity<FilesPanel>,
        event: &FilesPanelEvent,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match event {
            FilesPanelEvent::OpenFile(opening) if opening.page == PanelPage::Changes => {
                self.show_all_changes_at(&opening.worktree, &opening.path, window, cx);
            }
            FilesPanelEvent::OpenFile(opening) => {
                self.open_file(opening.clone(), window, cx).detach();
            }
            FilesPanelEvent::ShowComment { worktree, comment } => {
                self.show_review_comment(worktree, *comment, window, cx);
            }
            FilesPanelEvent::ShowAllChanges(worktree) => {
                self.show_all_changes(worktree, window, cx);
            }
            FilesPanelEvent::SendReview(recipient) => {
                self.send_review_from_page(recipient.clone(), window, cx);
            }
            FilesPanelEvent::SendPullRequestFeedback(recipient) => {
                self.send_pull_request_feedback_from_page(recipient.clone(), window, cx);
            }
            FilesPanelEvent::SendCiFailures(recipient) => {
                self.send_ci_failures_from_page(recipient.clone(), window, cx);
            }
        }
    }

    fn hear_board(
        &mut self,
        _: Entity<AgentBoardView>,
        event: &AgentBoardEvent,
        cx: &mut Context<Workspace>,
    ) {
        match event {
            AgentBoardEvent::ShowPane(pane) => {
                self.show_pane(*pane, cx).alert_if_refused(cx);
            }
            AgentBoardEvent::ClearPaneState(pane) => {
                if let Some(pane) = self.panes.read(cx).pane(*pane) {
                    pane.read(cx).clear_state(cx);
                }
            }
        }
    }

    /// Escape while a tab or project is held puts it back, and never reaches the
    /// program.
    fn end_drags_on_escape(window: &Window, cx: &mut Context<Workspace>) -> Subscription {
        let own_window = window.window_handle();
        let workspace = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            if !is_escape_alone(&event.keystroke) || window.window_handle() != own_window {
                return;
            }
            let is_dragging = workspace.read_with(cx, |workspace, cx| {
                let area = workspace.tab_area_in_view(cx);
                area.is_some_and(|area| area.read(cx).is_dragging_a_tab(cx))
                    || workspace.sidebar.read(cx).is_dragging_a_project()
            });
            if is_dragging.unwrap_or(false) {
                cx.stop_active_drag(window);
                cx.stop_propagation();
            }
        })
    }

    /// To the view round what had it, where Tab is heard in that view.
    fn rest_keyboard(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if !is_keyboard_navigation_on() || self.sheet.is_some() || self.quick_switcher.is_some() {
            return;
        }
        if let Some(around) = window.focus_lost_restore_target(cx) {
            tab_stepping::rest_keyboard_on(&around, window, cx);
        }
        if !tab_stepping::is_focus_within(tab_stepping::KEY_CONTEXT, window) {
            tab_stepping::rest_keyboard_on(&self.keyboard_rest, window, cx);
        }
    }

    pub(crate) fn sidebar(&self) -> &Entity<Sidebar> {
        &self.sidebar
    }

    pub(crate) fn files_panel(&self) -> &Entity<FilesPanel> {
        &self.files_panel
    }

    pub(crate) fn panes(&self) -> &Entity<OpenPanes> {
        &self.panes
    }

    pub(crate) fn tab_areas(&self) -> impl Iterator<Item = (&WorktreeId, &Entity<TabArea>)> {
        self.tab_areas.iter()
    }

    /// `None` for a worktree whose area is not made yet.
    pub(crate) fn made_tab_area(&self, worktree: &WorktreeId) -> Option<&Entity<TabArea>> {
        self.tab_areas.get(worktree)
    }

    /// The worktree's area, which starts the shells of its tabs; `None` for
    /// a worktree not in the store.
    pub(crate) fn tab_area_of(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<TabArea>> {
        if let Some(area) = self.tab_areas.get(worktree) {
            return Some(area.clone());
        }
        listed_worktree(worktree, cx)?;
        let panes = self.panes.clone();
        let area = cx.new(|cx| {
            let mut area = TabArea::new(worktree.clone(), panes, cx);
            area.settle_file_views(cx);
            area
        });
        cx.observe(&area, |workspace, _, cx| {
            workspace.settle_shown_file(cx);
            cx.notify();
        })
        .detach();
        self.tab_areas.insert(worktree.clone(), area.clone());
        Some(area)
    }

    /// Selects the tab's worktree and shows the tab there.
    pub(crate) fn show_tab(&mut self, tab: TabId, cx: &mut Context<Workspace>) -> Shown {
        let worktree = saved_workspace(cx)
            .and_then(|workspace| workspace.tab_ref(tab))
            .map(|tab| tab.worktree_id().clone());
        let Some(worktree) = worktree else {
            return Shown::Gone;
        };
        let activate = |store: &mut WorkspaceStore| {
            store.activate_tab(tab);
        };
        self.turn_to(&worktree, activate, cx)
    }

    /// Selects the pane's worktree and hands it the keyboard there.
    pub(crate) fn show_pane(&mut self, pane: PaneId, cx: &mut Context<Workspace>) -> Shown {
        let worktree = saved_workspace(cx)
            .and_then(|workspace| workspace.tab_owning(pane))
            .map(|tab| tab.worktree_id.clone());
        let Some(worktree) = worktree else {
            return Shown::Gone;
        };
        let focus = |store: &mut WorkspaceStore| {
            store.focus_session(pane);
        };
        self.turn_to(&worktree, focus, cx)
    }

    /// Selects the worktree, as from a banner about it.
    pub(crate) fn show_worktree(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Shown {
        if !is_worktree_listed(worktree, cx) {
            return Shown::Gone;
        }
        let shown = self.turn_to(worktree, |_| {}, cx);
        if shown == Shown::InView {
            owe_first_tab(worktree, cx);
        }
        shown
    }

    /// Its folder allowing, `then` in the one change that selects it.
    fn turn_to(
        &mut self,
        worktree: &WorktreeId,
        then: impl FnOnce(&mut WorkspaceStore),
        cx: &mut Context<Workspace>,
    ) -> Shown {
        if let Some(words) = folder_refusal(worktree, cx) {
            return Shown::FolderRefused(words);
        }
        self.tab_area_of(worktree, cx);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(worktree, cx));
        self.dismiss_quick_switcher(cx);
        select_in_view_and(worktree, then, cx);
        // Selected already, it would leave the keyboard in the field that has it.
        self.focused_worktree = None;
        Shown::InView
    }

    /// What `worktrees list` and the sidebar read of each worktree's tabs:
    /// its terminals, and the most urgent state of those running.
    pub(crate) fn worktree_tabs(&self, cx: &App) -> HashMap<WorktreeId, WorktreeTabs> {
        let Some(workspace) = saved_workspace(cx) else {
            return HashMap::new();
        };
        let panes = self.panes.read(cx);
        let in_view = uncovered_selected_worktree(cx);
        tabs_by_worktree(workspace, in_view, |worktree, sessions| {
            let pane_states = panes.states_of(sessions.iter().copied());
            SessionState::most_urgent(pane_states.chain(agents::worktree_state(worktree, cx)))
        })
    }

    /// The selected worktree's area takes the keyboard back.
    pub(crate) fn return_keyboard(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.focused_worktree = None;
        self.focus_selected(window, cx);
    }

    /// The kept sidebar, header and strips would hold their tab stops as they were, and macOS
    /// says nothing of the change.
    fn follow_keyboard_navigation(&mut self, cx: &mut Context<Workspace>) {
        let has_keyboard_navigation = is_keyboard_navigation_on();
        if has_keyboard_navigation != self.had_keyboard_navigation {
            self.had_keyboard_navigation = has_keyboard_navigation;
            cx.defer(App::refresh_windows);
        }
    }

    /// The tabs a menu command acts on, even with a sheet over them.
    pub(crate) fn tab_area_in_view(&self, cx: &App) -> Option<&Entity<TabArea>> {
        self.tab_areas.get(worktree_in_view(cx)?)
    }

    /// A menu's command for this window, wherever the keyboard is.
    pub(crate) fn run_menu_command(
        &mut self,
        command: ShortcutCommand,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match command {
            ShortcutCommand::FilterProjects => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.filter_projects(window, cx)),
            ShortcutCommand::NewProject => pick_and_add_project(window, cx),
            ShortcutCommand::NewWorktree => {
                self.open_new_worktree_sheet(project_in_view_or_only(cx), window, cx);
            }
            ShortcutCommand::QuickSwitcher => {
                self.toggle_quick_switcher(SwitcherScope::All, window, cx);
            }
            ShortcutCommand::QuickSwitcherCommands => {
                self.toggle_quick_switcher(SwitcherScope::Commands, window, cx);
            }
            command => {
                if let Some(area) = self.tab_area_in_view(cx).cloned() {
                    area.update(cx, |area, cx| area.run_menu_command(command, window, cx));
                }
            }
        }
    }

    /// Cmd+1 to Cmd+9, which no menu lists.
    pub(crate) fn show_tab_at(
        &mut self,
        position: TabPosition,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.is_held_by_dialog(window, cx) {
            return;
        }
        if let Some(area) = self.tab_area_in_view(cx).cloned() {
            area.update(cx, |area, cx| {
                area.show_tab_at(position, cx);
                area.take_keyboard(window, cx);
            });
        }
    }

    fn follow_saved_workspace(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.settle(window, cx);
        forget_unlisted(cx);
    }

    /// Brings the areas, panes and keyboard in line with the saved workspace.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let selected = selected_worktree_id(cx).cloned();
        note_selected(selected.as_ref(), cx);
        self.settle_tab_areas(cx);
        self.settle_shown_file(cx);
        self.settle_panes(window, cx);
        self.settle_trust_question(window, cx);
        self.focus_selected(window, cx);
        self.update_board(cx);
        if let Some(workspace) = saved_workspace(cx) {
            let rows: HashSet<_> = workspace.worktrees.iter().map(Worktree::row_id).collect();
            let projects = workspace.project_ids();
            self.sidebar.update(cx, |sidebar, _| {
                sidebar.forget_rows_but(
                    |project| projects.contains(project),
                    |row| rows.contains(row),
                );
            });
        }
        notifications::withdraw_gone(cx);
        notifications::withdraw_in_view(cx);
        cx.notify();
    }

    /// The Files panel marks the file whose tab is in front of the selected
    /// worktree's focused group, or the file an All changes tab there lights.
    fn settle_shown_file(&mut self, cx: &mut Context<Workspace>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let Some(worktree) = workspace.selected_worktree_id.clone() else {
            return;
        };
        let area = self.tab_areas.get(&worktree);
        let path = workspace
            .focused_group(&worktree)
            .and_then(|group| group.shown_tab_id)
            .and_then(|id| workspace.tab_ref(id))
            .and_then(|tab| match tab {
                TabRef::File(tab) => Some(tab.path.clone()),
                TabRef::AllChanges(tab) => {
                    let view = area?.read(cx).all_changes_tab(tab.id)?;
                    view.read(cx).lit_file().map(str::to_owned)
                }
                TabRef::Terminal(_) => None,
            });
        self.files_panel
            .update(cx, |panel, cx| panel.set_shown_file(worktree, path, cx));
    }

    /// A cover takes the keyboard from the panes, which tells each shell it is no
    /// longer seen; taken down, the selected worktree has it back.
    fn cover_changed(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let cover = shown_cover(cx);
        let closed_debug_info = match cover {
            Some(DetailCover::DebugInfo) => None,
            _ => self.debug_info.take(),
        };
        match cover {
            Some(DetailCover::AgentsDashboard) => {
                window.focus(&self.board.focus_handle(cx), cx);
            }
            Some(DetailCover::DebugInfo) => {
                let debug_info = cx.new(DebugInfoView::new);
                window.focus(&debug_info.focus_handle(cx), cx);
                self.debug_info = Some(debug_info);
            }
            None => {
                let is_cover_focused = self.board.focus_handle(cx).contains_focused(window, cx)
                    || closed_debug_info
                        .is_some_and(|it| it.focus_handle(cx).contains_focused(window, cx));
                if is_cover_focused {
                    window.blur(cx);
                }
                self.return_keyboard(window, cx);
            }
        }
        notifications::withdraw_in_view(cx);
        cx.notify();
    }

    /// The sidebar over the quick stats. It keeps its last drawing while nothing in
    /// it changed, so a sample each second draws the quick stats alone.
    fn sidebar_column(
        &self,
        has_new_rows: bool,
        width: f32,
        window: &Window,
        cx: &Context<Workspace>,
    ) -> Div {
        let theme = cx.global::<Appearance>().theme;
        let sidebar = self.sidebar.clone();
        // GPUI leaves a cached view's nodes out of the tree a screen reader is read.
        let sidebar = if has_new_rows || window.is_a11y_active() {
            div().flex_1().min_h_0().child(sidebar).into_any_element()
        } else {
            let filling = StyleRefinement::default().w_full().flex_1().min_h_0();
            sidebar.cached(filling).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(theme.interface_color(
                InterfaceColorKey::Background,
                InterfaceSection::ProjectsPanel,
            ))
            .child(sidebar)
            .when(are_debug_tools_on(cx), |column| {
                column.child(self.quick_stats.clone())
            })
    }

    #[cfg(test)]
    pub(crate) fn debug_info_for_test(&self) -> Option<Entity<DebugInfoView>> {
        self.debug_info.clone()
    }

    fn drawn_cover(&self, cover: DetailCover) -> Option<AnyView> {
        match cover {
            DetailCover::AgentsDashboard => Some(self.board.clone().into()),
            DetailCover::DebugInfo => self.debug_info.clone().map(AnyView::from),
        }
    }

    /// The board's cards, the sidebar's counts and the Dock's badge, from
    /// the panes as they are now.
    fn update_board(&mut self, cx: &mut Context<Workspace>) {
        let board = self.agent_board(cx);
        notifications::show_badge_count(board.count(BoardLane::Waiting), cx);
        let counts = board.sidebar_counts();
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_board_counts(counts, cx));
        self.board.update(cx, |view, cx| {
            view.set_board(board);
            cx.notify();
        });
    }

    /// What `board list` prints: the board as it would be drawn.
    pub(crate) fn agent_board(&self, cx: &App) -> AgentBoard {
        let shows_all_terminals = saved_workspace(cx).is_some_and(|it| it.shows_all_terminals);
        AgentBoard::new(board_cards(self.panes.read(cx), cx), shows_all_terminals)
    }

    /// Makes the selected worktree's area, with the first tab a turn to it owes where the
    /// settings say so and it has none, and drops the areas of worktrees gone.
    fn settle_tab_areas(&mut self, cx: &mut Context<Workspace>) {
        let owed = take_owed_first_tab(cx);
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        self.tab_areas
            .retain(|id, _| workspace.worktree(id).is_some());
        let selected = workspace.selected_worktree().map(|it| it.id());
        let Some(id) = selected.filter(|id| !has_stage(id, cx)).cloned() else {
            return;
        };
        let opens_first_tab = owed.as_ref() == Some(&id) && opens_tab_once_selected(&id, cx);
        self.tab_area_of(&id, cx);
        if opens_first_tab {
            open_default_tab(&id, cx);
        }
    }

    /// As the window settles once the store changes, for a request that must hear
    /// now what opening them alerts.
    pub(crate) fn open_panes_now(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.settle_tab_areas(cx);
        self.settle_panes(window, cx);
    }

    /// A pane for each session of every worktree with an area.
    fn settle_panes(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let warm: HashSet<&WorktreeId> = match yields_to_running_copy(cx) {
            true => HashSet::new(),
            false => self.tab_areas.keys().collect(),
        };
        let Some((saved, launches)) = self.panes.read(cx).wanted(workspace, &warm) else {
            return;
        };
        self.panes.update(cx, |panes, cx| {
            panes.reconcile(&saved, launches, window, cx);
        });
    }

    fn reopen_lost_pane(
        &mut self,
        panes: &Entity<OpenPanes>,
        &SessionLost(id): &SessionLost,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let focus_of = |cx: &App| Some(panes.read(cx).pane(id)?.focus_handle(cx));
        let had_keyboard = focus_of(cx).is_some_and(|it| it.is_focused(window));
        panes.update(cx, |panes, cx| panes.let_go_of_lost_pane(id, cx));
        self.settle_panes(window, cx);
        if had_keyboard && let Some(reopened) = focus_of(cx) {
            window.focus(&reopened, cx);
        }
    }

    fn focus_selected(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.sheet.is_some() || self.quick_switcher.is_some() || is_detail_covered(cx) {
            return;
        }
        let selected = selected_worktree_id(cx).cloned();
        if selected.is_some() && worktree_in_view(cx).is_none() {
            for area in self.tab_areas.values() {
                area.update(cx, |area, cx| area.give_up_keyboard(window, cx));
            }
            self.focused_worktree = selected;
            return;
        }
        if selected == self.focused_worktree {
            return;
        }
        if let Some(area) = selected.as_ref().and_then(|id| self.tab_areas.get(id)) {
            window.focus(&area.focus_handle(cx), cx);
            self.focused_worktree = selected;
        }
    }

    /// Where a pane is drawn: only in a group's shown tab, in the worktree
    /// whose tabs the detail shows, else its last bounds are stale.
    pub(crate) fn place_of_pane(&self, pane: PaneId, cx: &App) -> PanePlace {
        let Some(workspace) = saved_workspace(cx) else {
            return PanePlace::Nowhere;
        };
        let Some(tab) = workspace.tab_owning(pane) else {
            return PanePlace::Nowhere;
        };
        let is_drawn = worktree_in_view(cx) == Some(&tab.worktree_id)
            && workspace.is_shown_in_group(tab.id, tab.group_id);
        match self.panes.read(cx).pane(pane) {
            Some(open) if is_drawn => PanePlace::Shown(open.read(cx).drawn_bounds()),
            _ => PanePlace::OffScreen,
        }
    }

    /// A stage under way or failed stands in for the tabs until it ends, and
    /// a placeholder where nothing is selected.
    fn detail_body(&self, window: &mut Window, cx: &mut Context<Workspace>) -> Option<AnyElement> {
        let theme = cx.global::<Appearance>().theme;
        let selected = selected_worktree_id(cx).cloned();
        let Some(shown) = selected else {
            return Some(no_selection_placeholder::render(window, cx).into_any_element());
        };
        if let Some(stage) = stage_of(&shown, cx).cloned() {
            return Some(stage_view(&shown, &stage, theme, window, cx));
        }
        Some(self.tab_areas.get(&shown)?.clone().into_any_element())
    }

    pub(crate) fn set_worktree_hidden(
        &mut self,
        worktree: &WorktreeId,
        is_hidden: bool,
        cx: &mut Context<Workspace>,
    ) {
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_hidden(worktree, is_hidden, cx)
        });
    }

    /// Each pane's dot, then the worktree's own, which reports naming only its
    /// folder leave.
    pub(crate) fn clear_worktree_state(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let sessions: Vec<_> = workspace.sessions_in(worktree).map(|it| it.id).collect();
        self.panes.read(cx).clear_states(sessions, cx);
        if let Some(client) = Hosts::of_worktree(worktree, cx) {
            let clearing = client.clear_worktree_state(worktree.to_path_buf());
            log_failure("clearing a worktree's state", clearing, cx);
        }
    }

    /// Brings what follows the window rather than the store up to this draw.
    fn settle_before_drawing(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.follow_keyboard_navigation(cx);
        self.update_seen(cx);
        self.update_visible_panes(window, cx);
        self.settle_edge_drag(cx);
        menus::follow(self, window, cx);
        let in_header = worktree_in_header(cx).map(Worktree::id);
        if self.header_menu.as_ref() != in_header {
            self.header_menu = None;
        }
        if self.play_menu.as_ref() != in_header {
            self.play_menu = None;
        }
    }

    /// Each view's width and the tabs it lists; whether the sidebar has new rows to draw.
    fn tell_views_what_to_draw(
        &self,
        columns: SideColumnWidths,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let detail_width = columns.detail_width();
        if is_files_panel_on_screen(cx) {
            self.files_panel
                .update(cx, |panel, _| panel.set_width(columns.files_panel));
        }
        for area in self.tab_areas.values() {
            area.update(cx, |area, _| area.set_width(detail_width));
        }
        self.board
            .update(cx, |board, _| board.set_width(detail_width));
        if let Some(debug_info) = &self.debug_info {
            debug_info.update(cx, |view, _| view.set_width(detail_width));
        }
        let worktree_tabs = self.worktree_tabs(cx);
        let selected_rows = worktree_in_view(cx)
            .and_then(|id| self.tab_areas.get(id))
            .map(|area| area.read(cx).pane_rows(cx))
            .unwrap_or_default();
        if let Some(switcher) = self.quick_switcher() {
            let tabs = worktree_tabs.clone();
            switcher.update(cx, |switcher, _| switcher.set_worktree_tabs(tabs));
        }
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_width(columns.sidebar);
            sidebar.set_worktree_tabs(worktree_tabs, selected_rows, cx)
        })
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_window_draw(cx);
        self.spare_buffers.note_draw(window, cx);
        self.settle_before_drawing(window, cx);
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let ui_font_family = appearance.ui_font_family.clone();
        let columns = self.side_columns(window, cx);
        let sidebar_width = columns.sidebar;
        let detail_width = columns.detail_width();
        let shows_panel = is_files_panel_on_screen(cx);
        let has_new_rows = self.tell_views_what_to_draw(columns, cx);
        let sidebar_column = self.sidebar_column(has_new_rows, sidebar_width, window, cx);
        let cover = shown_cover(cx).map(|cover| self.drawn_cover(cover));
        let body = if cover.is_some() {
            None
        } else {
            self.detail_body(window, cx)
        };
        let switcher = self.quick_switcher().cloned();
        let sheet = self.sheet.as_ref().map(|sheet| {
            sheet_layer("sheet-layer", sheet.view.clone(), sheet_theme(window, cx))
                .absolute()
                .inset_0()
                .key_context(tab_stepping::SHEET_KEY_CONTEXT)
        });

        let sidebar_edge = edge_line(InterfaceSection::ProjectsPanel, theme);
        // Drawn last, over the tab area, whose tabs would otherwise take half of it.
        let sidebar_grab = panel_edge(PanelEdge::Sidebar, sidebar_width, columns, cx);
        let detail = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::Detail))
            .map(|detail| match cover {
                Some(cover) => detail.children(cover),
                None => detail
                    .child(
                        div()
                            .id("detail-header")
                            .acts_as_title_bar()
                            .flex_none()
                            .child(self.kept_header(detail_width, shows_panel, window, cx)),
                    )
                    .child(div().flex_1().min_h_0().children(body)),
            });

        let panel_x = sidebar_width + HAIRLINE_THICKNESS + detail_width;
        let panel_line = shows_panel.then(|| edge_line(InterfaceSection::FilesPanel, theme));
        let panel = shows_panel.then(|| self.files_panel.clone());
        let panel_grab =
            shows_panel.then(|| panel_edge(PanelEdge::FilesPanel, panel_x, columns, cx));

        let panes = self.panes.clone();
        let activating_clicks = keeps_activating_clicks(move |window, cx| {
            panes.update(cx, |panes, cx| {
                panes.focus_pane_under_pointer(window, cx);
            });
        });

        div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .child(activating_clicks)
            .map(tab_stepping::stepping_on_tab)
            .child(
                div()
                    .absolute()
                    .key_context(tab_stepping::moving_on_from(REST_KEY_CONTEXT))
                    .track_focus(&self.keyboard_rest),
            )
            // Under the columns' edges, whose colour may be see-through.
            .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::Detail))
            .font_family(ui_font_family)
            .on_modifiers_changed(cx.listener(
                |workspace, event: &ModifiersChangedEvent, window, cx| {
                    workspace.panes.update(cx, |panes, cx| {
                        panes.follow_held_keys(event.modifiers, window, cx);
                    });
                },
            ))
            .on_drag_move(cx.listener(
                move |workspace, event: &DragMoveEvent<ResizedEdge>, _, cx| {
                    let range = columns.range_of(event.drag(cx).0);
                    workspace.drag_edge(event.event.position.x, range, cx);
                },
            ))
            .child(sidebar_column)
            .child(sidebar_edge)
            .child(detail)
            .children(panel_line)
            .children(panel)
            .child(sidebar_grab)
            .children(panel_grab)
            .children(sheet)
            .children(switcher)
    }
}

/// The worktree whose tabs the detail draws: none under a cover or a stage,
/// as `detail_body` decides. The Files panel lists it.
pub(crate) fn worktree_in_view(cx: &App) -> Option<&WorktreeId> {
    let selected = uncovered_selected_worktree(cx)?;
    (!has_stage(selected, cx)).then_some(selected)
}

/// The worktree whose row is lit, in view to the helper: the selected one unless
/// a cover hides it, a stage's pane in place of its tabs or not.
pub(crate) fn uncovered_selected_worktree(cx: &App) -> Option<&WorktreeId> {
    if is_detail_covered(cx) {
        return None;
    }
    selected_worktree_id(cx)
}

/// Where New Worktree starts from: the project of the worktree the detail shows,
/// whatever stage it is in, else the only one there is.
fn project_in_view_or_only(cx: &App) -> Option<ProjectId> {
    saved_workspace(cx)?
        .project_id_of_or_only(uncovered_selected_worktree(cx))
        .cloned()
}

fn is_files_panel_on_screen(cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|it| it.shows_files_panel) && worktree_in_view(cx).is_some()
}

/// Its open name field in the sidebar goes unsaved. Deferred, as a removal can begin
/// amid the window's own update.
pub(crate) fn close_name_field_of(worktree: &WorktreeId, cx: &mut App) {
    let worktree = worktree.clone();
    cx.defer(move |cx| {
        with_open_workspace(cx, |workspace, _, cx| {
            workspace
                .sidebar
                .update(cx, |sidebar, cx| sidebar.close_name_field_of(&worktree, cx));
        });
    });
}

/// `None` before the workspace window opens and once it has closed.
pub(crate) fn workspace_window(cx: &App) -> Option<WindowHandle<Workspace>> {
    cx.windows()
        .into_iter()
        .find_map(|window| window.downcast::<Workspace>())
}

/// For a caller that may be inside an update of the window, which is then lent out.
pub(crate) fn return_keyboard_to_tabs(cx: &mut App) {
    cx.defer(|cx| {
        with_open_workspace(cx, |workspace, window, cx| {
            workspace.return_keyboard(window, cx);
        });
    });
}

/// `None` too inside an update of its window, which is then not there to read.
pub(crate) fn open_workspace(cx: &App) -> Option<&Workspace> {
    workspace_window(cx)?.read(cx).ok()
}

/// What `act` answers of the main window; `None` where it is closed. One being updated is lent
/// out, so a caller that may be inside its update defers this or is answered `None` too.
pub(crate) fn with_open_workspace<R>(
    cx: &mut App,
    act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
) -> Option<R> {
    workspace_window(cx)?.update(cx, act).ok()
}

/// Whether opening a tab in a worktree brings the worktree into view.
#[derive(Clone, Copy)]
pub(crate) enum WorktreePlacement {
    InView,
    Background,
}

/// A worktree not opened since launch has no area, and its tabs start no shells
/// until it is shown; this starts them though nothing shows it.
pub(crate) fn start_shells_of(worktree: &WorktreeId, cx: &mut App) {
    with_open_workspace(cx, |workspace, _, cx| {
        workspace.tab_area_of(worktree, cx);
    });
}

/// A new connection has been told no worktree is seen, so a window showing one of
/// the host's tells it again at its next draw; an open sheet reads its branches.
pub(crate) fn host_reconnected(host: &str, cx: &mut App) {
    with_open_workspace(cx, |workspace, _, cx| {
        if let Some((Some(seen_host), _)) = &workspace.seen_worktree
            && seen_host == host
        {
            workspace.seen_worktree = None;
            cx.notify();
        }
        let sheet = workspace.sheet.as_ref().map(|sheet| sheet.view.clone());
        if let Some(Ok(sheet)) = sheet.map(|sheet| sheet.downcast::<NewWorktreeSheet>()) {
            sheet.update(cx, |sheet, cx| sheet.hear_host_back(Some(host), cx));
        }
    });
}
