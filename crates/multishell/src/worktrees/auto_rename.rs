//! Auto Rename as the app runs it: which agent, and what the outcome does to the row's name. The
//! git branch keeps its own. See docs/design/agents/auto-rename.md.

use std::collections::HashMap;

use gpui::{App, Context, Global, Subscription};
use multishell_core::integrations::agents::{Agent, agent};
use multishell_core::model::project::HostName;
use multishell_core::model::worktree::{Worktree, WorktreeId, WorktreeRowId};
use multishell_daemon::{
    ClientError, RenameFailure, RenameOutcome, RenameRun, RequestFailure, SessionState, StateNews,
};
use multishell_git::{DefaultBranch, MergeEvidence, MergeState, MergeVerdict, WorktreeStatus};
use multishell_subprocess::program_exit::ProgramExit;
use uuid::Uuid;

use super::has_stage;
use crate::agent_launch::known_agents;
use crate::app::log_error;
use crate::dialogs::alert_words::{AlertWords, said_then_ending};
use crate::dialogs::ask_failure::client_or_away_alert;
use crate::git_state;
use crate::hosts::Hosts;
use crate::notifications::{hear_auto_rename_failure, withdraw_about_worktree};
use crate::shared_settings::project_in_force;
use crate::unlisted::forget_gone;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

/// What the row shows of a run, until a failure is cleared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AutoRenameState {
    Running,
    Failed(String),
}

impl AutoRenameState {
    pub(crate) fn failure(&self) -> Option<&str> {
        match self {
            AutoRenameState::Running => None,
            AutoRenameState::Failed(reason) => Some(reason),
        }
    }
}

/// A run and its worktree as they were when it started.
struct TrackedRun {
    operation: Uuid,
    host: Option<HostName>,
    agent_name: &'static str,
    branch: Option<String>,
    name_at_start: Option<String>,
}

#[derive(Default)]
struct AutoRenames {
    states: HashMap<WorktreeId, AutoRenameState>,
    runs: HashMap<WorktreeId, TrackedRun>,
    stops_on_quit: bool,
    /// The row whose name field is open, which a landing name must not jump.
    open_name_field: Option<WorktreeId>,
}

impl Global for AutoRenames {}

/// The agent, model and effort a run uses, each checked against the
/// catalogue so nothing it does not list reaches a CLI.
#[derive(Debug, PartialEq, Eq)]
struct RenameChoice {
    agent: &'static Agent,
    model: Option<String>,
    effort: Option<String>,
}

/// No Rename agent means the project's agent at its own defaults; a custom
/// command or no agent means nothing to run.
fn rename_choice(
    rename_agent: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    project_agent: Option<&str>,
) -> Option<RenameChoice> {
    let Some(rename_agent) = rename_agent else {
        return project_agent.and_then(agent).map(|agent| RenameChoice {
            agent,
            model: None,
            effort: None,
        });
    };
    let agent = agent(rename_agent)?;
    let one_shot = &agent.one_shot;
    let model = model.filter(|it| one_shot.offers_model(it));
    let effort = effort.filter(|it| one_shot.offers_effort(it, model));
    Some(RenameChoice {
        agent,
        model: model.map(str::to_owned),
        effort: effort.map(str::to_owned),
    })
}

pub(crate) fn auto_rename_state<'a>(
    worktree: &WorktreeId,
    cx: &'a App,
) -> Option<&'a AutoRenameState> {
    cx.try_global::<AutoRenames>()?.states.get(worktree)
}

/// Redraws `V` as a run starts, ends or fails, which nothing else tells a view.
pub(crate) fn redraw_with_auto_renames<V: 'static>(cx: &mut Context<V>) -> Subscription {
    cx.observe_global::<AutoRenames>(|_, cx| cx.notify())
}

/// The sidebar's name field opened on `worktree`, or closed with `None`.
pub(crate) fn set_name_field_open(worktree: Option<&WorktreeId>, cx: &mut App) {
    cx.default_global::<AutoRenames>().open_name_field = worktree.cloned();
}

/// Whether the worktree menu's Auto Rename is enabled.
pub(crate) fn can_auto_rename(row: &WorktreeRowId, cx: &App) -> bool {
    planned_run(row, cx).is_some()
}

/// Nothing staged, and no commit of its own: at `base`'s tip, landed on it, or
/// the trunk with nothing unpushed. What is not read yet says nothing.
fn is_known_to_hold_nothing_to_name(
    worktree: &Worktree,
    base: &DefaultBranch,
    status: Option<&WorktreeStatus>,
    branch_tip: Option<&str>,
    verdict: Option<&MergeVerdict>,
) -> bool {
    let Some(status) = status.filter(|it| it.staged == 0) else {
        return false;
    };
    let Some(branch) = &worktree.branch else {
        return worktree.head == base.tip;
    };
    branch_tip == Some(base.tip.as_str())
        || verdict.is_some_and(|it| has_landed_whole(it, branch_tip, base))
        || (*branch == base.name_without_remote
            && status.upstream.as_ref() == Some(&base.short_name)
            && status.ahead == 0)
}

