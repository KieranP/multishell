//! Starting agents in tabs and panes: which agent, the tab the store keeps for it, and what its
//! shell runs first. See docs/design/agents/launch-arguments.md.

mod command;
mod default_tab;
mod host_agents;

use std::collections::{HashMap, HashSet};

use command::{StartFacts, agent_start};
use gpui::{App, Global};
use multishell_core::integrations::agents::{AGENTS, CUSTOM_ID, agent};
use multishell_core::model::project::ProjectId;
use multishell_core::model::tabs::{GroupId, TerminalTab};
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::SplitAxis;
use multishell_core::trimming::trimmed_of_all_whitespace_or_none;
use multishell_daemon::HostAgents;
use multishell_daemon::control::ControlRefusal;

use crate::dialogs::alert_words::{AlertWords, no_agent_chosen};
use crate::dialogs::alerts::{alert, alert_in_main_window};
use crate::hosts::host_of_worktree;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
pub(crate) use default_tab::{
    FirstTab, expect_first_tab, forget_first_tabs, open_default_tab, open_held_back_tab,
    opens_tab_once_selected,
};
#[cfg(test)]
pub(crate) use host_agents::hear_agents as hear_agents_for_test;
pub(crate) use host_agents::{find_agents, find_agents_if_unanswered, known_agents, shell_name};

/// What this run knows of agent tabs beyond the saved workspace.
#[derive(Default)]
struct AgentLaunches {
    /// Opened this run; any other agent session is a saved one coming back.
    opened_this_run: HashSet<PaneId>,
    /// Each new tab's task, for its first launch only.
    pending_tasks: HashMap<PaneId, String>,
    /// Said once a run, or every relaunch of a saved tab would say it again.
    alerted_missing: HashSet<String>,
}

impl Global for AgentLaunches {}

