//! A worktree's groups side by side, each a strip over its shown tab's panes,
//! or the placeholder while it has no tab; it answers the tab and pane commands.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    Action, App, Bounds, Context, Entity, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, Pixels, Point, Render, ScrollHandle, Subscription, Window, div, point,
    prelude::*, px,
};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::tabs::{
    AllChangesScroll, FileTabScroll, GroupId, TabId, TabRef, TerminalTab,
};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_daemon::{SessionState, WorkerSummary};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::kept_drawing::KeptDrawing;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::tab_stepping::is_keyboard_free;
use multishell_ui::components::text_field::{
    TextField, TextFieldColors, TextFieldEvent, recolor_with_theme,
};
use multishell_ui::key_binding::Shortcut;
use multishell_ui::motion::{Glide, Slides};
use multishell_ui::theme::{InterfaceSection, Theme};

use super::closing::Closing;
use super::navigation::{
    TabPosition, neighbouring_group, neighbouring_pane, numbered_panes, tab_at,
};
use super::open_panes::OpenPanes;
use super::split_drag::{SplitDrag, save_split_weights};
use super::strip_content::StripContent;
use super::tab_drag::{Band, TabDragState, TabHome, shuffled_order};
use super::tab_menus::OpenTabMenu;
use super::tab_title::pane_title;
use crate::agent_launch::open_agent_tab;
use crate::agent_launch::{open_default_tab, open_preferred_agent_tab};
use crate::agents;
use crate::files::{AllChangesTab, FileTab, LitFileMoved};
use crate::find::HasFindBar;
use crate::menus::{FindInView, TabInView};
use crate::review_comments::ReviewComments;
use crate::terminal::TerminalPane;
use crate::words::t;
use crate::workspace_state::{WorkspaceState, change, change_if_changed, saved_workspace};
use crate::worktrees::require_folder;

/// Cmd+1 to Cmd+8 show that tab of the focused group, Cmd+9 its last.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = tabs, no_json)]
pub(crate) struct ShowTab {
    pub(crate) position: TabPosition,
}

pub(crate) fn show_tab_shortcuts() -> Vec<Shortcut> {
    let show = |position| Box::new(ShowTab { position });
    vec![
        ("secondary-1", show(TabPosition::Number(1))),
        ("secondary-2", show(TabPosition::Number(2))),
        ("secondary-3", show(TabPosition::Number(3))),
        ("secondary-4", show(TabPosition::Number(4))),
        ("secondary-5", show(TabPosition::Number(5))),
        ("secondary-6", show(TabPosition::Number(6))),
        ("secondary-7", show(TabPosition::Number(7))),
        ("secondary-8", show(TabPosition::Number(8))),
        ("secondary-9", show(TabPosition::Last)),
    ]
}

pub(crate) struct TabArea {
    worktree: WorktreeId,
    pub(super) panes: Entity<OpenPanes>,
    focus_handle: FocusHandle,
    /// Set by the workspace, which lays out the columns, so each strip fits
    /// its tabs without measuring itself a frame late.
    width: f32,
    pub(super) strips: HashMap<GroupId, StripScroll>,
    pub(super) hovered: Option<TabId>,
    pub(super) hovered_split: Option<(GroupId, SplitAxis)>,
    pub(super) rename: Option<Rename>,
    pub(super) tab_drag: Option<TabDragState>,
    pub(super) slides: Slides<TabId>,
    pub(super) split_drag: Option<SplitDrag>,
    /// Where the left button last went down, which a divider's drag is measured from.
    pub(super) pressed_at: Point<Pixels>,
    pub(super) menu: Option<OpenTabMenu>,
    /// What was last handed the keyboard, so a change to the active pane or
    /// file tab moves it and nothing else does.
    keyboard_holder: Option<KeyboardHolder>,
    file_tabs: HashMap<TabId, Entity<FileTab>>,
    all_changes_tabs: HashMap<TabId, Entity<AllChangesTab>>,
    _follows_store: Subscription,
    _follows_comments: Subscription,
}

/// The focused group's shown tab's focused pane, or that tab where it has none.
#[derive(Clone, Copy, Debug, PartialEq)]
enum KeyboardHolder {
    Pane(PaneId),
    Tab(TabId),
}

/// One strip's scroller and its last drawing.
#[derive(Default)]
pub(super) struct StripScroll {
    pub(super) handle: ScrollHandle,
    /// The shown tab it last scrolled into view; `None` while every tab fits.
    pub(super) revealed: Option<TabId>,
    pub(super) glide: Option<Glide>,
    pub(super) drawing: KeptDrawing<TabArea, StripContent>,
}

impl StripScroll {
    pub(super) fn offset(&self) -> f32 {
        -f32::from(self.handle.offset().x)
    }

    pub(super) fn set_offset(&self, offset: f32) {
        self.handle.set_offset(point(px(-offset), px(0.0)));
    }

    pub(super) fn glide_to(&mut self, offset: f32, now: Instant) {
        self.glide = Some(Glide::scrolling(self.offset(), offset, now));
    }

    pub(super) fn follow_glide(&mut self, now: Instant) {
        if let Some(glide) = self.glide {
            self.set_offset(glide.at(now));
            self.glide = Some(glide).filter(|glide| !glide.is_over(now));
        }
    }
}

/// One pane as the sidebar's rows under the selected worktree show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PaneRow {
    /// What the helper names the pane by.
    pub(crate) pane: PaneId,
    /// Which pane of a split tab it is.
    pub(crate) number: Option<usize>,
    /// How many panes its tab has.
    pub(crate) pane_count: usize,
    pub(crate) title: String,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_focused: bool,
    pub(crate) agent: Option<String>,
    pub(crate) is_action: bool,
    /// When the state began, for the row's time in it.
    pub(crate) since: Option<ContinuousInstant>,
    pub(crate) workers: Vec<WorkerSummary>,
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

/// A tab's title swapped for a text field.
pub(super) struct Rename {
    pub(super) tab: TabId,
    pub(super) field: Entity<TextField>,
    _heard: [Subscription; 2],
}

