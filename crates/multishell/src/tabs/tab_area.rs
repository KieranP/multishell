//! A worktree's groups side by side, each a strip over its shown tab's panes,
//! or the placeholder while it has no tab; it answers the tab and pane commands.

use std::collections::HashMap;

use gpui::{
    Action, App, Context, Entity, FocusHandle, IntoElement, MouseButton, MouseDownEvent, Pixels,
    Point, Render, Subscription, Window, div, prelude::*,
};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::tabs::{GroupId, TabId, TabRef, TerminalTab};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_daemon::SessionState;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::key_binding::Shortcut;
use multishell_ui::motion::Slides;

use super::closing::Closing;
use super::drawn_group::drawn_groups;
use super::file_views::FileTabView;
use super::keyboard_holder::KeyboardHolder;
use super::navigation::{TabPosition, neighbouring_group, neighbouring_pane, tab_at};
use super::open_panes::OpenPanes;
use super::split_drag::SplitDrag;
use super::strip_scroll::StripScroll;
use super::tab_drag::TabDragState;
use super::tab_menus::OpenTabMenu;
use super::tab_rename::Rename;
use super::tab_title::pane_title;
use crate::agent_launch::{open_agent_tab, open_default_tab, open_preferred_agent_tab};
use crate::find::HasFindBar;
use crate::menus::{FindInView, TabInView};
use crate::review_comments::ReviewComments;
use crate::terminal::TerminalPane;
use crate::workspace_state::{
    WorkspaceState, change, change_if_changed, change_if_needed, listed_worktree, saved_workspace,
};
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
    pub(super) worktree: WorktreeId,
    pub(super) panes: Entity<OpenPanes>,
    pub(super) focus_handle: FocusHandle,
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
    pub(super) keyboard_holder: Option<KeyboardHolder>,
    pub(super) file_views: HashMap<TabId, FileTabView>,
    _follows_store: Subscription,
    _follows_comments: Subscription,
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
            file_views: HashMap::new(),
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

    pub(super) fn tab_state(&self, tab: &TerminalTab, cx: &App) -> Option<SessionState> {
        self.panes.read(cx).state_of_tab(tab)
    }

    /// Its focused pane's.
    pub(super) fn tab_title(&self, tab: &TerminalTab, cx: &App) -> String {
        let pane = tab.focused_session_id;
        let saved = saved_workspace(cx).and_then(|workspace| workspace.session(pane));
        pane_title(tab, saved, self.panes.read(cx).summary(pane), cx)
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
        change_if_needed(
            cx,
            |workspace| !workspace.is_tab_active(id),
            |store| store.activate_tab(id),
        );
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
            TabRef::File(_) | TabRef::AllChanges(_) => self
                .file_view(tab.id())
                .filter(|view| view.takes_find(cx))
                .map(|view| view.find_bar_text(cx).is_some()),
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
                if let Some(row) = listed_worktree(&self.worktree, cx).map(Worktree::row_id) {
                    open_preferred_agent_tab(&row, cx);
                }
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
        match self.tab_in_front(cx) {
            Some(TabRef::Terminal(tab)) => {
                if let Some(pane) = self.pane_to_find_in(tab, window, cx).cloned() {
                    pane.update(cx, |pane, cx| match command {
                        ShortcutCommand::Find => pane.open_find(window, cx),
                        ShortcutCommand::CloseFind => pane.close_find(window, cx),
                        ShortcutCommand::FindPrevious => {
                            pane.step_find(CycleDirection::Previous, cx);
                        }
                        _ => pane.step_find(CycleDirection::Next, cx),
                    });
                }
            }
            Some(tab @ (TabRef::File(_) | TabRef::AllChanges(_))) => {
                if let Some(view) = self.file_view(tab.id()).cloned() {
                    match command {
                        ShortcutCommand::Find => view.open_find_on_selection(window, cx),
                        ShortcutCommand::CloseFind => view.close_find(window, cx),
                        ShortcutCommand::FindPrevious => {
                            view.step_find(CycleDirection::Previous, cx);
                        }
                        _ => view.step_find(CycleDirection::Next, cx),
                    }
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
            focus_group(next, cx);
        }
    }

    /// The tab in front beside its group, which gives up half its width.
    fn move_tab_in_front_to_new_group(&mut self, cx: &mut Context<TabArea>) {
        let in_front = self.tab_in_front(cx).map(|tab| (tab.id(), tab.group_id()));
        if let Some((id, group)) = in_front {
            self.move_to_new_group(id, group, cx);
        }
    }

    pub(super) fn move_to_new_group(
        &mut self,
        id: TabId,
        group: GroupId,
        cx: &mut Context<TabArea>,
    ) {
        change_if_changed(cx, |store| {
            store
                .move_tab_to_new_group(id, TabPlacement::After, group)
                .is_some()
        });
    }

    pub(crate) fn show_tab_at(&mut self, position: TabPosition, cx: &mut Context<TabArea>) {
        let picked = saved_workspace(cx).and_then(|workspace| {
            let group = workspace.focused_group(&self.worktree)?;
            tab_at(&workspace.tab_ids_in_group(group.id), position)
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
}

pub(crate) fn focus_group(id: GroupId, cx: &mut App) {
    change_if_needed(
        cx,
        |workspace| !workspace.is_group_saved_as_focused(id),
        |store| store.focus_group(id),
    );
}

impl Render for TabArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TabArea>) -> impl IntoElement {
        self.settle_drags(cx);
        self.follow_active_pane(window, cx);
        let groups = saved_workspace(cx)
            .map(|workspace| drawn_groups(workspace, &self.worktree))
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

#[cfg(test)]
mod tests {

    use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
    use multishell_core::store::WorkspaceStore;

    use super::*;
    use crate::files::FileTab;
    use crate::tabs::drawn_group::DrawnGroup;
    use crate::workspace::tests::{REPOSITORY, activated, store_with_one_project, window_over};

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
        let (cx, window) = window_over(store);
        cx.update(crate::menus::init);
        (folder, activated(cx, window), terminal, in_front)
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
            drawn_groups(workspace, &WorktreeId::new(REPOSITORY))
                .iter()
                .map(DrawnGroup::tab_ids)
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
