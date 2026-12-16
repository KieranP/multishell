mod file_opening;
pub(crate) use file_opening::{
    ClickedFile, open_clicked_file, open_file_in_tab, open_file_tab_for_helper, path_of_tab_showing,
};
mod header_buttons;
mod no_selection_placeholder;
mod play_button;
#[cfg(test)]
pub(crate) mod tests;
mod worktree_header;

use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::path::Path;

use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, ClickEvent, Context, CursorStyle, Div,
    DragMoveEvent, Entity, Focusable, Global, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    Pixels, StyleRefinement, Subscription, Window, WindowHandle, div, hsla, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::tabs::{TabId, TabRef};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::SessionId;
use multishell_daemon::SessionState;
use uuid::Uuid;

use crate::agents::{self, AgentBoard, AgentBoardEvent, AgentBoardView, BoardLane, board_cards};
use crate::alert_words::{AlertWords, link_not_opened};
use crate::alerts::{hold_for_request, show_alert};
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::empty_drag_preview::EmptyDragPreview;
use crate::components::title_bar::TitleBarElement;
use crate::debug_info::{DebugInfoView, SidebarQuickStats};
use crate::debug_tools::{DebugToolsSwitch, are_debug_tools_on, note_window_draw};
use crate::detail_cover::{
    DetailCover, ShownCover, is_detail_covered, shown_cover, uncover_detail,
};
use crate::files_panel::{FilesPanel, FilesPanelEvent, INITIAL_PANEL_WIDTH, PanelPage};
use crate::git_state::{self, GitState};
use crate::handoff::handoff_state::forget_handoffs_but;
use crate::hosts::Hosts;
use crate::menus::{self, MenuFacts, listed_items};
use crate::metrics::{HAIRLINE_THICKNESS, HEADER_HEIGHT};
use crate::notifications;
use crate::panel_widths::{
    PanelEdge, dragged_width, fitted_width, save_width, saved_width, widths_file,
};
use crate::platform::{beep, open_url};
use crate::presentations::PresentationKind;
use crate::project_glyphs::project_glyph;
use crate::projects::{self, RemoteProjectSheet, RemoteProjectSheetEvent};
use crate::questions::{QuestionHold, hold_for_sheet, is_question_standing};
use crate::quick_switcher::{
    self, QuickSwitcher, QuickSwitcherEvent, SwitcherChoice, SwitcherScope, SwitcherTarget,
    note_selected,
};
use crate::quitting::request_quit;
use crate::settings;
use crate::shared_settings::{
    self, SharedSettings, TrustQuestion, TrustSheet, TrustSheetEvent, turned_to_selected_worktree,
};
use crate::side_columns::SideColumnWidths;
use crate::sidebar::{INITIAL_SIDEBAR_WIDTH, Sidebar, SidebarEvent, icon_tint_slot};
use crate::tabs::{OpenPanes, PanePlace, TabArea, TabPosition};
use crate::terminal::TerminalPane;
use crate::terminal::unsafe_paste_sheet::{UnsafePasteSheet, UnsafePasteSheetClosed};
use crate::text_width::line_width_in;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::workspace_state::{WorkspaceState, change, saved_workspace, yields_to_running_copy};
use crate::worktrees::{
    NewWorktreeSheet, NewWorktreeSheetEvent, SettledSelection, WorktreeStage, WorktreeStages,
    WorktreeTabs, display_name, folder_refusal, forget_auto_renames_but, show_creation,
    shown_creation, stage_of, stage_view, tabs_by_worktree,
};
use header_buttons::header_buttons_width;
#[cfg(test)]
pub(crate) use play_button::PLAY_BUTTON;
pub(crate) use worktree_header::abbreviated_path;
use worktree_header::{HeaderText, worktree_header};

/// How wide a panel's edge answers the pointer, wider than its hairline.
const RESIZE_GRAB_WIDTH: f32 = 8.0;

/// Dims the window behind a sheet.
const SHEET_BACKDROP_OPACITY: f32 = 0.3;
const SHEET_TOP_GAP: f32 = 80.0;
const SHEET_BOTTOM_GAP: f32 = 20.0;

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
            alert_in_main_window(&words.title, &words.message, cx);
        }
    }
}

/// The window's root: the sidebar, the selected worktree's header over its
/// tab area, and the Files panel, each panel's edge draggable.
pub(crate) struct Workspace {
    sidebar: Entity<Sidebar>,
    quick_stats: Entity<SidebarQuickStats>,
    /// Each worktree's tab area, made when it is first selected or asked for,
    /// which starts its shells, and dropped when it leaves the store.
    tab_areas: HashMap<WorktreeId, Entity<TabArea>>,
    panes: Entity<OpenPanes>,
    /// Built on each change of a pane or the store, drawn only while shown,
    /// since the Dock badge and the sidebar's counts read it either way.
    board: Entity<AgentBoardView>,
    /// Only while it is up, so it opens on its first range each time, as in Swift.
    debug_info: Option<Entity<DebugInfoView>>,
    /// The worktree whose menu is open under the header's button.
    header_menu: Option<WorktreeId>,
    play_menu: Option<WorktreeId>,
    /// The selection as last rendered, so a change to it opens a first tab.
    settled_selection: SettledSelection,
    /// The worktree whose area last took the keyboard.
    focused_worktree: Option<WorktreeId>,
    /// The worktree last told to its host as looked at, with that host.
    seen_worktree: Option<(Option<String>, WorktreeId)>,
    /// The pane last told it is looked at.
    seen_pane: Option<SessionId>,
    sheet: Option<Sheet>,
    quick_switcher: Option<(Entity<QuickSwitcher>, Subscription)>,
    files_panel: Entity<FilesPanel>,
    _sidebar_events: Subscription,
    _board_events: Subscription,
    _files_panel_events: Subscription,
    _settling: [Subscription; 4],
    _drag_escapes: Subscription,
    /// Not clamped: a window narrowed and widened again gets it back.
    sidebar_width: f32,
    files_panel_width: f32,
    edge_drag: Option<EdgeDrag>,
}

/// A form or a question over the whole window.
struct Sheet {
    view: AnyView,
    kind: PresentationKind,
    _events: Subscription,
    /// Only a sheet that asks: no other question is raised while it is up.
    _question: Option<QuestionHold>,
}