/// A tab as its strip draws it.
#[derive(Clone, PartialEq)]
pub(super) enum StripTab {
    Terminal(TerminalTab),
    File {
        id: TabId,
        title: String,
        path: String,
    },
    AllChanges {
        id: TabId,
    },
}

impl StripTab {
    pub(super) fn id(&self) -> TabId {
        match self {
            StripTab::Terminal(tab) => tab.id,
            StripTab::File { id, .. } | StripTab::AllChanges { id } => *id,
        }
    }
}

/// A group as one render draws it.
#[derive(Clone, PartialEq)]
pub(super) struct GroupView {
    pub(super) id: GroupId,
    pub(super) weight: f64,
    pub(super) tabs: Vec<StripTab>,
    pub(super) shown: Option<TabId>,
    pub(super) is_focused: bool,
}

impl GroupView {
    pub(super) fn tab_ids(&self) -> Vec<TabId> {
        self.tabs.iter().map(StripTab::id).collect()
    }

    pub(super) fn shown_tab(&self) -> Option<&StripTab> {
        self.tabs.iter().find(|tab| Some(tab.id()) == self.shown)
    }

    pub(super) fn shown_terminal_tab(&self) -> Option<&TerminalTab> {
        match self.shown_tab()? {
            StripTab::Terminal(tab) => Some(tab),
            StripTab::File { .. } | StripTab::AllChanges { .. } => None,
        }
    }
}

/// The worktree's groups in order, each with its tabs of every kind.
fn group_views(workspace: &SavedWorkspace, worktree: &WorktreeId) -> Vec<GroupView> {
    let focused = workspace.focused_group(worktree).map(|group| group.id);
    workspace
        .groups_in(worktree)
        .map(|group| GroupView {
            id: group.id,
            weight: group.weight,
            tabs: workspace
                .tabs_in_group(group.id)
                .into_iter()
                .map(|tab| match tab {
                    TabRef::Terminal(tab) => StripTab::Terminal(tab.clone()),
                    TabRef::File(tab) => StripTab::File {
                        id: tab.id,
                        title: workspace.file_tab_title(tab),
                        path: tab.path.clone(),
                    },
                    TabRef::AllChanges(tab) => StripTab::AllChanges { id: tab.id },
                })
                .collect(),
            shown: group.shown_tab_id,
            is_focused: focused == Some(group.id),
        })
        .collect()
}

