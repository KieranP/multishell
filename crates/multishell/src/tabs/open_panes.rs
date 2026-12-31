//! Every terminal the window has open, one per saved session, whichever tab
//! or worktree holds it, so a pane moved between them keeps its shell.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, EventEmitter, Focusable, Global, Modifiers,
    Subscription, Task, Window,
};
#[cfg(target_os = "macos")]
use libghostty_vt::mouse::Button;
use multishell_core::integrations::pane_variables;
use multishell_core::model::project::Host;
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{SessionState, SessionSummary};
use multishell_terminal::config::KeybindAction;
use multishell_ui::theme::Theme;

use crate::agent_launch::{self, PaneStart};
use crate::debug_tools::LivePane;
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::alert_until_answered;
use crate::handoff::handoff_state::note_pane_focused;
use crate::terminal::{InputSource, RunFirst, ShellHome, TerminalPane, TerminalPaneEvent};
use crate::workspace::ask_before_pasting;
use crate::workspace_state::{change, change_if_needed, saved_workspace};
use crate::{agents, project_actions, worktrees};

/// `OpenPanes`' ids, for what follows them from outside the window.
#[derive(Default)]
pub(crate) struct OpenPaneIds(HashSet<PaneId>);

impl Global for OpenPaneIds {}

impl OpenPaneIds {
    pub(crate) fn holds(id: PaneId, cx: &App) -> bool {
        cx.try_global::<OpenPaneIds>()
            .is_some_and(|open| open.0.contains(&id))
    }
}

pub(crate) fn note_open_panes(open: HashSet<PaneId>, cx: &mut App) {
    // `default_global` tells every follower even where nothing changed.
    let noted = cx.try_global::<OpenPaneIds>();
    if noted.is_none_or(|noted| noted.0 != open) {
        cx.set_global(OpenPaneIds(open));
    }
}

#[derive(Default)]
pub(crate) struct OpenPanes {
    panes: HashMap<PaneId, OpenPane>,
    /// Until it is answered, so a window of panes that cannot start shows the
    /// first one's alert alone.
    start_alert: Option<Task<()>>,
}

/// A session's pane to open: where its shell starts and what it runs.
pub(crate) struct PaneLaunch {
    id: PaneId,
    home: ShellHome,
    command: Option<Vec<String>>,
}

/// Dropping it closes the session.
struct OpenPane {
    pane: Entity<TerminalPane>,
    /// As the pane last said. What is drawn from the pane itself is drawn again for all it prints:
    /// docs/design/terminals/drawing.md, "What a paint costs".
    summary: SessionSummary,
    has_shell: bool,
    /// As the pane was last told.
    is_visible: bool,
    _events: Subscription,
}

/// The pane's host lost its session, so the pane is to be opened afresh under its own id.
pub(crate) struct SessionLost(pub(crate) PaneId);

impl EventEmitter<SessionLost> for OpenPanes {}

impl OpenPanes {
    pub(crate) fn pane(&self, id: PaneId) -> Option<&Entity<TerminalPane>> {
        self.panes.get(&id).map(|open| &open.pane)
    }