/// Where a panel's edge was taken hold of.
struct EdgeDrag {
    edge: PanelEdge,
    start_width: f32,
    start_x: f32,
    has_moved: bool,
}

/// What dragging the sidebar's edge carries.
#[derive(Clone, Copy)]
struct SidebarResize;

/// What dragging the Files panel's edge carries.
#[derive(Clone, Copy)]
struct FilesPanelResize;

impl Workspace {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Workspace {
        let panes = cx.new(|_| OpenPanes::default());
        let sidebar = cx.new(|cx| Sidebar::new(panes.clone(), cx));
        let sidebar_events = cx.subscribe_in(
            &sidebar,
            window,
            |workspace, _, event, window, cx| match event {
                SidebarEvent::NewWorktree(project) => {
                    workspace.open_new_worktree_sheet(Some(project.clone()), window, cx);
                }
                SidebarEvent::NewRemoteProject => {
                    workspace.open_remote_project_sheet(window, cx);
                }
                SidebarEvent::ShowPane(pane) => {
                    workspace.show_pane(*pane, cx).alert_if_refused(cx);
                }
                SidebarEvent::ClearWorktreeState(worktree) => {
                    workspace.clear_worktree_state(worktree, cx);
                }
                SidebarEvent::SendConflicts(recipient) => {
                    workspace.send_conflicts(recipient.clone(), window, cx);
                }
                SidebarEvent::ReturnKeyboard => {
                    workspace.focused_worktree = None;
                    workspace.focus_selected(window, cx);
                }
            },
        );
        cx.observe(&panes, |workspace, _, cx| {
            workspace.refresh_board(cx);
            cx.notify();
        })
        .detach();
        let files_panel = cx.new(|cx| FilesPanel::new(panes.clone(), window, cx));
        let files_panel_events = cx.subscribe_in(
            &files_panel,
            window,
            |workspace, _, event, window, cx| match event {
                FilesPanelEvent::OpenFile(opening) if opening.page == PanelPage::Changes => {
                    workspace.show_all_changes_at(&opening.worktree, &opening.path, cx);
                }
                FilesPanelEvent::OpenFile(opening) => {
                    workspace.open_file(opening.clone(), window, cx).detach();
                }
                FilesPanelEvent::ShowComment { worktree, comment } => {
                    workspace.show_review_comment(worktree, *comment, cx);
                }
                FilesPanelEvent::SendReview(recipient) => {
                    workspace.send_review_from_page(recipient.clone(), window, cx);
                }
                FilesPanelEvent::SendPullRequestFeedback(recipient) => {
                    workspace.send_pull_request_feedback_from_page(recipient.clone(), window, cx);
                }
                FilesPanelEvent::SendCiFailures(recipient) => {
                    workspace.send_ci_failures_from_page(recipient.clone(), window, cx);
                }
            },
        );
        let board = cx.new(|cx| AgentBoardView::new(sidebar.clone(), cx));
        let board_events = cx.subscribe(&board, |workspace, _, event, cx| match event {
            AgentBoardEvent::ShowPane(pane) => {
                workspace.show_pane(pane.uuid(), cx).alert_if_refused(cx);
            }
            AgentBoardEvent::ClearPaneState(pane) => {
                if let Some(pane) = workspace.panes.read(cx).pane(*pane) {
                    pane.read(cx).clear_state(cx);
                }
            }
        });
        // A card's git counts are read when the board is built.
        cx.observe_global::<GitState>(|workspace, cx| workspace.refresh_board(cx))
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
        let saved_changes = cx.observe_global_in::<WorkspaceState>(window, Workspace::settle);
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
        let drag_escapes = Workspace::end_tab_drags_on_escape(window, cx);
        // Left open until the quit, so a Cancel still has its window.
        window.on_window_should_close(cx, |_, cx| {
            request_quit(cx);
            false
        });
        // The sidebar keeps its last drawing, and reads what this view was told of.
        cx.observe_self(|workspace, cx| workspace.sidebar.update(cx, |_, cx| cx.notify()))
            .detach();
        Workspace {
            sidebar,
            quick_stats: cx.new(SidebarQuickStats::new),
            tab_areas: HashMap::new(),
            panes,
            board,
            debug_info: None,
            header_menu: None,
            play_menu: None,
            settled_selection: SettledSelection::default(),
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
            sidebar_width: widths_file(cx)
                .and_then(|file| saved_width(&file, PanelEdge::Sidebar))
                .unwrap_or(INITIAL_SIDEBAR_WIDTH),
            files_panel_width: widths_file(cx)
                .and_then(|file| saved_width(&file, PanelEdge::FilesPanel))
                .unwrap_or(INITIAL_PANEL_WIDTH),
            edge_drag: None,
        }
    }