impl TabArea {
    pub(crate) fn new(
        worktree: WorktreeId,
        panes: Entity<OpenPanes>,
        cx: &mut Context<TabArea>,
    ) -> TabArea {
        TabArea {
            worktree,
            panes,
            focus_handle: cx.focus_handle(),
            width: 0.0,
            strips: HashMap::new(),
            hovered: None,
            hovered_split: None,
            rename: None,
            tab_drag: None,
            slides: Slides::default(),
            split_drag: None,
            pressed_at: Point::default(),
            menu: None,
            keyboard_holder: None,
            file_tabs: HashMap::new(),
            all_changes_tabs: HashMap::new(),
            _follows_store: cx.observe_global::<WorkspaceState>(TabArea::settle_file_views),
            _follows_comments: cx.observe_global::<ReviewComments>(|_, cx| cx.notify()),
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub(crate) fn width(&self) -> f32 {
        self.width
    }

    pub(super) fn worktree(&self) -> &WorktreeId {
        &self.worktree
    }

    pub(super) fn tab_state(&self, tab: &TerminalTab, cx: &App) -> Option<SessionState> {
        self.panes.read(cx).state_of_tab(tab)
    }

    /// Its focused pane's.
    pub(super) fn tab_title(&self, tab: &TerminalTab, cx: &App) -> String {
        self.pane_title(tab, tab.focused_session_id, cx)
    }

    fn pane_title(&self, tab: &TerminalTab, pane: PaneId, cx: &App) -> String {
        let saved = saved_workspace(cx).and_then(|workspace| workspace.session(pane));
        pane_title(tab, saved, self.panes.read(cx).summary(pane), cx)
    }

    /// Each pane in tab order, as the sidebar lists them under the worktree.
    pub(crate) fn pane_rows(&self, cx: &App) -> Vec<PaneRow> {
        let Some(workspace) = saved_workspace(cx) else {
            return Vec::new();
        };
        let active = active_pane(workspace, &self.worktree);
        let mut rows = Vec::new();
        for tab in terminal_tabs_in_strip_order(workspace, &self.worktree) {
            for (pane, number) in numbered_panes(tab) {
                let summary = self.panes.read(cx).summary(pane);
                let session = workspace.session(pane);
                rows.push(PaneRow {
                    pane,
                    number,
                    pane_count: tab.session_ids().len(),
                    title: self.pane_title(tab, pane, cx),
                    state: summary.and_then(|summary| summary.state),
                    is_focused: active == Some(pane),
                    agent: agents::agent_at_prompt(summary, session).map(str::to_owned),
                    is_action: session.is_some_and(|session| session.action_name.is_some()),
                    since: summary
                        .and_then(|summary| agents::began_for(pane, summary.detail.age, cx)),
                    workers: summary
                        .map(|summary| summary.detail.workers.clone())
                        .unwrap_or_default(),
                });
            }
        }
        rows
    }

    /// A click on a tab's state dot clears every pane's the dot stands for.
    pub(super) fn clear_state(&self, tab: &TerminalTab, cx: &App) {
        self.panes.read(cx).clear_states(tab.session_ids(), cx);
    }

    pub(super) fn open_tab(&mut self, group: Option<GroupId>, cx: &mut Context<TabArea>) {
        let worktree = self.worktree.clone();
        if require_folder(&worktree, cx) {
            change(cx, |store| store.open_tab(&worktree, group, None));
        }
    }

    pub(super) fn open_agent_tab(
        &mut self,
        group: Option<GroupId>,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if require_folder(&self.worktree, cx) {
            open_agent_tab(&self.worktree, group, agent, None, cx);
            self.take_keyboard(window, cx);
        }
    }

    pub(super) fn forget_closed_tab(&mut self, id: TabId) {
        if self.rename.as_ref().is_some_and(|rename| rename.tab == id) {
            self.rename = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
    }

    pub(super) fn show_tab(&mut self, id: TabId, cx: &mut Context<TabArea>) {
        change_if_changed(cx, |store| store.activate_tab(id));
    }

    pub(super) fn split_tab(&mut self, tab: TabId, axis: SplitAxis, cx: &mut Context<TabArea>) {
        if require_folder(&self.worktree, cx) {
            change(cx, |store| store.split_focused_pane(tab, axis));
        }
    }

    pub(super) fn active_terminal_tab(&self, cx: &App) -> Option<TerminalTab> {
        saved_workspace(cx)?.active_tab(&self.worktree).cloned()
    }

    /// The focused group's shown tab, of any kind.
    pub(super) fn tab_in_front<'a>(&self, cx: &'a App) -> Option<TabRef<'a>> {
        let workspace = saved_workspace(cx)?;
        workspace.tab_ref(workspace.focused_group(&self.worktree)?.shown_tab_id?)
    }

    /// What the menus' items for a tab are greyed by; `None` with no tab.
    pub(crate) fn tab_in_view(&self, window: &Window, cx: &App) -> Option<TabInView> {
        let workspace = saved_workspace(cx)?;
        let tab = self.tab_in_front(cx)?;
        let find = match tab {
            TabRef::Terminal(tab) => self
                .pane_to_find_in(tab, window, cx)
                .map(|pane| pane.read(cx).find_bar_text().is_some()),
            TabRef::File(tab) => self
                .file_tabs
                .get(&tab.id)
                .map(|view| view.read(cx))
                .filter(|view| view.takes_find(cx))
                .map(|view| view.find_bar_text().is_some()),
            TabRef::AllChanges(tab) => self
                .all_changes_tabs
                .get(&tab.id)
                .map(|view| view.read(cx).find_bar_text().is_some()),
        };
        Some(TabInView {
            is_terminal: matches!(tab, TabRef::Terminal(_)),
            is_split: matches!(tab, TabRef::Terminal(tab) if tab.session_ids().len() > 1),
            has_neighbour: workspace.tabs_in_group(tab.group_id()).len() > 1,
            has_other_group: workspace.groups_in(&self.worktree).count() > 1,
            find: find.map(|is_bar_up| FindInView { is_bar_up }),
        })
    }

    /// A menu's command for the tab in front, wherever the keyboard is. What
    /// opens or moves hands the keyboard to the pane or tab it ends on.
    pub(crate) fn run_menu_command(
        &mut self,
        command: ShortcutCommand,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        use ShortcutCommand::*;
        match command {
            ClosePane => return self.close_active_pane(window, cx),
            CloseTab => return self.close_tab_in_front(window, cx),
            CloseFind | Find | FindNext | FindPrevious => return self.find(command, window, cx),
            NewAgentTab if require_folder(&self.worktree, cx) => {
                open_preferred_agent_tab(&self.worktree, cx);
            }
            NewShellTab => self.open_tab(None, cx),
            NewTab if require_folder(&self.worktree, cx) => {
                open_default_tab(&self.worktree, cx);
            }
            SplitDown => self.split_active_terminal_tab(SplitAxis::Vertical, cx),
            SplitRight => self.split_active_terminal_tab(SplitAxis::Horizontal, cx),
            FocusNextPane => self.focus_neighbouring_pane(CycleDirection::Next, cx),
            FocusPreviousPane => self.focus_neighbouring_pane(CycleDirection::Previous, cx),
            FocusNextGroup => self.focus_neighbouring_group(CycleDirection::Next, cx),
            FocusPreviousGroup => self.focus_neighbouring_group(CycleDirection::Previous, cx),
            MoveTabToNewGroup => self.move_tab_in_front_to_new_group(cx),
            NextTab => self.show_neighbouring_tab(CycleDirection::Next, cx),
            PreviousTab => self.show_neighbouring_tab(CycleDirection::Previous, cx),
            _ => return,
        }
        self.take_keyboard(window, cx);
    }

    /// The pane or tab in front has the keyboard now, whatever had it. One just
    /// opened has no view yet, so the next draw passes it on.
    pub(crate) fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        self.keyboard_holder = None;
        self.focus_active_pane(window, cx);
        if self.keyboard_holder.is_none() {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// The pane whose find field has the keyboard, else the focused one: a click
    /// into a field moves the tab's focus nowhere.
    fn pane_to_find_in<'a>(
        &self,
        tab: &TerminalTab,
        window: &Window,
        cx: &'a App,
    ) -> Option<&'a Entity<TerminalPane>> {
        let panes = self.panes.read(cx);
        let in_tab = tab.session_ids().into_iter();
        let typed_in = in_tab
            .filter_map(|id| panes.pane(id))
            .find(|pane| pane.read(cx).is_find_field_focused(window, cx));
        typed_in.or_else(|| panes.pane(tab.focused_session_id))
    }

    fn find(&self, command: ShortcutCommand, window: &mut Window, cx: &mut Context<TabArea>) {
        let step = match command {
            ShortcutCommand::FindPrevious => CycleDirection::Previous,
            _ => CycleDirection::Next,
        };
        let opens = command == ShortcutCommand::Find;
        let closes = command == ShortcutCommand::CloseFind;
        match self.tab_in_front(cx) {
            Some(TabRef::Terminal(tab)) => {
                if let Some(pane) = self.pane_to_find_in(tab, window, cx).cloned() {
                    pane.update(cx, |pane, cx| match (opens, closes) {
                        (true, _) => pane.open_find(window, cx),
                        (_, true) => pane.close_find(window, cx),
                        _ => pane.step_find(step, cx),
                    });
                }
            }
            Some(TabRef::File(tab)) => {
                if let Some(view) = self.file_tabs.get(&tab.id).cloned() {
                    view.update(cx, |view, cx| match (opens, closes) {
                        (true, _) => view.open_find_on_selection(window, cx),
                        (_, true) => view.close_find(window, cx),
                        _ => view.step_find(step, cx),
                    });
                }
            }
            Some(TabRef::AllChanges(tab)) => {
                if let Some(view) = self.all_changes_tabs.get(&tab.id).cloned() {
                    view.update(cx, |view, cx| match (opens, closes) {
                        (true, _) => view.open_find(window, cx),
                        (_, true) => view.close_find(window, cx),
                        _ => view.step_find(step, cx),
                    });
                }
            }
            None => {}
        }
    }