/// A verdict counts only for the tip and base it was read at: a read may wait rounds.
fn has_landed_whole(
    verdict: &MergeVerdict,
    branch_tip: Option<&str>,
    base: &DefaultBranch,
) -> bool {
    let is_on_base = matches!(
        &verdict.state,
        MergeState::Merged { evidence: MergeEvidence::Ancestor, into } if *into == base.short_name
    );
    is_on_base && branch_tip == Some(verdict.branch_tip.as_str())
}

/// The failure has been read, or a new run makes it old news; its banner goes too.
pub(crate) fn clear_auto_rename_failure(worktree: &WorktreeId, cx: &mut App) {
    let renames = cx.default_global::<AutoRenames>();
    if matches!(
        renames.states.get(worktree),
        Some(AutoRenameState::Failed(_))
    ) {
        renames.states.remove(worktree);
        withdraw_about_worktree(worktree, cx);
    }
}

/// The run that `auto_rename` would start, `None` where the item is off:
/// a bare worktree, one running or mid-stage, no base read yet, no agent.
fn planned_run(row: &WorktreeRowId, cx: &App) -> Option<(RenameRun, TrackedRun)> {
    let worktree = &row.worktree;
    let workspace = saved_workspace(cx)?;
    let listed = workspace.worktree_in_row(row)?;
    let project = workspace.project(&row.project)?;
    let is_running = auto_rename_state(worktree, cx) == Some(&AutoRenameState::Running);
    // A bare repository's empty index reads as the branch deleting every file.
    if listed.is_bare || is_running || has_stage(worktree, cx) {
        return None;
    }
    let base = git_state::default_branch_of(project.id(), cx)?;
    let status = git_state::status_of(worktree, cx);
    let branch_tip = git_state::branch_tip_of(listed, cx);
    let verdict = git_state::merge_verdict_of(listed, cx);
    if is_known_to_hold_nothing_to_name(listed, base, status, branch_tip, verdict) {
        return None;
    }
    let choice = rename_choice(
        workspace.rename_agent_id.as_deref(),
        workspace.rename_model.as_deref(),
        workspace.rename_effort.as_deref(),
        workspace.effective_agent_id(project),
    )?;
    let run = RenameRun {
        worktree: listed.folder().to_path_buf(),
        project: project.folder().to_path_buf(),
        default_branch_override: project_in_force(project, cx).settings.default_branch,
        agent: choice.agent.id.to_owned(),
        model: choice.model,
        effort: choice.effort,
    };
    let tracked = TrackedRun {
        operation: Uuid::new_v4(),
        host: project.host.clone(),
        agent_name: choice.agent.name,
        branch: listed.branch.clone(),
        name_at_start: workspace.custom_name_of(worktree).map(str::to_owned),
    };
    Some((run, tracked))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AutoRenameRefusal {
    /// Where the menu's item is off.
    Unavailable,
    HostAway(AlertWords),
}

/// The name lands when the agent answers.
pub(crate) fn auto_rename(row: &WorktreeRowId, cx: &mut App) -> Result<(), AutoRenameRefusal> {
    let worktree = &row.worktree;
    let (run, tracked) = planned_run(row, cx).ok_or(AutoRenameRefusal::Unavailable)?;
    let host = tracked.host.as_deref();
    let client = client_or_away_alert(host, cx).map_err(AutoRenameRefusal::HostAway)?;
    let id = worktree.clone();
    if known_agents(host, cx).is_none() {
        let message = t!("auto-rename-still-looking", agent = tracked.agent_name);
        clear_auto_rename_failure(worktree, cx);
        cx.default_global::<AutoRenames>()
            .states
            .insert(id, AutoRenameState::Failed(message));
        return Ok(());
    }
    stop_runs_on_quit(cx);
    clear_auto_rename_failure(worktree, cx);
    let operation = tracked.operation;
    let renames = cx.default_global::<AutoRenames>();
    renames.states.insert(id.clone(), AutoRenameState::Running);
    renames.runs.insert(id.clone(), tracked);
    let running = client.auto_rename(operation, run);
    cx.spawn(async move |cx| {
        let outcome = running.await;
        cx.update(|cx| finish(&id, operation, outcome, cx));
    })
    .detach();
    Ok(())
}

/// A worktree gone from the store stops its run, which would spend the user's
/// quota for up to 90 seconds; a removal refused or cancelled leaves it be.
pub(crate) fn forget_auto_renames_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    let mut stopped: Vec<TrackedRun> = Vec::new();
    forget_gone(
        |renames: &AutoRenames| {
            let mut kept = renames.states.keys().chain(renames.runs.keys());
            !kept.all(&is_listed)
        },
        |renames| {
            renames.states.retain(|worktree, _| is_listed(worktree));
            let gone = renames.runs.extract_if(|worktree, _| !is_listed(worktree));
            stopped.extend(gone.map(|(_, run)| run));
        },
        cx,
    );
    for run in &stopped {
        send_stop(run, cx);
    }
}

fn send_stop(run: &TrackedRun, cx: &App) {
    if let Some(client) = Hosts::client(run.host.as_deref(), cx) {
        drop(client.stop_operation(run.operation));
    }
}