    /// Escape while a tab is held puts it back, and never reaches the program.
    fn end_tab_drags_on_escape(window: &Window, cx: &mut Context<Workspace>) -> Subscription {
        let own_window = window.window_handle();
        let workspace = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let is_escape =
                event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
            if !is_escape || window.window_handle() != own_window {
                return;
            }
            let holds_tab = workspace.read_with(cx, |workspace, cx| {
                let area = workspace.tab_area_in_view(cx);
                area.is_some_and(|area| area.read(cx).is_dragging_a_tab(cx))
            });
            if holds_tab.unwrap_or(false) {
                cx.stop_active_drag(window);
                cx.stop_propagation();
            }
        })
    }

    /// For the app coming to the front or leaving it, from either window, and
    /// for this one being covered or shown.
    fn follow_looks(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        tell_looks(window, cx);
        self.update_seen(cx);
    }

    fn update_seen(&mut self, cx: &mut App) {
        self.update_seen_worktree(cx);
        self.update_seen_pane(cx);
    }

    /// The focused pane of the tab in view, wherever the keyboard is.
    fn update_seen_pane(&mut self, cx: &mut App) {
        let looked_at = worktree_in_view(cx)
            .filter(|_| notifications::is_looked_at(cx))
            .and_then(|worktree| saved_workspace(cx)?.active_tab(worktree))
            .map(|tab| tab.focused_session_id);
        let left = self.seen_pane.filter(|pane| looked_at != Some(*pane));
        for (pane, is_seen) in [(left, false), (looked_at, true)] {
            if let Some(pane) = pane.and_then(|id| self.panes.read(cx).pane(id)).cloned() {
                pane.update(cx, |pane, cx| pane.set_seen(is_seen, cx));
            }
        }
        self.seen_pane = looked_at;
    }

    /// Tells a host which of its worktrees is looked at, as it changes, so
    /// the worktree's own Done clears as a pane's does.
    fn update_seen_worktree(&mut self, cx: &App) {
        let in_view = worktree_in_view(cx).filter(|_| notifications::is_looked_at(cx));
        let looked_at = in_view.and_then(|worktree| {
            let host = saved_workspace(cx)?.host_of(worktree)?.map(str::to_owned);
            Some((host, worktree.clone()))
        });
        if looked_at == self.seen_worktree {
            return;
        }
        if let Some((host, _)) = &self.seen_worktree
            && looked_at
                .as_ref()
                .is_none_or(|(next_host, _)| next_host != host)
        {
            send_seen_worktree(host.as_deref(), None, cx);
        }
        if let Some((host, worktree)) = &looked_at {
            send_seen_worktree(host.as_deref(), Some(worktree.clone()), cx);
        }
        self.seen_worktree = looked_at;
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
        saved_workspace(cx)?.worktree(worktree)?;
        let panes = self.panes.clone();
        let area = cx.new(|cx| {
            let mut area = TabArea::new(worktree.clone(), panes, cx);
            area.settle_file_tabs(cx);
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
    pub(crate) fn show_tab(&mut self, tab: Uuid, cx: &mut Context<Workspace>) -> Shown {
        let id = TabId::from_uuid(tab);
        let worktree = saved_workspace(cx)
            .and_then(|workspace| workspace.tab_ref(id))
            .map(|tab| tab.worktree_id().clone());
        let Some(worktree) = worktree else {
            return Shown::Gone;
        };
        if let Some(words) = folder_refusal(&worktree, cx) {
            return Shown::FolderRefused(words);
        }
        self.tab_area_of(&worktree, cx);
        show_creation(None, cx);
        uncover_detail(cx);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(&worktree, cx));
        change(cx, |store| {
            store.select_worktree(Some(&worktree));
            store.activate_tab(id);
        });
        turned_to_selected_worktree(cx);
        Shown::InView
    }

    /// Selects the pane's worktree and hands it the keyboard there.
    pub(crate) fn show_pane(&mut self, pane: Uuid, cx: &mut Context<Workspace>) -> Shown {
        let id = SessionId::from_uuid(pane);
        let worktree = saved_workspace(cx)
            .and_then(|workspace| workspace.tab_owning(id))
            .map(|tab| tab.worktree_id.clone());
        let Some(worktree) = worktree else {
            return Shown::Gone;
        };
        if let Some(words) = folder_refusal(&worktree, cx) {
            return Shown::FolderRefused(words);
        }
        self.tab_area_of(&worktree, cx);
        show_creation(None, cx);
        uncover_detail(cx);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(&worktree, cx));
        change(cx, |store| {
            store.reveal_worktree(&worktree);
            store.focus_session(id);
        });
        turned_to_selected_worktree(cx);
        Shown::InView
    }

    /// Selects the worktree, as from a banner about it.
    pub(crate) fn show_worktree(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Shown {
        if saved_workspace(cx).is_none_or(|it| it.worktree(worktree).is_none()) {
            return Shown::Gone;
        }
        if let Some(words) = folder_refusal(worktree, cx) {
            return Shown::FolderRefused(words);
        }
        self.tab_area_of(worktree, cx);
        show_creation(None, cx);
        uncover_detail(cx);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(worktree, cx));
        change(cx, |store| store.reveal_worktree(worktree));
        turned_to_selected_worktree(cx);
        Shown::InView
    }

    /// What `worktrees list` and the sidebar read of each worktree's tabs:
    /// its terminals, and the most urgent state of those running.
    pub(crate) fn worktree_tabs(&self, cx: &App) -> HashMap<WorktreeId, WorktreeTabs> {
        let Some(workspace) = saved_workspace(cx) else {
            return HashMap::new();
        };
        let panes = self.panes.read(cx);
        tabs_by_worktree(workspace, |worktree, sessions| {
            let pane_states = panes.states_of(sessions.iter().copied(), cx);
            SessionState::most_urgent(pane_states.chain(agents::worktree_state(worktree, cx)))
        })
    }

    fn open_new_worktree_sheet(
        &mut self,
        project: Option<ProjectId>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| NewWorktreeSheet::new(project, window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let NewWorktreeSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        self.sheet = Some(Sheet {
            view: sheet.into(),
            kind: PresentationKind::NewWorktree,
            _events: events,
            _question: None,
        });
        cx.notify();
    }

    fn open_remote_project_sheet(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let sheet = cx.new(|cx| RemoteProjectSheet::new(window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let RemoteProjectSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        self.sheet = Some(Sheet {
            view: sheet.into(),
            kind: PresentationKind::RemoteProject,
            _events: events,
            _question: None,
        });
        cx.notify();
    }

    /// Withdraws a question whose file has moved on, asking about what it says
    /// now, and raises the one the user turned to a project for.
    fn settle_trust_question(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let mut asks_about = shared_settings::take_project_to_ask_about(cx);
        if let Some(question) = self.trust_question_up(cx) {
            let current = shared_settings::trust_question_about(question.project(), cx);
            if current.as_ref() == Some(&question) {
                return;
            }
            self.close_sheet(window, cx);
            asks_about = Some(question.project().clone());
        }
        // Dropped rather than kept for later: the next turn to the project asks.
        if self.sheet.is_some() || creation_in_view(cx).is_some() || is_question_standing(cx) {
            return;
        }
        let question =
            asks_about.and_then(|project| shared_settings::trust_question_about(&project, cx));
        if let Some(question) = question {
            self.open_trust_sheet(question, window, cx);
        }
    }

    fn trust_question_up(&self, cx: &App) -> Option<TrustQuestion> {
        let view = self.sheet.as_ref()?.view.clone();
        let sheet = view.downcast::<TrustSheet>().ok()?;
        Some(sheet.read(cx).question().clone())
    }

    fn open_trust_sheet(
        &mut self,
        question: TrustQuestion,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(held) = hold_for_sheet(cx) else {
            return;
        };
        self.dismiss_quick_switcher(cx);
        let sheet = cx.new(|cx| TrustSheet::new(question, window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, sheet, event, window, cx| {
            if let TrustSheetEvent::Answered { is_trusted } = event {
                let question = sheet.read(cx).question().clone();
                shared_settings::record_answer(&question, *is_trusted, cx);
            }
            workspace.close_sheet(window, cx);
        });
        self.sheet = Some(Sheet {
            view: sheet.into(),
            kind: PresentationKind::SharedSettingsTrust,
            _events: events,
            _question: Some(held),
        });
        cx.notify();
    }

    /// One at a time: a paste under another sheet is refused, as Swift's was.
    fn open_unsafe_paste_sheet(
        &mut self,
        text: String,
        pane: &Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.sheet.is_some() {
            return;
        }
        let Some(held) = hold_for_sheet(cx) else {
            return;
        };
        self.dismiss_quick_switcher(cx);
        let sheet = cx.new(|cx| UnsafePasteSheet::new(text, pane, window, cx));
        let events = cx.subscribe_in(
            &sheet,
            window,
            |workspace, _, _: &UnsafePasteSheetClosed, window, cx| {
                workspace.close_sheet(window, cx);
            },
        );
        self.sheet = Some(Sheet {
            view: sheet.into(),
            kind: PresentationKind::UnsafePaste,
            _events: events,
            _question: Some(held),
        });
        cx.notify();
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.sheet = None;
        self.return_keyboard(window, cx);
        cx.notify();
    }

    /// The selected worktree's area takes the keyboard back.
    pub(crate) fn return_keyboard(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.focused_worktree = None;
        self.focus_selected(window, cx);
    }

    pub(crate) fn quick_switcher(&self) -> Option<&Entity<QuickSwitcher>> {
        self.quick_switcher.as_ref().map(|(switcher, _)| switcher)
    }

    /// Cmd+P and Shift+Cmd+P: its own key again closes it, the other one
    /// changes its scope.
    fn toggle_quick_switcher(
        &mut self,
        scope: SwitcherScope,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match self.quick_switcher() {
            Some(switcher) if switcher.read(cx).scope() == scope => {
                self.close_quick_switcher(window, cx);
            }
            Some(switcher) => switcher.update(cx, |switcher, cx| switcher.set_scope(scope, cx)),
            None => self.open_quick_switcher(scope, window, cx),
        }
    }

    /// Opened where it is shut, else moved to `scope` where one is given;
    /// `false` under a sheet, which holds the keyboard.
    pub(crate) fn show_quick_switcher(
        &mut self,
        scope: Option<SwitcherScope>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        match (self.quick_switcher(), scope) {
            (Some(switcher), Some(scope)) => {
                switcher.update(cx, |switcher, cx| switcher.set_scope(scope, cx));
            }
            (Some(_), None) => {}
            (None, scope) => {
                self.open_quick_switcher(scope.unwrap_or(SwitcherScope::All), window, cx)
            }
        }
        self.quick_switcher.is_some()
    }

    fn open_quick_switcher(
        &mut self,
        scope: SwitcherScope,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.sheet.is_some() {
            return;
        }
        let panes = self.panes.clone();
        let commands = listed_items(&MenuFacts::of(self, window, cx));
        let switcher = cx.new(|cx| QuickSwitcher::new(scope, panes, commands, window, cx));
        let events =
            cx.subscribe_in(
                &switcher,
                window,
                |workspace, _, event, window, cx| match event {
                    QuickSwitcherEvent::Closed => workspace.close_quick_switcher(window, cx),
                    QuickSwitcherEvent::LostKeyboard => {
                        workspace.dismiss_quick_switcher(cx);
                    }
                    QuickSwitcherEvent::Chose(target) => {
                        workspace.act_on_switcher_choice(target.clone(), window, cx);
                    }
                },
            );
        window.focus(&switcher.focus_handle(cx), cx);
        self.quick_switcher = Some((switcher, events));
        cx.notify();
    }

    /// Escape, or a click outside it, hands the keyboard back to the pane.
    fn close_quick_switcher(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.dismiss_quick_switcher(cx) {
            self.return_keyboard(window, cx);
        }
    }

    /// Takes it down, leaving the keyboard where it is; `false` where it was down.
    fn dismiss_quick_switcher(&mut self, cx: &mut Context<Workspace>) -> bool {
        let was_up = self.quick_switcher.take().is_some();
        cx.notify();
        was_up
    }

    fn act_on_switcher_choice(
        &mut self,
        target: SwitcherTarget,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let choice = self.choose_switcher_row(target, window, cx);
        if choice.leads_nowhere() {
            beep(cx);
        }
        let file = match choice {
            SwitcherChoice::OpeningFile(file) => file,
            SwitcherChoice::MenuItem(command) => {
                return cx.defer(move |cx| menus::perform(command, cx));
            }
            SwitcherChoice::FolderRefused(words) => {
                return alert_in_main_window(&words.title, &words.message, cx);
            }
            _ => return,
        };
        let worktree = file.worktree.clone();
        let chosen_over = shown_cover(cx);
        let opening = self.open_file(file, window, cx);
        cx.spawn(async move |workspace, cx| {
            if opening.await {
                let _closed = workspace.update(cx, |workspace, cx| {
                    workspace.uncover_chosen_file(&worktree, chosen_over, cx);
                });
            }
        })
        .detach();
    }

    /// A row chosen by Return, a click or a request. A menu item, a file and a refused
    /// folder are left to the caller: a click opens a PDF in its app, a request refuses it.
    pub(crate) fn choose_switcher_row(
        &mut self,
        target: SwitcherTarget,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> SwitcherChoice {
        self.dismiss_quick_switcher(cx);
        quick_switcher::choose(self, target, window, cx)
    }

    /// What this window itself has up, topmost first.
    pub(crate) fn presentations(&self, cx: &App) -> Vec<PresentationKind> {
        let sheet = self.sheet.as_ref().map(|sheet| sheet.kind);
        let switcher = self.quick_switcher.is_some();
        let tab_name = self.area_naming_a_tab(cx).is_some();
        let worktree_name = self.sidebar.read(cx).worktree_being_named().is_some();
        [
            sheet,
            switcher.then_some(PresentationKind::QuickSwitcher),
            tab_name.then_some(PresentationKind::TabRename),
            worktree_name.then_some(PresentationKind::WorktreeRename),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Takes down the topmost of `presentations`, as its Cancel or Escape would.
    pub(crate) fn dismiss_presentation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<PresentationKind> {
        let topmost = self.presentations(cx).first().copied()?;
        match topmost {
            PresentationKind::QuickSwitcher => self.close_quick_switcher(window, cx),
            PresentationKind::TabRename => {
                if let Some(area) = self.area_naming_a_tab(cx).cloned() {
                    area.update(cx, |area, cx| area.cancel_renaming(window, cx));
                }
            }
            PresentationKind::WorktreeRename => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.cancel_naming(cx)),
            _ => self.close_sheet(window, cx),
        }
        Some(topmost)
    }

    fn area_naming_a_tab(&self, cx: &App) -> Option<&Entity<TabArea>> {
        self.tab_areas
            .values()
            .find(|area| area.read(cx).is_renaming_a_tab())
    }

    /// `header_text` drawn, else a clear band where the title bar
    /// sits. A worktree git does not list yet has no buttons.
    fn header(
        &self,
        width: f32,
        shows_panel: bool,
        window: &Window,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        let appearance = cx.global::<Appearance>();
        let Some(text) = header_text(cx) else {
            return div().flex_none().h(px(HEADER_HEIGHT)).into_any_element();
        };
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let Some(worktree) = worktree_in_header(cx) else {
            return worktree_header(text, width, appearance.theme, appearance.metrics, &width_of);
        };
        let shows_toggle = !shows_panel && worktree_in_view(cx).is_some();
        let header = worktree_header(
            text,
            width - header_buttons_width(shows_toggle),
            appearance.theme,
            appearance.metrics,
            &width_of,
        );
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .bg(appearance
                .theme
                .interface_color(InterfaceColorKey::Background, InterfaceSection::Header))
            .child(div().flex_1().min_w_0().child(header))
            .child(self.header_buttons(worktree.id(), shows_toggle, cx))
            .into_any_element()
    }

    pub(crate) fn is_sheet_up(&self) -> bool {
        self.sheet.is_some()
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
            ShortcutCommand::NewProject => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.new_project(window, cx)),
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
        if self.is_sheet_up() {
            return;
        }
        if let Some(area) = self.tab_area_in_view(cx).cloned() {
            area.update(cx, |area, cx| {
                area.show_tab_at(position, cx);
                area.take_keyboard(window, cx);
            });
        }
    }

    /// Brings the areas, panes and keyboard in line with the saved workspace.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.clone());
        note_selected(selected.as_ref(), cx);
        self.settle_tab_areas(cx);
        self.settle_shown_file(cx);
        self.settle_panes(window, cx);
        self.settle_trust_question(window, cx);
        self.focus_selected(window, cx);
        self.refresh_board(cx);
        if let Some(workspace) = saved_workspace(cx) {
            let saved: HashSet<SessionId> = workspace.sessions.iter().map(|it| it.id).collect();
            let listed: HashSet<WorktreeId> = workspace
                .worktrees
                .iter()
                .map(|it| it.id().clone())
                .collect();
            agents::forget_panes_but(|pane| saved.contains(&pane), cx);
            agents::forget_worktrees_but(|worktree| listed.contains(worktree), cx);
            forget_auto_renames_but(|worktree| listed.contains(worktree), cx);
            forget_handoffs_but(|worktree| listed.contains(worktree), cx);
        }
        notifications::withdraw_gone(cx);
        notifications::withdraw_in_view(cx);
        cx.notify();
    }

    /// A double click on a panel's edge fits it to its rows.
    fn fit_panel(
        &mut self,
        edge: PanelEdge,
        range: RangeInclusive<f32>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match edge {
            PanelEdge::Sidebar => {
                let rows = self.sidebar.read(cx).fitted_width(window, cx);
                self.sidebar_width = fitted_width(rows, range);
            }
            PanelEdge::FilesPanel => {
                let rows = self
                    .files_panel
                    .update(cx, |panel, cx| panel.fitted_width(window, cx));
                self.files_panel_width = fitted_width(rows, range);
            }
        }
        self.save_panel_width(edge, cx);
        cx.notify();
    }

    fn save_panel_width(&self, edge: PanelEdge, cx: &App) {
        let width = match edge {
            PanelEdge::Sidebar => self.sidebar_width,
            PanelEdge::FilesPanel => self.files_panel_width,
        };
        let saving = widths_file(cx).map(|file| save_width(&file, edge, width));
        if let Some(Err(error)) = saving {
            log_error("saving a panel's width", &error);
        }
    }

    /// As dragging its edge there would; `Err` is what a drag could reach.
    pub(crate) fn set_panel_width(
        &mut self,
        edge: PanelEdge,
        width: f64,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Result<(), RangeInclusive<f32>> {
        let range = self.side_columns(window, cx).range_of(edge);
        if !(f64::from(*range.start())..=f64::from(*range.end())).contains(&width) {
            return Err(range);
        }
        match edge {
            PanelEdge::Sidebar => self.sidebar_width = width as f32,
            PanelEdge::FilesPanel => self.files_panel_width = width as f32,
        }
        self.save_panel_width(edge, cx);
        cx.notify();
        Ok(())
    }

    fn side_columns(&self, window: &Window, cx: &App) -> SideColumnWidths {
        SideColumnWidths::new(
            f32::from(window.viewport_size().width),
            self.sidebar_width,
            is_files_panel_on_screen(cx).then_some(self.files_panel_width),
        )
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
    fn refresh_board(&mut self, cx: &mut Context<Workspace>) {
        let shows_all_terminals = saved_workspace(cx).is_some_and(|it| it.shows_all_terminals);
        let board = self.agent_board(cx);
        notifications::show_badge_count(board.count(BoardLane::Waiting), cx);
        let counts = board.sidebar_counts();
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_board_counts(counts, cx));
        self.board.update(cx, |view, cx| {
            view.set_board(board, shows_all_terminals);
            cx.notify();
        });
    }

    /// What `board list` prints: the board as it would be drawn.
    pub(crate) fn agent_board(&self, cx: &App) -> AgentBoard {
        let shows_all_terminals = saved_workspace(cx).is_some_and(|it| it.shows_all_terminals);
        AgentBoard::new(board_cards(self.panes.read(cx), cx), shows_all_terminals)
    }

    /// Makes the selected worktree's area, with a first tab where the settings
    /// say so and it has none, and drops the areas of worktrees gone.
    fn settle_tab_areas(&mut self, cx: &mut Context<Workspace>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        self.tab_areas
            .retain(|id, _| workspace.worktree(id).is_some());
        let selected = workspace.selected_worktree().map(|it| it.id());
        let is_staged = selected.is_some_and(|id| stage_of(id, cx).is_some());
        let Some(id) = self.settled_selection.take(selected, is_staged) else {
            return;
        };
        let opens_first_tab = workspace.tabs_in(&id).next().is_none()
            && workspace
                .tab_groups
                .iter()
                .all(|group| group.worktree_id != id)
            && workspace
                .worktree(&id)
                .and_then(|worktree| workspace.project(&worktree.project_id))
                .map(|project| shared_settings::project_in_force(project, cx))
                .and_then(|project| project.settings.opens_terminal_on_select)
                .unwrap_or(workspace.opens_terminal_on_select);
        self.tab_area_of(&id, cx);
        if opens_first_tab {
            crate::agent_launch::open_default_tab(&id, None, cx);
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

    fn focus_selected(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.sheet.is_some() || self.quick_switcher.is_some() || is_detail_covered(cx) {
            return;
        }
        let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.clone());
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
    pub(crate) fn place_of_pane(&self, pane: Uuid, cx: &App) -> PanePlace {
        let id = SessionId::from_uuid(pane);
        let Some(workspace) = saved_workspace(cx) else {
            return PanePlace::Nowhere;
        };
        let Some(tab) = workspace.tab_owning(id) else {
            return PanePlace::Nowhere;
        };
        let is_drawn = worktree_in_view(cx) == Some(&tab.worktree_id)
            && workspace
                .group(tab.group_id)
                .is_some_and(|group| group.shown_tab_id == Some(tab.id));
        match self.panes.read(cx).pane(id) {
            Some(open) if is_drawn => PanePlace::Shown(open.read(cx).drawn_bounds()),
            _ => PanePlace::OffScreen,
        }
    }

    /// A stage under way or failed stands in for the tabs until it ends, and
    /// a placeholder where nothing is selected.
    fn detail_body(&self, window: &mut Window, cx: &mut Context<Workspace>) -> Option<AnyElement> {
        let theme = cx.global::<Appearance>().theme;
        let creation = creation_in_view(cx).map(|(folder, _)| folder);
        let selected =
            saved_workspace(cx).and_then(|workspace| workspace.selected_worktree_id.as_deref());
        let Some(shown) = creation.or(selected).map(Path::to_path_buf) else {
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

    /// As Swift's Clear Status did: each pane's dot, then the worktree's own,
    /// which reports naming only its folder leave.
    pub(crate) fn clear_worktree_state(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let sessions: Vec<_> = workspace.sessions_in(worktree).map(|it| it.id).collect();
        let host = workspace
            .worktree(worktree)
            .and_then(|it| crate::hosts::host_of_project(&it.project_id, cx));
        self.panes.read(cx).clear_states(sessions, cx);
        if let Some(client) = Hosts::client(host.as_deref(), cx) {
            let clearing = client.clear_worktree_state(worktree.clone());
            cx.spawn(async move |_, _| {
                if let Err(error) = clearing.await {
                    log_error("clearing a worktree's state", &error);
                }
            })
            .detach();
        }
    }

    fn take_hold_of_edge(&mut self, edge: PanelEdge, width: f32, event: &MouseDownEvent) {
        self.edge_drag = Some(EdgeDrag {
            edge,
            start_width: width,
            start_x: f32::from(event.position.x),
            has_moved: false,
        });
    }

    fn drag_edge(&mut self, x: Pixels, range: RangeInclusive<f32>, cx: &mut Context<Workspace>) {
        let Some(drag) = &mut self.edge_drag else {
            return;
        };
        drag.has_moved = true;
        let translation = f32::from(x) - drag.start_x;
        let start = drag.start_width;
        match drag.edge {
            PanelEdge::Sidebar => self.sidebar_width = dragged_width(start, translation, range),
            PanelEdge::FilesPanel => {
                self.files_panel_width = dragged_width(start, -translation, range);
            }
        }
        cx.notify();
    }

    /// A release outside the window drops nothing, so the end of a drag is
    /// seen by there being none.
    fn settle_edge_drag(&mut self, cx: &App) {
        if cx.has_active_drag() {
            return;
        }
        if let Some(drag) = self.edge_drag.take_if(|drag| drag.has_moved) {
            self.save_panel_width(drag.edge, cx);
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_window_draw(cx);
        self.update_seen(cx);
        self.settle_edge_drag(cx);
        menus::follow(self, window, cx);
        let in_header = worktree_in_header(cx).map(Worktree::id);
        if self.header_menu.as_ref() != in_header {
            self.header_menu = None;
        }
        if self.play_menu.as_ref() != in_header {
            self.play_menu = None;
        }
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let ui_font_family = appearance.ui_font_family.clone();
        let window_width = f32::from(window.viewport_size().width);
        let columns = self.side_columns(window, cx);
        let range = columns.range_of(PanelEdge::Sidebar);
        let sidebar_width = columns.sidebar;
        let area_width = window_width - sidebar_width - HAIRLINE_THICKNESS;
        let panel_range = columns.range_of(PanelEdge::FilesPanel);
        let panel_width = columns.files_panel;
        let shows_panel = is_files_panel_on_screen(cx);
        let detail_width = if shows_panel {
            area_width - panel_width - HAIRLINE_THICKNESS
        } else {
            area_width
        };
        if shows_panel {
            self.files_panel
                .update(cx, |panel, _| panel.set_width(panel_width));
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
        let selected_rows = saved_workspace(cx)
            .and_then(|it| it.selected_worktree_id.as_ref())
            .and_then(|id| self.tab_areas.get(id))
            .map(|area| area.read(cx).pane_rows(cx))
            .unwrap_or_default();
        if let Some(switcher) = self.quick_switcher() {
            let tabs = worktree_tabs.clone();
            switcher.update(cx, |switcher, _| switcher.set_worktree_tabs(tabs));
        }
        let has_new_rows = self.sidebar.update(cx, |sidebar, _| {
            sidebar.set_width(sidebar_width);
            sidebar.set_worktree_tabs(worktree_tabs, selected_rows)
        });
        let sidebar_column = self.sidebar_column(has_new_rows, sidebar_width, window, cx);
        let cover = shown_cover(cx).map(|cover| self.drawn_cover(cover));
        let body = if cover.is_some() {
            None
        } else {
            self.detail_body(window, cx)
        };
        let switcher = self.quick_switcher().cloned();
        let sheet = self.sheet.as_ref().map(|sheet| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(SHEET_TOP_GAP))
                .pb(px(SHEET_BOTTOM_GAP))
                .bg(hsla(0.0, 0.0, 0.0, SHEET_BACKDROP_OPACITY))
                .occlude()
                .child(sheet.view.clone())
        });

        let edge = div()
            .flex_none()
            .w(px(HAIRLINE_THICKNESS))
            .h_full()
            .bg(theme.interface_color(InterfaceColorKey::Border, InterfaceSection::ProjectsPanel));
        // Drawn last, over the tab area, whose tabs would otherwise take half of it.
        let grab = div()
            .id("sidebar-edge")
            .keeps_clicks_from_title_bar()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(
                sidebar_width + (HAIRLINE_THICKNESS - RESIZE_GRAB_WIDTH) / 2.0
            ))
            .w(px(RESIZE_GRAB_WIDTH))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, event: &MouseDownEvent, _, _| {
                    workspace.take_hold_of_edge(PanelEdge::Sidebar, sidebar_width, event);
                }),
            )
            .on_click(cx.listener({
                let range = range.clone();
                move |workspace, event: &ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        workspace.fit_panel(PanelEdge::Sidebar, range.clone(), window, cx);
                    }
                }
            }))
            .on_drag(SidebarResize, |_, _, _, cx| cx.new(|_| EmptyDragPreview));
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
                            .child(self.header(detail_width, shows_panel, window, cx)),
                    )
                    .child(div().flex_1().min_h_0().children(body)),
            });

        let panel_edge_x = sidebar_width + HAIRLINE_THICKNESS + detail_width;
        let panel = shows_panel.then(|| {
            let edge = div()
                .flex_none()
                .w(px(HAIRLINE_THICKNESS))
                .h_full()
                .bg(theme.interface_color(InterfaceColorKey::Border, InterfaceSection::FilesPanel));
            let grab = div()
                .id("files-panel-edge")
                .keeps_clicks_from_title_bar()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(
                    panel_edge_x + (HAIRLINE_THICKNESS - RESIZE_GRAB_WIDTH) / 2.0
                ))
                .w(px(RESIZE_GRAB_WIDTH))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |workspace, event: &MouseDownEvent, _, _| {
                        workspace.take_hold_of_edge(PanelEdge::FilesPanel, panel_width, event);
                    }),
                )
                .on_click(cx.listener({
                    let range = panel_range.clone();
                    move |workspace, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            let edge = PanelEdge::FilesPanel;
                            workspace.fit_panel(edge, range.clone(), window, cx);
                        }
                    }
                }))
                .on_drag(FilesPanelResize, |_, _, _, cx| cx.new(|_| EmptyDragPreview));
            (edge, self.files_panel.clone(), grab)
        });
        let (panel_edge, panel, panel_grab) = match panel {
            Some((edge, panel, grab)) => (Some(edge), Some(panel), Some(grab)),
            None => (None, None, None),
        };

        div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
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
                move |workspace, event: &DragMoveEvent<SidebarResize>, _, cx| {
                    workspace.drag_edge(event.event.position.x, range.clone(), cx);
                },
            ))
            .on_drag_move(cx.listener(
                move |workspace, event: &DragMoveEvent<FilesPanelResize>, _, cx| {
                    workspace.drag_edge(event.event.position.x, panel_range.clone(), cx);
                },
            ))
            .child(sidebar_column)
            .child(edge)
            .child(detail)
            .children(panel_edge)
            .children(panel)
            .child(grab)
            .children(panel_grab)
            .children(sheet)
            .children(switcher)
    }
}