    /// A file or All changes tab has no panes, so it closes whole.
    fn close_active_pane(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        match self.tab_in_front(cx) {
            Some(TabRef::Terminal(tab)) => {
                let pane = tab.focused_session_id;
                self.request_close(Closing::Pane(pane), window, cx);
            }
            Some(TabRef::File(_) | TabRef::AllChanges(_)) => self.close_tab_in_front(window, cx),
            None => {}
        }
    }

    fn close_tab_in_front(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        if let Some(id) = self.tab_in_front(cx).map(|tab| tab.id()) {
            self.close_tab(id, window, cx);
        }
    }

    fn split_active_terminal_tab(&mut self, axis: SplitAxis, cx: &mut Context<TabArea>) {
        if let Some(tab) = self.active_terminal_tab(cx) {
            self.split_tab(tab.id, axis, cx);
        }
    }

    fn focus_neighbouring_pane(&mut self, direction: CycleDirection, cx: &mut Context<TabArea>) {
        let next = self
            .active_terminal_tab(cx)
            .and_then(|tab| neighbouring_pane(&tab, direction));
        if let Some(next) = next {
            change_if_changed(cx, |store| store.focus_session(next));
        }
    }

    fn focus_neighbouring_group(&mut self, direction: CycleDirection, cx: &mut Context<TabArea>) {
        let next = saved_workspace(cx)
            .and_then(|workspace| neighbouring_group(workspace, &self.worktree, direction));
        if let Some(next) = next {
            self.focus_group(next, cx);
        }
    }

    pub(super) fn focus_group(&mut self, id: GroupId, cx: &mut Context<TabArea>) {
        change_if_changed(cx, |store| store.focus_group(id));
    }

    /// The tab in front beside its group, which gives up half its width.
    fn move_tab_in_front_to_new_group(&mut self, cx: &mut Context<TabArea>) {
        let in_front = self.tab_in_front(cx).map(|tab| (tab.id(), tab.group_id()));
        if let Some((id, group)) = in_front {
            change_if_changed(cx, |store| {
                store
                    .move_tab_to_new_group(id, TabPlacement::After, group)
                    .is_some()
            });
        }
    }

    pub(crate) fn show_tab_at(&mut self, position: TabPosition, cx: &mut Context<TabArea>) {
        let picked = saved_workspace(cx).and_then(|workspace| {
            let group = workspace.focused_group(&self.worktree)?;
            let strip: Vec<TabId> = workspace
                .tabs_in_group(group.id)
                .iter()
                .map(TabRef::id)
                .collect();
            tab_at(&strip, position)
        });
        if let Some(id) = picked {
            self.show_tab(id, cx);
        }
    }

    fn show_neighbouring_tab(&mut self, direction: CycleDirection, cx: &mut Context<TabArea>) {
        let next = saved_workspace(cx).and_then(|workspace| {
            let shown = workspace.focused_group(&self.worktree)?.shown_tab_id?;
            Some(workspace.neighbour_of_tab(shown, direction)?.id())
        });
        if let Some(next) = next {
            self.show_tab(next, cx);
        }
    }

    /// A double click on a tab: its title swaps for a field holding it.
    pub(super) fn begin_renaming(
        &mut self,
        tab: &TerminalTab,
        is_shown: bool,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let id = tab.id;
        let theme = cx.global::<Appearance>().theme;
        let section = if is_shown {
            InterfaceSection::TerminalTab
        } else {
            InterfaceSection::TabBar
        };
        let colors_in = move |theme: &Theme| TextFieldColors::of(theme, section);
        let title = self.tab_title(tab, cx);
        let field = cx.new(|cx| {
            TextField::new(colors_in(theme), window, cx)
                .with_text(&title)
                .with_placeholder(t!("tab-name-prompt").into())
                .commits_when_left()
        });
        let focus_handle = field.focus_handle(cx);
        window.focus(&focus_handle, cx);
        let events = cx.subscribe_in(&field, window, move |area, _, event, window, cx| {
            area.end_renaming(id, event, window, cx);
        });
        let theme_changes = recolor_with_theme(&field, colors_in, cx);
        self.rename = Some(Rename {
            tab: id,
            field,
            _heard: [events, theme_changes],
        });
        cx.notify();
    }

    /// From the command line, a keybind or the tab's menu: this tab's open name
    /// field goes, another tab's stays.
    pub(crate) fn rename_from_outside(
        &mut self,
        id: TabId,
        title: Option<&str>,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if let Some(rename) = self.rename.take_if(|rename| rename.tab == id) {
            self.take_keyboard_from_name_field(&rename, window, cx);
        }
        change(cx, |store| store.set_custom_title(id, title));
        cx.notify();
    }

    pub(crate) fn is_renaming_a_tab(&self) -> bool {
        self.rename.is_some()
    }

    /// The name field's Escape, where one is open.
    pub(crate) fn cancel_renaming(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        if let Some(id) = self.rename.as_ref().map(|rename| rename.tab) {
            self.end_renaming(id, &TextFieldEvent::Cancel, window, cx);
        }
    }

    /// Ignored once the edit has ended, so the blur an Escape causes does not
    /// commit what the Escape threw away.
    fn end_renaming(
        &mut self,
        id: TabId,
        event: &TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if matches!(event, TextFieldEvent::Changed(_)) {
            return;
        }
        let Some(rename) = self.rename.take_if(|rename| rename.tab == id) else {
            return;
        };
        if let TextFieldEvent::Commit(name) = event {
            change(cx, |store| store.set_custom_title(id, Some(name)));
        }
        self.take_keyboard_from_name_field(&rename, window, cx);
        cx.notify();
    }