/// What a pane's shell runs first; all empty for a plain shell.
#[derive(Debug, Default)]
pub(crate) struct PaneStart {
    pub(crate) command: Option<Vec<String>>,
    pub(crate) environment: Vec<(String, String)>,
    /// Kept over a plain shell, so a conversation started there by hand is the tab's to resume.
    pub(crate) agent: Option<String>,
    /// The agent's name, to alert that it could not start, once a run.
    pub(crate) missing_agent: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartProblem {
    NotInCatalogue,
    NotInstalled,
}

/// `None` for the custom command, which runs as written. One not on the
/// PATH passes until the host has answered: the shell then says it is missing.
fn start_problem(id: &str, host_agents: Option<&HostAgents>) -> Option<StartProblem> {
    if id == CUSTOM_ID {
        return None;
    }
    if agent(id).is_none() {
        return Some(StartProblem::NotInCatalogue);
    }
    match host_agents {
        Some(agents) if !agents.is_installed(id) => Some(StartProblem::NotInstalled),
        _ => None,
    }
}

/// `None` where neither an agent nor a task is asked for; else the agent
/// named or the place's own, refused where there is neither or it cannot start.
pub(crate) fn agent_to_start(
    named: Option<&str>,
    task: Option<&str>,
    fallback: Option<&str>,
    host_agents: Option<&HostAgents>,
) -> Result<Option<String>, ControlRefusal> {
    if named.is_none() && task.is_none() {
        return Ok(None);
    }
    let id = named.or(fallback).ok_or(ControlRefusal::NoAgentChosen {})?;
    match start_problem(id, host_agents) {
        Some(StartProblem::NotInCatalogue) => Err(ControlRefusal::NoAgent { id: id.to_owned() }),
        Some(StartProblem::NotInstalled) => {
            Err(ControlRefusal::AgentNotInstalled { id: id.to_owned() })
        }
        None => Ok(Some(id.to_owned())),
    }
}

/// The agents the worktree's host has, `None` until it has answered.
pub(crate) fn agents_of_worktree<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a HostAgents> {
    known_agents(host_of_worktree(worktree, cx)?.remote_name(), cx)
}

/// The agent the worktree's project prefers, which a task alone starts.
pub(crate) fn preferred_agent(worktree: &WorktreeId, cx: &App) -> Option<String> {
    let project = saved_workspace(cx)?.project_of(worktree)?;
    preferred_agent_of_project(project.id(), cx)
}

pub(crate) fn preferred_agent_of_project(project: &ProjectId, cx: &App) -> Option<String> {
    let workspace = saved_workspace(cx)?;
    let project = workspace.project(project)?;
    workspace.effective_agent_id(project).map(str::to_owned)
}

/// The menu offers it only where an agent was preferred as it opened, and the
/// setting may have changed since.
pub(crate) fn open_preferred_agent_tab(row: &WorktreeRowId, cx: &mut App) {
    match preferred_agent_of_project(&row.project, cx) {
        Some(agent) => {
            open_agent_tab(&row.worktree, None, &agent, None, cx);
        }
        None => alert(&no_agent_chosen(), cx),
    }
}

pub(crate) fn agent_display_name(id: &str) -> String {
    if id == CUSTOM_ID {
        return t!("option-custom-command");
    }
    agent(id).map_or_else(|| id.to_owned(), |agent| agent.name.to_owned())
}

/// What a New Tab menu offers after the shell: the agents the host found,
/// in catalogue order, then the custom command once one is written.
fn new_tab_agent_ids(host_agents: Option<&HostAgents>, custom_command: &str) -> Vec<String> {
    let mut ids: Vec<String> = AGENTS
        .iter()
        .map(|agent| agent.id)
        .filter(|id| host_agents.is_some_and(|agents| agents.is_installed(id)))
        .map(str::to_owned)
        .collect();
    if trimmed_of_all_whitespace_or_none(custom_command).is_some() {
        ids.push(CUSTOM_ID.to_owned());
    }
    ids
}

/// What a new tab in the worktree can start besides a shell.
pub(crate) fn new_tab_agents_of(worktree: &WorktreeId, cx: &App) -> Vec<String> {
    host_of_worktree(worktree, cx)
        .map(|host| new_tab_agents_on(host.remote_name(), cx))
        .unwrap_or_default()
}

pub(crate) fn new_tab_agents_on(host: Option<&str>, cx: &App) -> Vec<String> {
    let custom_command = saved_workspace(cx)
        .map(|workspace| workspace.custom_agent_command.as_str())
        .unwrap_or_default();
    new_tab_agent_ids(known_agents(host, cx), custom_command)
}

pub(crate) fn new_agent_tab_label(id: &str) -> String {
    if id == CUSTOM_ID {
        return t!("tab-new-custom-agent");
    }
    t!("tab-new-named-agent", agent = agent_display_name(id))
}

/// An empty task is none.
fn note_opened(session: PaneId, task: Option<&str>, cx: &mut App) {
    let launches = cx.default_global::<AgentLaunches>();
    launches.opened_this_run.insert(session);
    if let Some(task) = task.filter(|it| !it.is_empty()) {
        launches.pending_tasks.insert(session, task.to_owned());
    }
}

/// Its next launch resumes the saved conversation, as a relaunched app's does.
pub(crate) fn start_as_restored(session: PaneId, cx: &mut App) {
    let launches = cx.default_global::<AgentLaunches>();
    launches.opened_this_run.remove(&session);
}

#[cfg(test)]
pub(crate) fn pending_task_for_test(session: PaneId, cx: &App) -> Option<String> {
    let launches = cx.try_global::<AgentLaunches>()?;
    launches.pending_tasks.get(&session).cloned()
}

/// The store's agent tab; its command is built as its shell starts.
pub(crate) fn open_agent_tab(
    worktree: &WorktreeId,
    group: Option<GroupId>,
    agent: &str,
    task: Option<&str>,
    cx: &mut App,
) -> Option<TerminalTab> {
    let title = agent_display_name(agent);
    let tab = change(cx, |store| {
        let tab = store.open_tab(worktree, group, None)?;
        store.set_session_agent(tab.focused_session_id, agent, &title);
        Some(tab)
    })
    .flatten()?;
    note_opened(tab.focused_session_id, task, cx);
    Some(tab)
}

pub(crate) fn split_agent_pane(
    target: PaneId,
    axis: SplitAxis,
    agent: &str,
    task: Option<&str>,
    takes_focus: bool,
    cx: &mut App,
) -> Option<PaneId> {
    let title = agent_display_name(agent);
    let pane = change(cx, |store| {
        let pane = store.split_pane(target, axis, None, takes_focus)?;
        store.set_session_agent(pane, agent, &title);
        Some(pane)
    })
    .flatten()?;
    note_opened(pane, task, cx);
    Some(pane)
}

/// The session's agent, resumed where it was saved and its task given where
/// it is new; a plain shell where its agent is missing, said once a run.
pub(crate) fn pane_start(session: PaneId, host: Option<&str>, cx: &mut App) -> PaneStart {
    let agent_id =
        saved_workspace(cx).and_then(|workspace| workspace.session(session)?.agent_id.clone());
    let Some(agent_id) = agent_id else {
        return PaneStart::default();
    };
    let launches = cx.default_global::<AgentLaunches>();
    let is_restored = !launches.opened_this_run.contains(&session);
    let task = launches.pending_tasks.remove(&session);
    if start_problem(&agent_id, known_agents(host, cx)).is_some() {
        let launches = cx.default_global::<AgentLaunches>();
        let is_first = launches.alerted_missing.insert(agent_id.clone());
        return PaneStart {
            missing_agent: is_first.then(|| agent_display_name(&agent_id)),
            agent: Some(agent_id),
            ..PaneStart::default()
        };
    }
    let shell_name = shell_name(host, cx);
    let facts = StartFacts {
        is_restored,
        task: task.as_deref(),
        shell_name: &shell_name,
    };
    let started = saved_workspace(cx).and_then(|workspace| {
        let saved = workspace.session(session)?;
        agent_start(workspace, saved, &agent_id, &facts)
    });
    match started {
        Some(started) => PaneStart {
            command: Some(started.command),
            environment: started.environment,
            agent: Some(agent_id),
            missing_agent: None,
        },
        None => PaneStart {
            agent: Some(agent_id),
            ..PaneStart::default()
        },
    }
}

pub(crate) fn alert_missing_agent(name: &str, cx: &mut App) {
    let words = AlertWords::new(
        t!("error-not-installed-title", name = name),
        t!("error-agent-not-installed-message", agent = name),
    );
    alert_in_main_window(&words, cx);
}

#[cfg(test)]
pub(crate) fn hear_that_no_agent_is_installed(cx: &mut App) {
    let agents = HostAgents {
        shell: "/bin/zsh".into(),
        ..HostAgents::default()
    };
    hear_agents_for_test(None, agents, cx);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::test_support::scratch_project::scratch;

    #[test]
    fn a_new_tab_menu_offers_found_agents_in_catalogue_order_then_a_written_custom_command() {
        let host = host_with(&["codex", "claude"]);
        assert_eq!(
            new_tab_agent_ids(Some(&host), "  my-agent --fast "),
            ["claude", "codex", CUSTOM_ID]
        );
        for blank in ["  ", "\u{200b}"] {
            assert_eq!(new_tab_agent_ids(Some(&host), blank), ["claude", "codex"]);
        }
    }

    #[test]
    fn a_new_tab_menu_offers_only_the_shell_before_the_host_answers() {
        assert!(new_tab_agent_ids(None, "").is_empty());
    }

    #[test]
    fn a_pane_whose_agent_cannot_start_opens_a_shell_that_is_still_that_agents() {
        let scratch = scratch();
        let worktree = WorktreeId::new(&scratch.repository);
        scratch.cx.update(|cx| {
            hear_that_no_agent_is_installed(cx);
            for id in ["claude", CUSTOM_ID] {
                let tab = open_agent_tab(&worktree, None, id, None, cx).unwrap();

                let start = pane_start(tab.focused_session_id, None, cx);

                assert_eq!(start.command, None, "{id}");
                assert_eq!(start.agent.as_deref(), Some(id));
            }
        });
    }

    fn host_with(installed: &[&str]) -> HostAgents {
        HostAgents {
            shell: PathBuf::from("/bin/zsh"),
            installed: installed.iter().map(|it| (*it).to_owned()).collect(),
            fallback_reason: None,
        }
    }

    #[test]
    fn nothing_asked_starts_nothing_and_a_task_alone_starts_the_places_agent() {
        assert_eq!(agent_to_start(None, None, Some("claude"), None), Ok(None));
        assert_eq!(
            agent_to_start(None, Some("Fix it"), Some("claude"), None),
            Ok(Some("claude".to_owned()))
        );
        assert_eq!(
            agent_to_start(None, Some("Fix it"), None, None),
            Err(ControlRefusal::NoAgentChosen {})
        );
    }

    #[test]
    fn an_agent_named_wins_over_the_places_and_must_be_in_the_catalogue() {
        assert_eq!(
            agent_to_start(Some("codex"), None, Some("claude"), None),
            Ok(Some("codex".to_owned()))
        );
        assert_eq!(
            agent_to_start(Some("nonesuch"), None, None, None),
            Err(ControlRefusal::NoAgent {
                id: "nonesuch".to_owned()
            })
        );
    }

    #[test]
    fn an_agent_off_the_hosts_path_is_refused_once_the_host_has_answered() {
        let host = host_with(&["claude"]);
        assert_eq!(
            agent_to_start(Some("codex"), None, None, Some(&host)),
            Err(ControlRefusal::AgentNotInstalled {
                id: "codex".to_owned()
            })
        );
        assert_eq!(
            agent_to_start(Some("claude"), None, None, Some(&host)),
            Ok(Some("claude".to_owned()))
        );
        assert_eq!(
            agent_to_start(Some(CUSTOM_ID), None, None, Some(&host)),
            Ok(Some(CUSTOM_ID.to_owned()))
        );
    }
}