/// A creation the detail shows in place of the selected worktree, while its
/// stage lasts.
fn creation_in_view(cx: &App) -> Option<(&Path, &WorktreeStage)> {
    let folder = shown_creation(cx)?;
    Some((folder, stage_of(folder, cx)?))
}

/// The worktree the header names and its buttons act on, mid-stage or not;
/// none under the board, which draws its own.
fn worktree_in_header(cx: &App) -> Option<&Worktree> {
    if agents::is_board_shown(cx) {
        return None;
    }
    let workspace = saved_workspace(cx)?;
    match creation_in_view(cx) {
        Some((folder, _)) => workspace.worktree(folder),
        None => workspace.selected_worktree(),
    }
}

/// What the header names: the worktree the detail is about, one still being
/// created by its branch; `None` where there is none.
fn header_text(cx: &App) -> Option<HeaderText> {
    let workspace = saved_workspace(cx)?;
    let creation = creation_in_view(cx);
    let worktree = worktree_in_header(cx);
    let (project, folder, worktree_name) = match (worktree, creation) {
        (Some(worktree), _) => (
            &worktree.project_id,
            worktree.folder(),
            display_name(workspace, worktree),
        ),
        (None, Some((folder, stage))) => (&stage.project, folder, stage.branch.clone()),
        (None, None) => return None,
    };
    let project = workspace.project(project)?;
    let renamed = worktree.filter(|it| workspace.custom_worktree_names.contains_key(it.id()));
    // A remote folder is on its host, whose home this side does not know.
    let home = project.host.is_none().then(std::env::home_dir).flatten();
    let settings = shared_settings::project_in_force(project, cx).settings;
    Some(HeaderText {
        project_name: project.name(),
        worktree_name,
        branch_beside_custom_name: renamed.map(Worktree::name),
        path: abbreviated_path(folder, home.as_deref()),
        is_project_missing: projects::is_missing(project.id(), cx),
        icon_glyph: project_glyph(settings.icon_glyph.as_deref()),
        icon_tint: icon_tint_slot(settings.icon_tint()),
    })
}