    /// A field left for another field or pane leaves the keyboard there. One
    /// whose window went behind another still holds it, for the pane to take.
    fn take_keyboard_from_name_field(
        &mut self,
        rename: &Rename,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if rename.field.focus_handle(cx).is_focused(window) || is_keyboard_free(window, cx) {
            self.keyboard_holder = None;
            self.focus_active_pane(window, cx);
        }
    }

    /// Covered, its pane is neither seen nor typed in. Drawn again, it takes
    /// the keyboard back where nothing else has it.
    pub(crate) fn give_up_keyboard(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        if self.focus_handle.contains_focused(window, cx) {
            window.blur(cx);
        }
        self.keyboard_holder = None;
    }

    /// The tab passing over `anchor` in its own strip moves there at once, so the
    /// strip shows where it would land; its order before and after, where it moved.
    pub(super) fn shuffle(
        &mut self,
        id: TabId,
        placement: TabPlacement,
        anchor: TabId,
        cx: &mut App,
    ) -> Option<(Vec<TabId>, Vec<TabId>)> {
        let before = strip_holding(saved_workspace(cx)?, id);
        let after = shuffled_order(&before, id, placement, anchor)?;
        change_if_changed(cx, |store| store.move_tab(id, placement, anchor))
            .then_some((before, after))
    }

    pub(crate) fn is_dragging_a_tab(&self, cx: &App) -> bool {
        self.tab_drag.is_some() && cx.has_active_drag()
    }

    /// A drag starting on one of this area's tabs.
    pub(super) fn begin_tab_drag(&mut self, id: TabId, strip: &[TabId]) {
        if self.tab_drag.as_ref().and_then(|drag| drag.tab) != Some(id) {
            self.tab_drag = Some(TabDragState::begin(id, TabHome::in_strip(strip, id)));
        }
    }

    /// A release the area takes. A move refused puts the tab back where its
    /// drag began; its own strip keeps it where the shuffle left it.
    pub(super) fn drop_tab(
        &mut self,
        drop: TabDrop,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let Some(TabDragState {
            tab: Some(id),
            home,
            ..
        }) = self.tab_drag.take()
        else {
            return;
        };
        cx.notify();
        cx.defer_in(window, move |area, window, cx| {
            let stays = matches!(drop, TabDrop::OwnStrip)
                && saved_workspace(cx).is_some_and(|workspace| workspace.tab_ref(id).is_some());
            let moved = change_if_changed(cx, |store| match drop {
                TabDrop::OwnStrip => false,
                TabDrop::Tab(anchor, placement) => store.move_tab(id, placement, anchor),
                TabDrop::Strip(group) | TabDrop::Area(group) => store.move_tab_to_end_of(id, group),
                TabDrop::Band(band) => store
                    .move_tab_to_new_group(id, band.placement, band.group)
                    .is_some(),
            });
            if stays || moved {
                area.take_keyboard(window, cx);
            } else {
                area.slides.stop();
                put_back(id, &home, cx);
            }
        });
    }

    /// Drags that ended where nothing took them: a tab goes back, and a
    /// divider keeps where it was let go.
    fn settle_drags(&mut self, cx: &mut Context<TabArea>) {
        if cx.has_active_drag() {
            return;
        }
        if let Some(TabDragState {
            tab: Some(id),
            home,
            ..
        }) = self.tab_drag.take()
        {
            self.slides.stop();
            cx.defer(move |cx| put_back(id, &home, cx));
        }
        if let Some(drag) = self.split_drag.take() {
            let worktree = self.worktree.clone();
            cx.defer(move |cx| {
                let Some((owner, weights)) =
                    saved_workspace(cx).and_then(|it| drag.ended_in(it, &worktree))
                else {
                    return;
                };
                save_split_weights(&owner, &weights, &worktree, cx);
            });
        }
    }

    /// The active pane takes the keyboard once it changes, so a split, a
    /// close or a helper's request moves it, while it stays in this area.
    fn follow_active_pane(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        let holder = self.keyboard_holder_now(cx);
        if holder == self.keyboard_holder || self.rename.is_some() {
            return;
        }
        let holds_keyboard =
            self.focus_handle.contains_focused(window, cx) || is_keyboard_free(window, cx);
        if holds_keyboard {
            self.focus_active_pane(window, cx);
        }
    }

    fn keyboard_holder_now(&self, cx: &App) -> Option<KeyboardHolder> {
        let workspace = saved_workspace(cx)?;
        if let Some(pane) = active_pane(workspace, &self.worktree) {
            return Some(KeyboardHolder::Pane(pane));
        }
        let shown = workspace.focused_group(&self.worktree)?.shown_tab_id?;
        Some(KeyboardHolder::Tab(shown))
    }

    fn focus_active_pane(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        let holder = self.keyboard_holder_now(cx);
        let handle = match holder.and_then(|holder| self.handle_of(holder, cx)) {
            Some(handle) => handle,
            None if matches!(holder, Some(KeyboardHolder::Pane(_))) => return,
            None => self.focus_handle.clone(),
        };
        // A file tab's find field opened with it keeps the keyboard.
        if !handle.contains_focused(window, cx) {
            window.focus(&handle, cx);
        }
        self.keyboard_holder = holder;
    }

    /// A view for each of the worktree's file and All changes tabs, read while it is
    /// in front of its group in the worktree shown.
    pub(crate) fn settle_file_views(&mut self, cx: &mut Context<TabArea>) {
        self.settle_file_tabs(cx);
        self.settle_all_changes_tabs(cx);
    }

