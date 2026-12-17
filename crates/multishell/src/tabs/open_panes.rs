//! Every terminal the window has open, one per saved session, whichever tab
//! or worktree holds it, so a pane moved between them keeps its shell.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, Modifiers, Subscription, Task, Window,
};
#[cfg(target_os = "macos")]
use libghostty_vt::mouse::Button;
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::wire_uuid;
use multishell_daemon::{SessionState, SessionSummary};

use crate::agent_launch::{self, PaneStart};
use crate::agents;
use crate::alert_words::AlertWords;
use crate::debug_tools::LivePane;
use crate::handoff::handoff_state::note_pane_focused;
use crate::project_actions;
use crate::terminal::{KeybindAction, RunFirst, ShellHome, TerminalPane, TerminalPaneEvent};
use crate::theme::Theme;
use crate::workspace::{alert_until_answered, ask_before_pasting};
use crate::workspace_state::{change, change_if_changed};
use crate::worktrees;

const TAB_ID_VARIABLE: &str = "MULTISHELL_TAB_ID";

#[derive(Default)]
pub(crate) struct OpenPanes {
    panes: HashMap<SessionId, OpenPane>,
    /// Until it is answered, so a window of panes that cannot start shows the
    /// first one's alert alone.
    start_alert: Option<Task<()>>,
}

/// A session's pane to open: where its shell starts and what it runs.
pub(crate) struct PaneLaunch {
    id: SessionId,
    home: ShellHome,
    command: Option<Vec<String>>,
}

/// Dropping it closes the session.
struct OpenPane {
    pane: Entity<TerminalPane>,
    _events: Subscription,
}

impl OpenPanes {
    pub(crate) fn pane(&self, id: SessionId) -> Option<&Entity<TerminalPane>> {
        self.panes.get(&id).map(|open| &open.pane)
    }

    /// What the pane's shell last said of itself; nothing before it has started.
    pub(crate) fn summary<'a>(&'a self, id: SessionId, cx: &'a App) -> Option<&'a SessionSummary> {
        Some(self.pane(id)?.read(cx).summary())
    }

    pub(crate) fn has_shell(&self, id: SessionId, cx: &App) -> bool {
        self.pane(id).is_some_and(|pane| pane.read(cx).has_shell())
    }

    /// Those whose shell has started, for the debug tools.
    pub(crate) fn live_panes<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = LivePane> {
        self.panes
            .iter()
            .filter_map(|(&id, open)| open.pane.read(cx).live_pane(id))
    }

    /// Whether an agent in any of `sessions` reported it is still working.
    pub(crate) fn is_agent_working_in(&self, sessions: &[SessionId], cx: &App) -> bool {
        sessions.iter().any(|session| {
            self.summary(*session, cx)
                .is_some_and(|summary| summary.is_agent_working)
        })
    }

    /// What a tab's dot says: its most urgent pane's state.
    pub(crate) fn state_of_tab(&self, tab: &TerminalTab, cx: &App) -> Option<SessionState> {
        SessionState::most_urgent(self.states_of(tab.session_ids(), cx))
    }

    /// The states of those of `sessions` that have one.
    pub(crate) fn states_of(
        &self,
        sessions: impl IntoIterator<Item = SessionId>,
        cx: &App,
    ) -> impl Iterator<Item = SessionState> {
        sessions
            .into_iter()
            .filter_map(|session| self.summary(session, cx)?.state)
    }

    /// The user's own clear of each pane's dot.
    pub(crate) fn clear_states(&self, sessions: impl IntoIterator<Item = SessionId>, cx: &App) {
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
    ) -> Option<(HashSet<SessionId>, Vec<PaneLaunch>)> {
        let saved: HashSet<SessionId> = workspace.sessions.iter().map(|it| it.id).collect();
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
                    let tab = wire_uuid::text(tab.id.uuid());
                    home.environment.push((TAB_ID_VARIABLE.to_owned(), tab));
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
        saved: &HashSet<SessionId>,
        launches: Vec<PaneLaunch>,
        window: &mut Window,
        cx: &mut Context<OpenPanes>,
    ) {
        let before = self.panes.len();
        self.panes.retain(|id, _| saved.contains(id));
        project_actions::forget_sessions_but(saved, cx);
        let changed = self.panes.len() != before || !launches.is_empty();
        for PaneLaunch {
            id,
            mut home,
            command,
        } in launches
        {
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
            let pane =
                cx.new(|cx| TerminalPane::new(id.uuid(), home, run_first, agent, window, cx));
            let own_window = window.window_handle();
            // `subscribe_in` would hold the window an alert has to open in.
            let events = cx.subscribe(&pane, move |panes, pane, event, cx| match event {
                TerminalPaneEvent::Started => {}
                TerminalPaneEvent::CouldNotStart(words) => {
                    panes.alert_not_started(words, cx);
                    change(cx, |store| store.close_session(id));
                }
                TerminalPaneEvent::Exited => {
                    change(cx, |store| store.close_session(id));
                }
                TerminalPaneEvent::UnsafePaste(text) => {
                    ask_before_pasting(text.clone(), pane, cx);
                }
                TerminalPaneEvent::KeybindForOtherPanes(actions) => {
                    panes.run_in_panes_other_than(id, actions, own_window, cx);
                }
                TerminalPaneEvent::Focused => {
                    change_if_changed(cx, |store| store.focus_session(id));
                    note_pane_focused(id, cx);
                }
                TerminalPaneEvent::Changed(summary) => {
                    if let Some(conversation) = &summary.conversation {
                        change_if_changed(cx, |store| {
                            store.set_agent_conversation(id, conversation)
                        });
                    }
                    project_actions::hear_run(id, summary.action_run, cx);
                    agents::hear_summary(id, summary, cx);
                    cx.notify();
                }
                TerminalPaneEvent::News(news) => {
                    let summary = pane.read(cx).summary().clone();
                    agents::hear_news(id, news, &summary, cx);
                }
            });
            self.panes.insert(
                id,
                OpenPane {
                    pane,
                    _events: events,
                },
            );
        }
        if changed {
            cx.notify();
        }
    }

    fn run_in_panes_other_than(
        &self,
        id: SessionId,
        actions: &[KeybindAction],
        own_window: AnyWindowHandle,
        cx: &mut Context<OpenPanes>,
    ) {
        let _window_gone = own_window.update(cx, |_, window, cx| {
            for (_, open) in self.panes.iter().filter(|(other, _)| **other != id) {
                open.pane.update(cx, |pane, cx| {
                    pane.run_other_panes_keybind(actions, window, cx);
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
    use std::path::{Path, PathBuf};

    use multishell_core::model::worktree::Worktree;
    use multishell_core::shared::layout::SplitAxis;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;

    #[test]
    fn each_pane_of_a_split_tab_is_told_the_tab_it_is_in() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new("/repos/demo");
        store.add_project(repository, None);
        let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &Default::default());
        store.open_tab(repository, None, None).unwrap();
        let tab = store.workspace().tabs[0].id;
        store
            .split_focused_pane(tab, SplitAxis::Horizontal)
            .unwrap();
        let worktree = PathBuf::from(repository);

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
        let tab = tab.uuid().to_string().to_uppercase();
        assert_eq!(told, [Some(tab.as_str()); 2]);
    }
}