/// The worktree whose tabs the detail draws: none under a cover or a stage,
/// as `detail_body` decides. The Files panel lists it.
pub(crate) fn worktree_in_view(cx: &App) -> Option<&WorktreeId> {
    if is_detail_covered(cx) || creation_in_view(cx).is_some() {
        return None;
    }
    let selected = saved_workspace(cx)?.selected_worktree_id.as_ref()?;
    stage_of(selected, cx).is_none().then_some(selected)
}

/// The app is in front whichever of its windows has the keyboard; this one is
/// looked at while it is, unless wholly covered or minimized.
fn tell_looks(window: &Window, cx: &mut App) {
    let (is_app_in_front, is_visible) = (cx.active_window().is_some(), window.is_visible());
    notifications::set_window_looked_at(is_app_in_front && is_visible, cx);
    git_state::set_window_looks(is_app_in_front, is_visible, cx);
}

/// The Settings window's word that it came to the front or left it: leaving
/// the app from there changes nothing the workspace window is told of.
pub(crate) fn settings_came_or_left(cx: &mut App) {
    cx.defer(|cx| {
        if let Some(handle) = workspace_window(cx) {
            let _closed = handle.update(cx, Workspace::follow_looks);
        }
    });
}

/// Where New Worktree starts from: the project of the worktree in view, else
/// the only one there is.
fn project_in_view_or_only(cx: &App) -> Option<ProjectId> {
    let workspace = saved_workspace(cx)?;
    let in_view = worktree_in_view(cx).and_then(|id| workspace.worktree(id));
    match (in_view, workspace.projects.as_slice()) {
        (Some(worktree), _) => Some(worktree.project_id.clone()),
        (None, [only]) => Some(only.id().clone()),
        (None, _) => None,
    }
}