    fn settle_file_tabs(&mut self, cx: &mut Context<TabArea>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let is_selected = workspace.selected_worktree_id.as_ref() == Some(&self.worktree);
        let tabs: Vec<(TabId, String, Option<FileTabScroll>, bool)> = workspace
            .file_tabs
            .iter()
            .filter(|tab| tab.worktree_id == self.worktree)
            .map(|tab| {
                let is_in_front = is_selected && workspace.is_shown_in_group(tab.id, tab.group_id);
                (tab.id, tab.path.clone(), tab.scroll, is_in_front)
            })
            .collect();
        self.file_tabs
            .retain(|id, _| tabs.iter().any(|(tab, _, _, _)| tab == id));
        for (id, path, scroll, is_in_front) in tabs {
            let worktree = self.worktree.clone();
            let view = self
                .file_tabs
                .entry(id)
                .or_insert_with(|| cx.new(|cx| FileTab::new(id, worktree, path, scroll, cx)))
                .clone();
            view.update(cx, |view, cx| view.set_in_front(is_in_front, cx));
        }
    }

    fn settle_all_changes_tabs(&mut self, cx: &mut Context<TabArea>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let is_selected = workspace.selected_worktree_id.as_ref() == Some(&self.worktree);
        let tabs: Vec<(TabId, Option<AllChangesScroll>, bool)> = workspace
            .all_changes_tabs
            .iter()
            .filter(|tab| tab.worktree_id == self.worktree)
            .map(|tab| {
                let is_in_front = is_selected && workspace.is_shown_in_group(tab.id, tab.group_id);
                (tab.id, tab.scroll.clone(), is_in_front)
            })
            .collect();
        self.all_changes_tabs
            .retain(|id, _| tabs.iter().any(|(tab, _, _)| tab == id));
        for (id, scroll, is_in_front) in tabs {
            let view = match self.all_changes_tabs.get(&id) {
                Some(view) => view.clone(),
                None => {
                    let worktree = self.worktree.clone();
                    let view = cx.new(|cx| AllChangesTab::new(worktree, cx).left_at(scroll));
                    // The workspace, observing the area, lights the tab's file in Changes.
                    cx.subscribe(&view, |_, _, _: &LitFileMoved, cx| cx.notify())
                        .detach();
                    self.all_changes_tabs.insert(id, view.clone());
                    view
                }
            };
            view.update(cx, |view, cx| view.set_in_front(is_in_front, cx));
        }
    }

    pub(crate) fn file_tab(&self, id: TabId) -> Option<&Entity<FileTab>> {
        self.file_tabs.get(&id)
    }

    pub(crate) fn all_changes_tab(&self, id: TabId) -> Option<&Entity<AllChangesTab>> {
        self.all_changes_tabs.get(&id)
    }

    /// What its file and All changes tabs keep of the files they show.
    pub(crate) fn file_content_memory(&self, cx: &App) -> u64 {
        let files = self.file_tabs.values();
        let all_changes = self.all_changes_tabs.values();
        files
            .map(|tab| tab.read(cx).content_memory())
            .chain(all_changes.map(|tab| tab.read(cx).content_memory()))
            .sum()
    }

    fn handle_of(&self, holder: KeyboardHolder, cx: &App) -> Option<FocusHandle> {
        match holder {
            KeyboardHolder::Pane(id) => {
                let pane = self.panes.read(cx).pane(id)?;
                Some(pane.focus_handle(cx))
            }
            KeyboardHolder::Tab(id) => self.tab_focus_handle(id, cx),
        }
    }

    fn tab_focus_handle(&self, id: TabId, cx: &App) -> Option<FocusHandle> {
        match (self.file_tabs.get(&id), self.all_changes_tabs.get(&id)) {
            (Some(view), _) => Some(view.focus_handle(cx)),
            (None, Some(view)) => Some(view.focus_handle(cx)),
            (None, None) => None,
        }
    }
}

/// Where a dragged tab is let go inside an area.
#[derive(Clone, Copy, Debug)]
pub(super) enum TabDrop {
    /// The shuffle has already put it where it was let go.
    OwnStrip,
    Tab(TabId, TabPlacement),
    /// Another group's strip clear of its tabs.
    Strip(GroupId),
    /// A group's body away from its bands.
    Area(GroupId),
    Band(Band),
}

/// Back between the neighbours it had as its drag began.
fn put_back(id: TabId, home: &TabHome, cx: &mut App) {
    change_if_changed(cx, |store| {
        let strip = strip_holding(store.workspace(), id);
        let way_back = home.way_back(&strip).filter(|(placement, anchor)| {
            shuffled_order(&strip, id, *placement, *anchor).is_some()
        });
        way_back.is_some_and(|(placement, anchor)| store.move_tab(id, placement, anchor))
    });
}

/// The tab's own group's, in order; empty once the tab has gone.
fn strip_holding(workspace: &SavedWorkspace, id: TabId) -> Vec<TabId> {
    let tabs = workspace
        .tab_ref(id)
        .map(|tab| workspace.tabs_in_group(tab.group_id()));
    tabs.unwrap_or_default().iter().map(TabRef::id).collect()
}

/// The focused group's shown tab's focused pane: the one the keyboard is in.
pub(crate) fn active_pane(workspace: &SavedWorkspace, worktree: &WorktreeId) -> Option<PaneId> {
    workspace
        .active_tab(worktree)
        .map(|tab| tab.focused_session_id)
}

impl Focusable for TabArea {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.keyboard_holder_now(cx)
            .and_then(|holder| self.handle_of(holder, cx))
            .unwrap_or_else(|| self.focus_handle.clone())
    }
}

impl Render for TabArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TabArea>) -> impl IntoElement {
        self.settle_drags(cx);
        self.follow_active_pane(window, cx);
        let groups = saved_workspace(cx)
            .map(|workspace| group_views(workspace, &self.worktree))
            .unwrap_or_default();
        self.strips
            .retain(|id, _| groups.iter().any(|group| group.id == *id));
        let has_tabs = groups.iter().any(|group| !group.tabs.is_empty());
        let now = cx.background_executor().now();
        self.slides.forget_finished(now);
        let groups_row = has_tabs.then(|| self.groups_row(&groups, window, cx));
        if self.slides.is_moving() || self.strips.values().any(|strip| strip.glide.is_some()) {
            window.request_animation_frame();
        }
        div()
            .track_focus(&self.focus_handle)
            // Tab in a pane is its program's.
            .when(!has_tabs, KeyboardView::moves_tab_on)
            // A focusable element takes the keyboard on any press, and one on a
            // divider or an arrow is to leave it where it is.
            .on_any_mouse_down(cx.listener(|area, event: &MouseDownEvent, window, _| {
                window.prevent_default();
                if event.button == MouseButton::Left {
                    area.pressed_at = event.position;
                }
            }))
            .flex()
            .flex_row()
            .size_full()
            .map(|area| match groups_row {
                Some(row) => area.child(row).children(self.tab_menu(cx)),
                None => area.child(super::no_tabs_placeholder::render(
                    &self.worktree,
                    self.width,
                    window,
                    cx,
                )),
            })
    }
}