/// A quit leaves no timer to end a run on a host whose daemon outlives it.
fn stop_runs_on_quit(cx: &mut App) {
    let renames = cx.default_global::<AutoRenames>();
    if renames.stops_on_quit {
        return;
    }
    renames.stops_on_quit = true;
    cx.on_app_quit(|cx| {
        let stops: Vec<_> = cx
            .try_global::<AutoRenames>()
            .into_iter()
            .flat_map(|renames| renames.runs.values())
            .filter_map(|run| {
                let client = Hosts::client(run.host.as_deref(), cx)?;
                Some(client.stop_operation(run.operation))
            })
            .collect();
        async move {
            for stop in stops {
                let _gone_or_ended = stop.await;
            }
        }
    })
    .detach();
}

/// Drops a run stopped or replaced, a worktree gone, or a branch neither the
/// start nor the read saw; a name given meanwhile beats the agent's.
fn finish(
    worktree: &WorktreeId,
    operation: Uuid,
    outcome: Result<RenameOutcome, ClientError>,
    cx: &mut App,
) {
    let renames = cx.default_global::<AutoRenames>();
    if renames
        .runs
        .get(worktree)
        .is_none_or(|run| run.operation != operation)
    {
        return;
    }
    let Some(run) = renames.runs.remove(worktree) else {
        return;
    };
    renames.states.remove(worktree);
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(ClientError::Refused(RequestFailure::Stopped)) => return,
        Err(error) => RenameOutcome {
            branch: run.branch.clone(),
            result: Err(RenameFailure::CouldNotStart {
                reason: error.to_string(),
            }),
        },
    };
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let Some(listed) = workspace.worktree(worktree) else {
        return;
    };
    if listed.branch != outcome.branch && listed.branch != run.branch {
        return;
    }
    match outcome.result {
        Ok(name) => {
            let name_now = workspace.custom_name_of(worktree);
            let is_name_field_open = cx
                .try_global::<AutoRenames>()
                .is_some_and(|renames| renames.open_name_field.as_deref() == Some(worktree));
            if takes_agents_name(name_now, run.name_at_start.as_deref(), is_name_field_open) {
                change(cx, |store| store.set_custom_name(worktree, Some(&name)));
            }
        }
        Err(failure) => {
            let message = failure_message(&failure, run.agent_name);
            let worktree_name = workspace.display_name_of(listed);
            log_error(&format!("auto-renaming {worktree_name}"), &message);
            let news = failure_news(&failure, &message);
            cx.default_global::<AutoRenames>()
                .states
                .insert(worktree.clone(), AutoRenameState::Failed(message));
            if let Some(news) = news {
                hear_auto_rename_failure(worktree, &news, cx);
            }
        }
    }
}

/// A name the user gave meanwhile, or one they are typing, beats the agent's.
fn takes_agents_name(
    name_now: Option<&str>,
    name_at_start: Option<&str>,
    is_name_field_open: bool,
) -> bool {
    !is_name_field_open && name_now == name_at_start
}

/// A failure the agent's run brought, possibly a minute after the click, goes
/// out as a Failed banner; one git's reads bring is the row's to say.
fn failure_news(failure: &RenameFailure, message: &str) -> Option<StateNews> {
    failure.arrives_late().then(|| StateNews {
        state: SessionState::Failed,
        message: Some(message.to_owned()),
        duration: None,
        is_silent: false,
        asks_question: false,
    })
}

fn failure_message(failure: &RenameFailure, agent: &str) -> String {
    match failure {
        RenameFailure::AgentFailed { exit, said } if said.is_empty() => match *exit {
            ProgramExit::Code(status) => {
                t!("auto-rename-agent-exited", agent = agent, status = status)
            }
            ProgramExit::Signal(_) => said_then_ending(said, t!("ended-by-signal")),
        },
        RenameFailure::AgentFailed { said, .. } => {
            t!("auto-rename-agent-said", agent = agent, said = said.clone())
        }
        RenameFailure::CouldNotStart { reason } => {
            t!(
                "auto-rename-could-not-start",
                agent = agent,
                reason = reason.clone()
            )
        }
        RenameFailure::NoDefaultBranch => t!("auto-rename-no-default-branch"),
        RenameFailure::NoName => t!("auto-rename-no-name", agent = agent),
        RenameFailure::NoSharedHistory { base } => {
            t!("auto-rename-no-shared-history", base = base.clone())
        }
        RenameFailure::NothingToName => t!("auto-rename-nothing-to-name"),
        RenameFailure::NotInstalled => t!("auto-rename-not-installed", agent = agent),
        RenameFailure::TimedOut { seconds } => {
            t!("auto-rename-timed-out", agent = agent, seconds = *seconds)
        }
        RenameFailure::UnreadableBranch { reason } => {
            t!("auto-rename-unreadable-branch", reason = reason.clone())
        }
    }
}

#[cfg(test)]
pub(crate) fn set_state_for_test(worktree: &WorktreeId, state: AutoRenameState, cx: &mut App) {
    cx.default_global::<AutoRenames>()
        .states
        .insert(worktree.clone(), state);
}

#[cfg(test)]
mod tests;