fn is_files_panel_on_screen(cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|it| it.shows_files_panel) && worktree_in_view(cx).is_some()
}

/// `None` before the workspace window opens.
pub(crate) fn workspace_window(cx: &App) -> Option<WindowHandle<Workspace>> {
    cx.windows()
        .into_iter()
        .find_map(|window| window.downcast::<Workspace>())
}

/// A worktree not opened since launch has no area, and its tabs start no shells
/// until it is shown; this starts them though nothing shows it.
pub(crate) fn start_shells_of(worktree: &WorktreeId, cx: &mut App) {
    if let Some(window) = workspace_window(cx) {
        let _window_closed = window.update(cx, |workspace, _, cx| {
            workspace.tab_area_of(worktree, cx);
        });
    }
}

/// Alerts raised before the workspace window opened, oldest first.
#[derive(Default)]
struct AlertsBeforeWindow(Vec<AlertWords>);

impl Global for AlertsBeforeWindow {}

/// An alert about what the workspace window shows, over it; one raised before
/// that window opens waits for it.
pub(crate) fn alert_in_main_window(title: &str, message: &str, cx: &mut App) {
    let words = AlertWords {
        title: title.to_owned(),
        message: message.to_owned(),
    };
    raise_over(main_window, &words, cx);
}

/// An alert over the window in front, whose click may have caused it.
pub(crate) fn alert(words: &AlertWords, cx: &mut App) {
    raise_over(window_in_front, words, cx);
}