/// A worktree's terminal tabs group by group, each in its strip's order.
fn terminal_tabs_in_strip_order<'a>(
    workspace: &'a SavedWorkspace,
    worktree: &'a WorktreeId,
) -> Vec<&'a TerminalTab> {
    workspace
        .groups_in(worktree)
        .flat_map(|group| workspace.tabs_in_group(group.id))
        .filter_map(|tab| match tab {
            TabRef::Terminal(tab) => Some(tab),
            TabRef::AllChanges(_) | TabRef::File(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::Worktree;
    use std::path::Path;

    use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn pane_rows_follow_the_strips_group_by_group_not_the_order_tabs_were_opened() {
        let folder = tempfile::tempdir().unwrap();
        let project = Project::new(Path::new("/code/widgets"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let state = StateFile::new(folder.path().join("state.json"));
        state
            .save(&SavedWorkspace {
                projects: vec![project],
                worktrees: vec![worktree.clone()],
                ..SavedWorkspace::default()
            })
            .unwrap();
        let (mut store, _) = WorkspaceStore::restored_from(state);
        let first = store.open_tab(worktree.id(), None, None).unwrap();
        let second = store.open_tab(worktree.id(), None, None).unwrap().id;
        assert!(store.move_tab(second, TabPlacement::Before, first.id));
        let right = store.move_tab_to_new_group(first.id, TabPlacement::After, first.group_id);
        let third = store
            .open_tab(
                worktree.id(),
                Some(store.workspace().tab(second).unwrap().group_id),
                None,
            )
            .unwrap()
            .id;

        let order: Vec<_> = terminal_tabs_in_strip_order(store.workspace(), worktree.id())
            .iter()
            .map(|tab| tab.id)
            .collect();
        assert!(right.is_some());
        assert_eq!(order, [second, third, first.id]);
    }

    #[test]
    fn a_rename_from_the_command_line_takes_down_its_own_tabs_name_field_and_not_anothers() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new("/repos/demo");
        let renamed = store.open_tab(repository, None, None).unwrap();
        let other = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let mut field_left_after_renaming = |edited: &TerminalTab, id: TabId, title: &str| {
            window
                .update(&mut cx, |workspace, window, cx| {
                    let area = workspace.tab_areas().next().unwrap().1.clone();
                    area.update(cx, |area, cx| {
                        area.begin_renaming(edited, true, window, cx);
                        area.rename_from_outside(id, Some(title), window, cx);
                        area.rename.as_ref().map(|rename| rename.tab)
                    })
                })
                .unwrap()
        };

        let after_its_own = field_left_after_renaming(&renamed, renamed.id, "Server");
        let after_anothers = field_left_after_renaming(&other, renamed.id, "Build");

        assert_eq!(after_its_own, None);
        assert_eq!(after_anothers, Some(other.id));
        let title = cx.update(|cx| {
            let saved = saved_workspace(cx).unwrap();
            saved.tab(renamed.id).unwrap().custom_title.clone()
        });
        assert_eq!(title.as_deref(), Some("Build"));
    }

    const REPOSITORY: &str = "/repos/demo";

    /// A terminal tab, then the tab `open` adds in front of it.
    fn window_with_a_tab_in_front(
        open: impl FnOnce(&mut WorkspaceStore) -> TabId,
    ) -> (tempfile::TempDir, gpui::VisualTestContext, TabId, TabId) {
        let (folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let terminal = store.open_tab(repository, None, None).unwrap().id;
        let in_front = open(&mut store);
        store.select_worktree(Some(repository));
        store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
        let (mut cx, window) = window_over(store);
        cx.update(crate::menus::init);
        window
            .update(&mut cx, |_, window, _| window.activate_window())
            .unwrap();
        let visual = gpui::VisualTestContext::from_window(window.into(), &cx);
        visual.run_until_parked();
        (folder, visual, terminal, in_front)
    }

    fn open_file(store: &mut WorkspaceStore) -> TabId {
        let tab = store.open_file_tab("src/main.rs", &WorktreeId::new(REPOSITORY));
        tab.unwrap().id
    }

    fn open_all_changes(store: &mut WorkspaceStore) -> TabId {
        let tab = store.open_all_changes_tab(&WorktreeId::new(REPOSITORY));
        tab.unwrap().id
    }

    fn strips(cx: &mut gpui::VisualTestContext) -> Vec<Vec<TabId>> {
        cx.update(|_, cx| {
            let workspace = saved_workspace(cx).unwrap();
            group_views(workspace, &WorktreeId::new(REPOSITORY))
                .iter()
                .map(GroupView::tab_ids)
                .collect()
        })
    }

    #[test]
    fn the_close_keys_close_a_file_or_all_changes_tab_in_front_whole_and_then_the_tab_behind() {
        for open in [open_file, open_all_changes] {
            for keys in ["cmd-w", "cmd-shift-w"] {
                let (_folder, mut visual, terminal, in_front) = window_with_a_tab_in_front(open);
                assert_eq!(strips(&mut visual), [vec![terminal, in_front]]);

                visual.simulate_keystrokes(keys);
                assert_eq!(strips(&mut visual), [vec![terminal]], "{keys}");

                visual.simulate_keystrokes(keys);
                assert_eq!(strips(&mut visual).concat(), [], "{keys}");
            }
        }
    }

    fn file_tab_view(id: TabId, visual: &mut gpui::VisualTestContext) -> Entity<FileTab> {
        tab_area(visual).read_with(visual, |area, _| area.file_tab(id).unwrap().clone())
    }

    fn tab_area(visual: &mut gpui::VisualTestContext) -> Entity<TabArea> {
        visual.update(|window, cx| {
            let workspace = window
                .root::<crate::workspace::Workspace>()
                .flatten()
                .unwrap();
            workspace.read(cx).tab_areas().next().unwrap().1.clone()
        })
    }

    #[test]
    fn closing_a_file_tab_asks_first_over_a_comment_being_written() {
        let (_folder, mut visual, terminal, in_front) = window_with_a_tab_in_front(open_file);
        let view = file_tab_view(in_front, &mut visual);
        crate::files::open_composer_for_test(&view, &mut visual);
        visual.simulate_input("Guard it.");

        visual.simulate_keystrokes("cmd-w");
        let (title, message) = visual.pending_prompt().unwrap();
        assert_eq!(title, "Close this tab?");
        assert!(message.contains("review comment"), "{message}");
        visual.simulate_prompt_answer("Cancel");
        visual.run_until_parked();
        assert_eq!(strips(&mut visual), [vec![terminal, in_front]]);

        visual.simulate_keystrokes("cmd-w");
        visual.simulate_prompt_answer("Close Tab");
        visual.run_until_parked();
        assert_eq!(strips(&mut visual), [vec![terminal]]);
    }

    #[test]
    fn closing_a_file_tab_over_an_empty_composer_asks_nothing() {
        let (_folder, mut visual, terminal, in_front) = window_with_a_tab_in_front(open_file);
        let view = file_tab_view(in_front, &mut visual);
        crate::files::open_composer_for_test(&view, &mut visual);

        visual.simulate_keystrokes("cmd-w");
        visual.run_until_parked();

        assert!(!visual.has_pending_prompt());
        assert_eq!(strips(&mut visual), [vec![terminal]]);
    }

    #[test]
    fn closing_all_changes_asks_first_over_a_comment_being_written_and_not_over_an_empty_one() {
        let (_folder, mut visual, terminal, in_front) =
            window_with_a_tab_in_front(open_all_changes);
        let view = tab_area(&mut visual).read_with(&visual, |area, _| {
            area.all_changes_tab(in_front).unwrap().clone()
        });
        crate::files::open_all_changes_composer_for_test(&view, &mut visual);
        visual.simulate_input("Guard it.");

        visual.simulate_keystrokes("cmd-w");
        let (_, message) = visual.pending_prompt().unwrap();
        assert!(message.contains("review comment"), "{message}");
        visual.simulate_prompt_answer("Cancel");
        visual.run_until_parked();
        assert_eq!(strips(&mut visual), [vec![terminal, in_front]]);

        let cancel = visual.debug_bounds("review-composer-cancel").unwrap();
        visual.simulate_click(cancel.center(), gpui::Modifiers::none());
        visual.run_until_parked();
        visual.simulate_keystrokes("cmd-w");
        visual.run_until_parked();
        assert!(!visual.has_pending_prompt());
        assert_eq!(strips(&mut visual), [vec![terminal]]);
    }

    #[test]
    fn close_pane_on_a_split_terminal_tab_leaves_its_other_pane() {
        let (_folder, mut visual, terminal, split) = window_with_a_tab_in_front(|store| {
            let tab = store
                .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                .unwrap()
                .id;
            store.split_focused_pane(tab, SplitAxis::Horizontal);
            tab
        });

        visual.simulate_keystrokes("cmd-w");

        assert_eq!(strips(&mut visual), [vec![terminal, split]]);
        let panes = visual.update(|_, cx| {
            let tab = saved_workspace(cx).unwrap().tab(split).unwrap();
            tab.session_ids().len()
        });
        assert_eq!(panes, 1);
    }

    #[test]
    fn the_new_tab_and_split_keys_open_nothing_where_the_worktrees_folder_went_missing() {
        let open_shell = |store: &mut WorkspaceStore| {
            let tab = store.open_tab(&WorktreeId::new(REPOSITORY), None, None);
            tab.unwrap().id
        };
        for keys in ["cmd-t", "cmd-d"] {
            let (_folder, mut visual, ..) = window_with_a_tab_in_front(open_shell);
            visual.update(|_, cx| crate::worktrees::lose_folder_for_test(REPOSITORY, cx));

            visual.simulate_keystrokes(keys);
            visual.run_until_parked();

            assert!(visual.has_pending_prompt(), "{keys}");
            let sessions = visual.update(|_, cx| saved_workspace(cx).unwrap().sessions.len());
            assert_eq!(sessions, 2, "{keys}");
        }
    }

    #[test]
    fn move_tab_to_new_group_takes_a_file_or_all_changes_tab_and_the_keyboard_goes_with_it() {
        for open in [open_file, open_all_changes] {
            let (_folder, mut visual, terminal, in_front) = window_with_a_tab_in_front(open);

            visual.simulate_keystrokes("cmd-alt-g");
            assert_eq!(strips(&mut visual), [vec![terminal], vec![in_front]]);

            visual.simulate_keystrokes("cmd-w");
            assert_eq!(strips(&mut visual), [vec![terminal]]);
        }
    }

    fn rest_pointer_on(selector: &'static str, visual: &mut gpui::VisualTestContext) {
        let at = visual.debug_bounds(selector).unwrap().center();
        visual.simulate_mouse_move(at, None, gpui::Modifiers::none());
        visual
            .executor()
            .advance_clock(std::time::Duration::from_secs(2));
        visual.run_until_parked();
    }

    #[test]
    fn a_file_tab_names_its_path_under_a_resting_pointer_and_its_close_button_says_close_tab() {
        let (_folder, mut visual, _, _) = window_with_a_tab_in_front(open_file);

        rest_pointer_on("tab main.rs", &mut visual);
        assert!(visual.debug_bounds("tooltip src/main.rs").is_some());

        rest_pointer_on("close-tab", &mut visual);
        assert!(visual.debug_bounds("tooltip Close Tab").is_some());
        assert!(visual.debug_bounds("tooltip src/main.rs").is_none());
    }
}