    pub(crate) fn pane_with_keyboard(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<&Entity<TerminalPane>> {
        let mut panes = self.panes.values().map(|open| &open.pane);
        panes.find(|pane| pane.focus_handle(cx).is_focused(window))
    }

    /// What the pane's shell last said of itself; nothing before it has started.
    pub(crate) fn summary(&self, id: PaneId) -> Option<&SessionSummary> {
        self.panes.get(&id).map(|open| &open.summary)
    }

    pub(crate) fn has_shell(&self, id: PaneId) -> bool {
        self.panes.get(&id).is_some_and(|open| open.has_shell)
    }

    /// How many terminals close with the worktree. A host's shells outlive the app, so
    /// a pane saved there counts before it is opened again.
    pub(crate) fn live_terminals_in(&self, worktree: &WorktreeId, cx: &App) -> usize {
        let Some(workspace) = saved_workspace(cx) else {
            return 0;
        };
        let is_remote = matches!(workspace.host_of(worktree), Some(Host::Remote(_)));
        workspace
            .sessions_in(worktree)
            .filter(|session| is_remote || self.has_shell(session.id))
            .count()
    }

    /// Those whose shell has started, for the debug tools.
    pub(crate) fn live_panes<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = LivePane> {
        self.panes
            .iter()
            .filter_map(|(&id, open)| open.pane.read(cx).live_pane(id))
    }

    /// Whether an agent in any of `sessions` reported it is still working.
    pub(crate) fn is_agent_working_in(&self, sessions: &[PaneId]) -> bool {
        sessions.iter().any(|session| {
            self.summary(*session)
                .is_some_and(|summary| summary.is_agent_working)
        })
    }

    /// What a tab's dot says: its most urgent pane's state.
    pub(crate) fn state_of_tab(&self, tab: &TerminalTab) -> Option<SessionState> {
        SessionState::most_urgent(self.states_of(tab.session_ids()))
    }

    /// The states of those of `sessions` that have one.
    pub(crate) fn states_of(
        &self,
        sessions: impl IntoIterator<Item = PaneId>,
    ) -> impl Iterator<Item = SessionState> {
        sessions
            .into_iter()
            .filter_map(|session| self.summary(session)?.state)
    }

    /// The user's own clear of each pane's dot.
    pub(crate) fn clear_states(&self, sessions: impl IntoIterator<Item = PaneId>, cx: &App) {
        for pane in sessions.into_iter().filter_map(|id| self.pane(id)) {
            pane.read(cx).clear_state(cx);
        }
    }

    /// What `reconcile` needs: the sessions saved, and a launch for each of
    /// `warm`'s worktrees that has no pane yet; `None` where nothing changes.
    pub(crate) fn wanted(
        &self,
        workspace: &SavedWorkspace,
        warm: &HashSet<&WorktreeId>,
    ) -> Option<(HashSet<PaneId>, Vec<PaneLaunch>)> {
        let saved: HashSet<PaneId> = workspace.sessions.iter().map(|it| it.id).collect();
        let launches = workspace
            .sessions
            .iter()
            .filter(|session| {
                !self.panes.contains_key(&session.id) && warm.contains(&session.worktree_id)
            })
            .filter_map(|session| {
                let worktree = workspace.worktree(&session.worktree_id)?;
                let mut home = worktrees::shell_home(workspace, worktree);
                if !session.working_directory.as_os_str().is_empty() {
                    home.directory.clone_from(&session.working_directory);
                }
                if let Some(tab) = workspace.tab_owning(session.id) {
                    let tab = tab.id.to_string();
                    home.environment
                        .push((pane_variables::TAB_ID.to_owned(), tab));
                }
                Some(PaneLaunch {
                    id: session.id,
                    home,
                    command: session.command.clone(),
                })
            })
            .collect::<Vec<_>>();
        let has_gone = self.panes.keys().any(|id| !saved.contains(id));
        (has_gone || !launches.is_empty()).then_some((saved, launches))
    }

    /// Opens a pane for each launch, which starts its own shell, and drops
    /// each pane whose session the store no longer has.
    pub(crate) fn reconcile(
        &mut self,
        saved: &HashSet<PaneId>,
        launches: Vec<PaneLaunch>,
        window: &mut Window,
        cx: &mut Context<OpenPanes>,
    ) {
        let before = self.panes.len();
        self.panes.retain(|id, _| saved.contains(id));
        project_actions::forget_sessions_but(saved, cx);
        let changed = self.panes.len() != before || !launches.is_empty();
        for launch in launches {
            self.open_pane(launch, window, cx);
        }
        if changed {
            self.note_open(cx);
            cx.notify();
        }
    }

    fn note_open(&self, cx: &mut App) {
        note_open_panes(self.panes.keys().copied().collect(), cx);
    }

    fn open_pane(&mut self, launch: PaneLaunch, window: &mut Window, cx: &mut Context<OpenPanes>) {
        let PaneLaunch {
            id,
            mut home,
            command,
        } = launch;
        let started = agent_launch::pane_start(id, home.host.as_deref(), cx);
        home.environment.extend(started.environment);
        let PaneStart {
            command: agent_command,
            agent,
            missing_agent,
            ..
        } = started;
        if let Some(name) = missing_agent {
            agent_launch::alert_missing_agent(&name, cx);
        }
        let run_first = if let Some(action) = project_actions::take_pending_start(id, cx) {
            home.environment.extend(action.environment);
            RunFirst::Action(action.script)
        } else {
            let command = agent_command.or(command);
            command.map_or(RunFirst::Nothing, RunFirst::Command)
        };
        let pane = cx.new(|cx| TerminalPane::new(id, home, run_first, agent, window, cx));
        let own_window = window.window_handle();
        // `subscribe_in` would hold the window an alert has to open in.
        let events = cx.subscribe(&pane, move |panes, pane, event, cx| {
            panes.hear_pane(id, &pane, event, own_window, cx);
        });
        self.panes.insert(
            id,
            OpenPane {
                pane,
                summary: SessionSummary::default(),
                has_shell: false,
                is_visible: true,
                _events: events,
            },
        );
    }

    fn hear_pane(
        &mut self,
        id: PaneId,
        pane: &Entity<TerminalPane>,
        event: &TerminalPaneEvent,
        own_window: AnyWindowHandle,
        cx: &mut Context<OpenPanes>,
    ) {
        match event {
            TerminalPaneEvent::CouldNotStart(words) => {
                self.alert_not_started(words, cx);
                change(cx, |store| store.close_session(id));
            }
            TerminalPaneEvent::Exited => {
                change(cx, |store| store.close_session(id));
            }
            TerminalPaneEvent::SessionLost => cx.emit(SessionLost(id)),
            TerminalPaneEvent::UnsafePaste(text) => {
                ask_before_pasting(text.clone(), pane.clone(), cx);
            }
            TerminalPaneEvent::KeybindForOtherPanes { actions, source } => {
                self.run_in_panes_other_than(id, actions, *source, own_window, cx);
            }
            TerminalPaneEvent::Focused => {
                change_if_needed(
                    cx,
                    |workspace| !workspace.is_session_focused(id),
                    |store| store.focus_session(id),
                );
                note_pane_focused(id, cx);
            }
            TerminalPaneEvent::ShellCameOrWent => {
                if let Some(open) = self.panes.get_mut(&id) {
                    open.has_shell = pane.read(cx).has_shell();
                    cx.notify();
                }
            }
            TerminalPaneEvent::Changed(summary) => {
                if let Some(open) = self.panes.get_mut(&id) {
                    open.summary.clone_from(summary);
                }
                if let Some(conversation) = &summary.conversation {
                    change_if_needed(
                        cx,
                        |workspace| workspace.is_new_conversation(id, conversation),
                        |store| store.set_agent_conversation(id, conversation),
                    );
                }
                project_actions::hear_run(id, summary.action_run, cx);
                agents::hear_summary(id, summary, cx);
                cx.notify();
            }
            TerminalPaneEvent::News(news) => {
                let summary = pane.read(cx).summary().clone();
                agents::hear_news(id, news, &summary, cx);
            }
        }
    }

    /// Its session stays saved, so the next `wanted` opens it as a relaunch would.
    pub(crate) fn let_go_of_lost_pane(&mut self, id: PaneId, cx: &mut Context<OpenPanes>) {
        self.panes.remove(&id);
        self.note_open(cx);
        agent_launch::start_as_restored(id, cx);
        project_actions::forget_run(id, cx);
        agents::hear_summary(id, &SessionSummary::default(), cx);
    }

    fn run_in_panes_other_than(
        &self,
        id: PaneId,
        actions: &[KeybindAction],
        source: InputSource,
        own_window: AnyWindowHandle,
        cx: &mut Context<OpenPanes>,
    ) {
        let _window_gone = own_window.update(cx, |_, window, cx| {
            for (_, open) in self.panes.iter().filter(|(other, _)| **other != id) {
                open.pane.update(cx, |pane, cx| {
                    pane.run_other_panes_keybind(actions, source, window, cx);
                });
            }
        });
    }

    fn alert_not_started(&mut self, words: &AlertWords, cx: &mut Context<OpenPanes>) {
        if self.start_alert.is_some() {
            return;
        }
        let answered = alert_until_answered(words, cx);
        self.start_alert = answered.map(|answered| {
            cx.spawn(async move |panes, cx| {
                answered.await;
                let _gone = panes.update(cx, |panes, _| panes.start_alert = None);
            })
        });
    }

    /// Keys went down or up; GPUI tells only the pane that has the keyboard.
    pub(crate) fn follow_held_keys(&self, held: Modifiers, window: &Window, cx: &mut App) {
        let position = window.mouse_position();
        for open in self.panes.values() {
            open.pane
                .update(cx, |pane, cx| pane.follow_link(position, held, cx));
        }
    }

    /// Asked as the window draws, so a pane is told after: one updated in a draw counts as drawn.
    pub(crate) fn tell_visible(&mut self, visible: &HashSet<PaneId>, cx: &mut App) {
        for (id, open) in &mut self.panes {
            let is_visible = visible.contains(id);
            if open.is_visible != is_visible {
                open.is_visible = is_visible;
                let pane = open.pane.clone();
                cx.defer(move |cx| pane.update(cx, |pane, cx| pane.set_visible(is_visible, cx)));
            }
        }
    }

    pub(crate) fn focus_pane_under_pointer(&self, window: &mut Window, cx: &mut App) {
        let mut panes = self.panes.values().map(|open| &open.pane);
        if let Some(pane) = panes.find(|pane| pane.read(cx).is_under_pointer(window)) {
            window.focus(&pane.focus_handle(cx), cx);
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn extra_mouse_button(
        &self,
        button: Button,
        is_down: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        for open in self.panes.values() {
            open.pane.update(cx, |pane, cx| {
                pane.extra_button(button, is_down, window, cx)
            });
        }
    }

    pub(crate) fn set_theme(&self, theme: &Theme, cx: &mut Context<OpenPanes>) {
        for open in self.panes.values() {
            open.pane.update(cx, |pane, cx| pane.set_theme(theme, cx));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use multishell_core::shared::layout::SplitAxis;
    use multishell_core::store::WorkspaceStore;
    use multishell_daemon::control::wire_uuid;

    use super::*;
    use crate::workspace::tests::{
        REPOSITORY, hear_summary_in, store_with_a_tab, store_with_one_project, update_pane,
        window_over,
    };
    use crate::workspace_state::WorkspaceState;

    fn store_with_a_tab_in(worktrees: &[&WorktreeId]) -> (tempfile::TempDir, WorkspaceStore) {
        let (folder, mut store) = crate::workspace_state::empty_store_for_test();
        let folders: Vec<&str> = worktrees.iter().map(|it| it.to_str().unwrap()).collect();
        crate::workspace_state::add_project_for_test(&mut store, worktrees[0], None, &folders[1..]);
        for worktree in worktrees {
            store.open_tab(worktree, None, None).unwrap();
        }
        (folder, store)
    }

    #[test]
    fn a_worktrees_shells_start_only_once_it_is_turned_to() {
        let [demo, feat] = ["/repos/demo", "/repos/feat"].map(WorktreeId::new);
        let (_folder, store) = store_with_a_tab_in(&[&demo, &feat]);
        let workspace = store.workspace();
        let panes = OpenPanes::default();

        assert!(panes.wanted(workspace, &HashSet::new()).is_none());
        let (_, launches) = panes.wanted(workspace, &HashSet::from([&feat])).unwrap();

        let started: Vec<PaneId> = launches.iter().map(|it| it.id).collect();
        let sessions: Vec<PaneId> = workspace.sessions_in(&feat).map(|it| it.id).collect();
        assert_eq!(sessions.len(), 1);
        assert_eq!(started, sessions);
    }

    #[test]
    fn a_background_tabs_shell_exiting_leaves_the_keyboard_and_the_front_ones_hands_it_on() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let [left, background, front] = [(); 3].map(|()| {
            store
                .open_tab(repository, None, None)
                .unwrap()
                .focused_session_id
        });
        store.select_worktree(Some(repository));
        let (cx, window) = window_over(store);
        cx.run_until_parked();
        let panes = window
            .read_with(&cx, |workspace, _| workspace.panes().clone())
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), &cx);
        let keyboard_after_exit = |id: PaneId, cx: &mut gpui::VisualTestContext| {
            let pane = panes.read_with(cx, |panes, _| panes.pane(id).cloned());
            pane.unwrap()
                .update(cx, |_, cx| cx.emit(TerminalPaneEvent::Exited));
            cx.run_until_parked();
            cx.update(|window, cx| {
                let open = panes.read(cx).panes.iter();
                open.filter(|(_, it)| it.pane.focus_handle(cx).is_focused(window))
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>()
            })
        };

        assert_eq!(keyboard_after_exit(background, &mut cx), [front]);
        assert_eq!(keyboard_after_exit(front, &mut cx), [left]);
    }

    fn notices_of_the_store(cx: &mut gpui::TestAppContext) -> Rc<Cell<usize>> {
        let notices = Rc::new(Cell::new(0));
        let counted = notices.clone();
        cx.update(|cx| {
            cx.observe_global::<WorkspaceState>(move |_| counted.set(counted.get() + 1))
                .detach();
        });
        cx.run_until_parked();
        notices
    }

    #[test]
    fn a_summary_with_the_conversation_already_saved_tells_no_watcher_of_the_store() {
        let (_folder, mut store, tab) = store_with_a_tab();
        let pane = tab.focused_session_id;
        store.set_session_agent(pane, "claude", "Claude Code");
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let notices = notices_of_the_store(&mut cx);
        let mut notices_of_summary = |title: &str, conversation: &str| {
            let summary = SessionSummary {
                title: Some(title.to_owned()),
                conversation: Some(conversation.to_owned()),
                ..SessionSummary::default()
            };
            notices.set(0);
            hear_summary_in(window, pane, summary, &mut cx);
            cx.run_until_parked();
            let saved = cx.read(|cx| {
                let session = saved_workspace(cx)?.session(pane)?;
                session.agent_conversation_id.clone()
            });
            assert_eq!(saved.as_deref(), Some(conversation));
            notices.get()
        };

        assert!(notices_of_summary("Reading", "c-1") > 0);
        assert_eq!(notices_of_summary("Writing", "c-1"), 0);
        assert!(notices_of_summary("Writing", "c-2") > 0);
    }

    #[test]
    fn a_focus_the_store_has_already_tells_none_of_its_watchers() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let [left, front] = [(); 2].map(|()| {
            store
                .open_tab(repository, None, None)
                .unwrap()
                .focused_session_id
        });
        store.select_worktree(Some(repository));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let notices = notices_of_the_store(&mut cx);
        let mut notices_of_focus = |pane: PaneId| {
            notices.set(0);
            update_pane(window, pane, &mut cx, |_, _, cx| {
                cx.emit(TerminalPaneEvent::Focused);
            });
            cx.run_until_parked();
            let active = cx.read(|cx| {
                let tab = saved_workspace(cx)?.active_tab(repository)?;
                Some(tab.focused_session_id)
            });
            assert_eq!(active, Some(pane));
            notices.get()
        };

        assert_eq!(notices_of_focus(front), 0);
        assert!(notices_of_focus(left) > 0);
        assert_eq!(notices_of_focus(left), 0);
    }

    #[test]
    fn each_pane_of_a_split_tab_is_told_the_tab_it_is_in() {
        let worktree = WorktreeId::new("/repos/demo");
        let (_folder, mut store) = store_with_a_tab_in(&[&worktree]);
        let tab = store.workspace().tabs[0].id;
        store
            .split_focused_pane(tab, SplitAxis::Horizontal)
            .unwrap();

        let (_, launches) = OpenPanes::default()
            .wanted(store.workspace(), &HashSet::from([&worktree]))
            .unwrap();

        let told: Vec<Option<&str>> = launches
            .iter()
            .map(|launch| {
                let variables = launch.home.environment.iter();
                let mut named = variables.filter(|(name, _)| name == "MULTISHELL_TAB_ID");
                named.next().map(|(_, value)| value.as_str())
            })
            .collect();
        let tab = wire_uuid::text(tab.uuid());
        assert_eq!(told, [Some(tab.as_str()); 2]);
    }
}