/// In the app the desktop opens it with, or an alert where none did.
pub(crate) fn open_link(url: &str, cx: &mut App) {
    if !open_url(url, cx) {
        alert(&link_not_opened(url), cx);
    }
}

fn raise_over(window: fn(&App) -> Option<AnyWindowHandle>, words: &AlertWords, cx: &mut App) {
    if hold_for_request(words, cx) {
        return;
    }
    if workspace_window(cx).is_none() {
        let waiting = cx.default_global::<AlertsBeforeWindow>();
        return waiting.0.push(words.clone());
    }
    // A click's handler holds the window, which cannot be asked again until it ends.
    let words = words.clone();
    cx.defer(move |cx| {
        if let Some(window) = window(cx) {
            drop(show_over(window, &words, cx));
        }
    });
}

fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    workspace_window(cx).map(AnyWindowHandle::from)
}

/// Settings while it has the keyboard, else the workspace window.
fn window_in_front(cx: &App) -> Option<AnyWindowHandle> {
    if settings::is_in_front(cx) {
        cx.active_window()
    } else {
        main_window(cx)
    }
}

fn show_over(
    window: AnyWindowHandle,
    words: &AlertWords,
    cx: &mut App,
) -> Option<impl Future<Output = ()> + use<>> {
    window
        .update(cx, |_, window, cx| {
            show_alert(&words.title, &words.message, window, cx)
        })
        .ok()
}

#[cfg(test)]
pub(crate) fn alerts_before_window_for_test(cx: &App) -> Vec<AlertWords> {
    cx.try_global::<AlertsBeforeWindow>()
        .map(|waiting| waiting.0.clone())
        .unwrap_or_default()
}

pub(crate) fn show_alerts_before_window(cx: &mut App) {
    for words in std::mem::take(&mut cx.default_global::<AlertsBeforeWindow>().0) {
        drop(alert_until_answered(&words, cx));
    }
}

/// Over the workspace window, with what its answer arrives on.
pub(crate) fn alert_until_answered(
    words: &AlertWords,
    cx: &mut App,
) -> Option<impl Future<Output = ()> + use<>> {
    show_over(main_window(cx)?, words, cx)
}

pub(crate) fn ask_before_pasting(text: String, pane: Entity<TerminalPane>, cx: &mut App) {
    let Some(handle) = workspace_window(cx) else {
        return;
    };
    let _closed = handle.update(cx, |workspace, window, cx| {
        workspace.open_unsafe_paste_sheet(text, &pane, window, cx);
    });
}

/// A new connection to `host` has been told no worktree is seen, so each
/// window showing one of its worktrees tells it again at its next draw.
pub(crate) fn host_reconnected(host: &str, cx: &mut App) {
    for window in cx.windows() {
        let Some(window) = window.downcast::<Workspace>() else {
            continue;
        };
        let _closed = window.update(cx, |workspace, _, cx| {
            if let Some((Some(seen_host), _)) = &workspace.seen_worktree
                && seen_host == host
            {
                workspace.seen_worktree = None;
                cx.notify();
            }
        });
    }
}

fn send_seen_worktree(host: Option<&str>, worktree: Option<WorktreeId>, cx: &App) {
    let Some(client) = Hosts::client(host, cx) else {
        return;
    };
    let sent = client.set_seen_worktree(worktree);
    cx.background_spawn(async move {
        if let Err(error) = sent.await {
            log_error("telling a host which worktree is looked at", &error);
        }
    })
    .detach();
}
