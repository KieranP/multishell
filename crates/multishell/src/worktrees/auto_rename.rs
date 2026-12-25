//! Auto Rename as the app runs it: which agent, and what the outcome does to the row's name. The
//! git branch keeps its own. See docs/design/agents/auto-rename.md.

use std::collections::HashMap;

use gpui::{App, Context, Global, Subscription};
use multishell_core::integrations::agents::{Agent, agent};
use multishell_core::model::project::HostName;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{
    ClientError, RenameFailure, RenameOutcome, RenameRun, RequestFailure, SessionState, StateNews,
};
use multishell_git::{DefaultBranch, MergeEvidence, MergeState, MergeVerdict, WorktreeStatus};
use uuid::Uuid;

use super::{display_name, stage_of};
use crate::agent_launch::known_agents;
use crate::alert_words::AlertWords;
use crate::app::log_error;
use crate::ask_failure::client_or_alert;
use crate::git_state;
use crate::hosts::{Hosts, host_of_project};
use crate::notifications::{hear_auto_rename_failure, withdraw_about_worktree};
use crate::shared_settings::project_in_force;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

/// What the row shows of a run, until a failure is cleared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AutoRenameState {
    Running,
    Failed(String),
}

/// A run under way, as it was when it started.
struct Run {
    operation: Uuid,
    host: Option<HostName>,
    agent_name: &'static str,
    branch: Option<String>,
    name_at_start: Option<String>,
}

#[derive(Default)]
struct AutoRenames {
    states: HashMap<WorktreeId, AutoRenameState>,
    runs: HashMap<WorktreeId, Run>,
    stops_on_quit: bool,
    /// The row whose name field is open, which a landing name must not jump.
    naming: Option<WorktreeId>,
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
    cx.default_global::<AutoRenames>().naming = worktree.cloned();
}

/// Whether the worktree menu's Auto Rename is enabled.
pub(crate) fn can_auto_rename(worktree: &WorktreeId, cx: &App) -> bool {
    planned_run(worktree, cx).is_some()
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
fn planned_run(worktree: &WorktreeId, cx: &App) -> Option<(RenameRun, &'static str)> {
    let workspace = saved_workspace(cx)?;
    let listed = workspace.worktree(worktree)?;
    let project = workspace.project(&listed.project_id)?;
    let is_running = auto_rename_state(worktree, cx) == Some(&AutoRenameState::Running);
    // A bare repository's empty index reads as the branch deleting every file.
    if listed.is_bare || is_running || stage_of(worktree, cx).is_some() {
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
    Some((run, choice.agent.name))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AutoRenameRefusal {
    /// Where the menu's item is off.
    Unavailable,
    HostAway(AlertWords),
}

/// The name lands when the agent answers.
pub(crate) fn auto_rename(worktree: &WorktreeId, cx: &mut App) -> Result<(), AutoRenameRefusal> {
    let (run, agent_name) = planned_run(worktree, cx).ok_or(AutoRenameRefusal::Unavailable)?;
    let workspace = saved_workspace(cx).ok_or(AutoRenameRefusal::Unavailable)?;
    let listed = workspace
        .worktree(worktree)
        .ok_or(AutoRenameRefusal::Unavailable)?;
    let host = host_of_project(&listed.project_id, cx)
        .ok_or(AutoRenameRefusal::Unavailable)?
        .remote_name()
        .map(str::to_owned);
    let client = client_or_alert(host.as_deref(), cx).map_err(AutoRenameRefusal::HostAway)?;
    let started = Run {
        operation: Uuid::new_v4(),
        host: host.clone(),
        agent_name,
        branch: listed.branch.clone(),
        name_at_start: workspace.custom_worktree_names.get(worktree).cloned(),
    };
    let id = worktree.clone();
    if known_agents(host.as_deref(), cx).is_none() {
        let message = t!("auto-rename-still-looking", agent = agent_name);
        clear_auto_rename_failure(worktree, cx);
        cx.default_global::<AutoRenames>()
            .states
            .insert(id, AutoRenameState::Failed(message));
        return Ok(());
    }
    stop_runs_on_quit(cx);
    clear_auto_rename_failure(worktree, cx);
    let operation = started.operation;
    let renames = cx.default_global::<AutoRenames>();
    renames.states.insert(id.clone(), AutoRenameState::Running);
    renames.runs.insert(id.clone(), started);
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
pub(crate) fn forget_auto_renames_but(kept: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    let Some(renames) = cx.try_global::<AutoRenames>() else {
        return;
    };
    let is_any_gone = renames
        .states
        .keys()
        .chain(renames.runs.keys())
        .any(|it| !kept(it));
    if !is_any_gone {
        return;
    }
    let renames = cx.default_global::<AutoRenames>();
    renames.states.retain(|worktree, _| kept(worktree));
    let gone: Vec<WorktreeId> = renames
        .runs
        .keys()
        .filter(|it| !kept(it))
        .cloned()
        .collect();
    let stopped: Vec<Run> = gone
        .iter()
        .filter_map(|it| renames.runs.remove(it))
        .collect();
    for run in &stopped {
        send_stop(run, cx);
    }
}

fn send_stop(run: &Run, cx: &App) {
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
            let name_now = workspace.custom_worktree_names.get(worktree);
            let is_name_field_open = cx
                .try_global::<AutoRenames>()
                .is_some_and(|renames| renames.naming.as_deref() == Some(worktree));
            if takes_agents_name(name_now, run.name_at_start.as_ref(), is_name_field_open) {
                change(cx, |store| store.set_custom_name(worktree, Some(&name)));
            }
        }
        Err(failure) => {
            let message = failure_message(&failure, run.agent_name);
            let worktree_name = display_name(workspace, listed);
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
    name_now: Option<&String>,
    name_at_start: Option<&String>,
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
        RenameFailure::AgentFailed { status, said } if said.is_empty() => {
            t!("auto-rename-agent-exited", agent = agent, status = *status)
        }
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
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use gpui::TestAppContext;
    use multishell_core::integrations::agents::CUSTOM_ID;
    use multishell_core::model::settings::{NotifiableState, NotificationPreference};
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::worktrees::HookRun;
    use multishell_test_support::scratch::shell_wait_for;
    use tempfile::TempDir;

    use super::*;
    use crate::git_state::{
        default_branch_for_test, hear_branches_for_test, hear_merge_for_test, hear_status_for_test,
    };
    use crate::notifications::hear_worktree_news;
    use crate::scratch_project::{Scratch, scratch};

    const PROJECT: &str = "/repos/acme";
    const FEATURE: &str = "/repos/acme-search";

    fn app_whose_auto_rename_timed_out() -> (TempDir, TestAppContext) {
        let timed_out = RenameOutcome {
            branch: Some("search".to_owned()),
            result: Err(RenameFailure::TimedOut { seconds: 90 }),
        };
        app_whose_auto_rename_ended(timed_out, "search")
    }

    /// Begun on the branch `search`, the worktree listed on `branch_now` by its end.
    fn app_whose_auto_rename_ended(
        outcome: RenameOutcome,
        branch_now: &str,
    ) -> (TempDir, TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let project = &ProjectId::new(PROJECT);
        let mut feature = Worktree::new(Path::new(FEATURE), project.clone(), "search".to_owned());
        feature.branch = Some(branch_now.to_owned());
        store.add_project(project, None);
        store.replace_worktrees(vec![feature], project, &BTreeSet::new());
        store.set_preferred_agent(Some("claude"));
        let mut preference = NotificationPreference::default();
        preference.set(NotifiableState::Failed, true);
        store.set_notification_preference(preference);

        let cx = TestAppContext::single();
        cx.update(|cx| {
            cx.set_app_identity("multishell.test", "Multishell");
            crate::notifications::init(cx);
            crate::workspace_state::set_store_for_test(store, cx);
            let base = default_branch_for_test("origin/main");
            git_state::hear_default_branch_for_test(project.clone(), Some(base), cx);
            let operation = Uuid::new_v4();
            let run = Run {
                operation,
                host: None,
                agent_name: "Claude Code",
                branch: Some("search".to_owned()),
                name_at_start: None,
            };
            let renames = cx.default_global::<AutoRenames>();
            renames.runs.insert(WorktreeId::new(FEATURE), run);
            renames
                .states
                .insert(WorktreeId::new(FEATURE), AutoRenameState::Running);
            finish(&WorktreeId::new(FEATURE), operation, Ok(outcome), cx);
        });
        cx.run_until_parked();
        (folder, cx)
    }

    #[test]
    fn a_name_is_kept_only_where_the_branch_the_agent_read_is_still_checked_out() {
        for (read, branch_now, name) in [
            ("search", "other", None),
            ("billing", "billing", Some("Billing export")),
        ] {
            let outcome = RenameOutcome {
                branch: Some(read.to_owned()),
                result: Ok("Billing export".to_owned()),
            };
            let (_folder, cx) = app_whose_auto_rename_ended(outcome, branch_now);

            cx.read(|cx| {
                let names = &saved_workspace(cx).unwrap().custom_worktree_names;
                let given = names.get(&WorktreeId::new(FEATURE)).map(String::as_str);
                assert_eq!(given, name, "{branch_now}");
                assert_eq!(auto_rename_state(&WorktreeId::new(FEATURE), cx), None);
            });
        }
    }

    #[test]
    fn an_auto_rename_failure_banner_says_so_before_where_it_is() {
        let (_folder, cx) = app_whose_auto_rename_timed_out();

        let banners = cx.delivered_system_notifications();
        assert_eq!(banners.len(), 1);
        assert_eq!(banners[0].title, "Auto Rename failed · acme › search");
        assert_eq!(
            banners[0].body,
            "Claude Code gave no name within 90 seconds."
        );
    }

    #[test]
    fn clearing_an_auto_rename_failure_takes_its_banner_down() {
        let (_folder, cx) = app_whose_auto_rename_timed_out();

        cx.update(|cx| clear_auto_rename_failure(&WorktreeId::new(FEATURE), cx));
        cx.run_until_parked();

        assert!(cx.delivered_system_notifications().is_empty());
        assert_eq!(cx.dismissed_system_notifications().len(), 1);
    }

    #[test]
    fn a_new_auto_rename_run_takes_the_last_failures_banner_down() {
        let (_folder, cx) = app_whose_auto_rename_timed_out();

        cx.executor().allow_parking();
        cx.update(Hosts::start_for_test);

        let started = cx.update(|cx| auto_rename(&WorktreeId::new(FEATURE), cx));
        cx.run_until_parked();

        assert_eq!(started, Ok(()));
        assert!(cx.delivered_system_notifications().is_empty());
        let state = cx.update(|cx| auto_rename_state(&WorktreeId::new(FEATURE), cx).cloned());
        assert!(
            matches!(&state, Some(AutoRenameState::Failed(why)) if why.contains("still asking")),
            "{state:?}"
        );
    }

    #[test]
    fn clearing_where_no_auto_rename_failed_leaves_a_reports_banner_up() {
        let (_folder, cx) = app_whose_auto_rename_timed_out();
        cx.update(|cx| {
            clear_auto_rename_failure(&WorktreeId::new(FEATURE), cx);
            let report = StateNews {
                state: SessionState::Failed,
                message: None,
                duration: None,
                is_silent: false,
                asks_question: false,
            };
            hear_worktree_news(&WorktreeId::new(FEATURE), &report, cx);
            clear_auto_rename_failure(&WorktreeId::new(FEATURE), cx);
        });
        cx.run_until_parked();

        let banners = cx.delivered_system_notifications();
        assert_eq!(banners.len(), 1);
        assert_eq!(banners[0].title, "search · acme › search");
    }

    /// The item over a worktree on `branch` whose files are all committed.
    struct Item {
        _folder: TempDir,
        cx: TestAppContext,
        worktree: Worktree,
    }

    impl Item {
        fn over(branch: Option<&str>, head: &str) -> Item {
            let (folder, mut store) = crate::workspace::tests::store_with_one_project();
            let project = &ProjectId::new(PROJECT);
            store.add_project(project, None);
            let mut worktree = Worktree::new(Path::new(FEATURE), project.clone(), head.to_owned());
            worktree.branch = branch.map(str::to_owned);
            store.replace_worktrees(vec![worktree.clone()], project, &BTreeSet::new());
            store.set_preferred_agent(Some("claude"));
            let cx = TestAppContext::single();
            cx.update(|cx| {
                crate::workspace_state::set_store_for_test(store, cx);
                hear_status_for_test(WorktreeId::new(FEATURE), WorktreeStatus::default(), cx);
            });
            Item {
                _folder: folder,
                cx,
                worktree,
            }
        }

        fn scan(&self, base: &str, tips: &[(&str, &str)]) {
            let base = default_branch_for_test(base);
            self.cx
                .update(|cx| hear_branches_for_test(ProjectId::new(PROJECT), Some(base), tips, cx));
        }

        fn lands_on(&self, base: &str) {
            let merged = MergeState::Merged {
                evidence: MergeEvidence::Ancestor,
                into: base.to_owned(),
            };
            self.cx
                .update(|cx| hear_merge_for_test(&self.worktree, merged, cx));
        }

        fn is_offered(&self) -> bool {
            self.cx
                .update(|cx| can_auto_rename(&WorktreeId::new(FEATURE), cx))
        }
    }

    #[test]
    fn a_verdict_read_against_another_base_does_not_hold_the_item_back() {
        let item = Item::over(Some("search"), "a1");
        item.scan("origin/main", &[("search", "a1")]);
        item.lands_on("origin/main");
        assert!(!item.is_offered());

        item.scan("origin/develop", &[("search", "a1")]);

        assert!(item.is_offered());
    }

    #[test]
    fn a_landed_branch_that_moves_again_is_offered_though_its_merge_read_waits() {
        let item = Item::over(Some("search"), "a1");
        item.scan("origin/main", &[("search", "a1")]);
        item.lands_on("origin/main");
        assert!(!item.is_offered());

        item.scan("origin/main", &[("search", "b2")]);

        assert!(item.is_offered());
    }

    #[test]
    fn a_branch_or_a_detached_head_at_its_bases_tip_has_nothing_to_name() {
        let at_tip = "tip-of-origin/main";
        let branch = Item::over(Some("search"), "a1");
        let detached = Item::over(None, at_tip);
        branch.scan("origin/main", &[("search", at_tip)]);
        detached.scan("origin/main", &[]);
        assert!(!branch.is_offered());
        assert!(!detached.is_offered());

        branch.scan("origin/main", &[("search", "b2")]);
        detached.scan("origin/develop", &[]);

        assert!(branch.is_offered());
        assert!(detached.is_offered());
    }

    fn resolve(
        agent: Option<&str>,
        model: Option<&str>,
        effort: Option<&str>,
        project_agent: Option<&str>,
    ) -> Option<RenameChoice> {
        rename_choice(agent, model, effort, project_agent)
    }

    #[test]
    fn the_chosen_agent_runs_at_the_chosen_model_and_effort() {
        let chosen = resolve(
            Some("codex"),
            Some("gpt-6-luna"),
            Some("high"),
            Some("claude"),
        )
        .unwrap();
        assert_eq!(chosen.agent.id, "codex");
        assert_eq!(chosen.model.as_deref(), Some("gpt-6-luna"));
        assert_eq!(chosen.effort.as_deref(), Some("high"));
    }

    #[test]
    fn with_no_rename_agent_the_projects_agent_runs_at_its_own_defaults() {
        let fallback = resolve(None, Some("haiku"), Some("low"), Some("gemini")).unwrap();
        assert_eq!(fallback.agent.id, "gemini");
        assert_eq!((fallback.model, fallback.effort), (None, None));
    }

    #[test]
    fn a_custom_command_or_no_agent_has_nothing_to_run() {
        assert_eq!(resolve(None, None, None, Some(CUSTOM_ID)), None);
        assert_eq!(resolve(None, None, None, None), None);
        assert_eq!(
            resolve(Some("future-agent"), None, None, Some("claude")),
            None
        );
    }

    #[test]
    fn a_model_or_effort_the_catalogue_does_not_list_goes_unpassed() {
        let unknown_model = resolve(Some("claude"), Some("claude-2"), Some("low"), None).unwrap();
        assert_eq!(unknown_model.model, None);
        assert_eq!(unknown_model.effort.as_deref(), Some("low"));
        let unknown_effort = resolve(Some("codex"), Some("gpt-5.5"), Some("ultra"), None).unwrap();
        assert_eq!(unknown_effort.model.as_deref(), Some("gpt-5.5"));
        assert_eq!(unknown_effort.effort, None);
    }

    #[test]
    fn an_agent_with_no_effort_flag_is_handed_none() {
        let gemini = resolve(Some("gemini"), Some("flash"), Some("high"), None).unwrap();
        assert_eq!(gemini.effort, None);
    }

    #[test]
    fn a_branch_landed_whole_on_its_base_with_nothing_staged_has_nothing_to_name() {
        let feature = listed_on("search");
        let base = default_branch_for_test("origin/main");
        let read_as = |state| MergeVerdict {
            state,
            branch_tip: "a1".to_owned(),
        };
        let merged = read_as(MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "origin/main".to_owned(),
        });
        let holds_nothing = |status: Option<&WorktreeStatus>, verdict: Option<&MergeVerdict>| {
            is_known_to_hold_nothing_to_name(&feature, &base, status, Some("a1"), verdict)
        };
        let clean = WorktreeStatus::default();
        let staged = WorktreeStatus {
            staged: 1,
            ..WorktreeStatus::default()
        };

        assert!(holds_nothing(Some(&clean), Some(&merged)));
        assert!(!holds_nothing(Some(&staged), Some(&merged)));
        assert!(!holds_nothing(None, Some(&merged)));
        assert!(!holds_nothing(
            Some(&clean),
            Some(&read_as(MergeState::Unmerged))
        ));
        assert!(!holds_nothing(Some(&clean), None));
    }

    #[test]
    fn the_trunk_with_nothing_past_its_upstream_has_nothing_to_name() {
        let main = listed_on("main");
        let holds_nothing = |status: &WorktreeStatus, base: &str| {
            let base = default_branch_for_test(base);
            is_known_to_hold_nothing_to_name(&main, &base, Some(status), Some("a1"), None)
        };
        let level = WorktreeStatus {
            upstream: Some("origin/main".to_owned()),
            behind: 3,
            ..WorktreeStatus::default()
        };
        let ahead = WorktreeStatus {
            ahead: 2,
            ..level.clone()
        };

        assert!(holds_nothing(&level, "origin/main"));
        assert!(!holds_nothing(&level, "fork/main"));
        assert!(!holds_nothing(&ahead, "origin/main"));
    }

    fn listed_on(branch: &str) -> Worktree {
        let mut worktree =
            Worktree::new(Path::new(FEATURE), ProjectId::new(PROJECT), "a1".to_owned());
        worktree.branch = Some(branch.to_owned());
        worktree
    }

    #[test]
    fn the_agents_name_lands_only_where_the_user_has_not_named_it_or_is_naming_it() {
        let given = "Search".to_owned();
        assert!(takes_agents_name(None, None, false));
        assert!(!takes_agents_name(Some(&given), None, false));
        assert!(!takes_agents_name(None, None, true));
    }

    #[test]
    fn only_a_failure_the_agent_brought_is_a_failed_banner_saying_why() {
        let late = failure_news(&RenameFailure::TimedOut { seconds: 90 }, "gave no name").unwrap();
        assert_eq!(late.state, SessionState::Failed);
        assert_eq!(late.message.as_deref(), Some("gave no name"));
        assert_eq!(failure_news(&RenameFailure::NothingToName, "nothing"), None);
    }

    #[test]
    fn a_project_with_no_default_branch_is_said_to_have_none() {
        assert_eq!(
            failure_message(&RenameFailure::NoDefaultBranch, "Codex"),
            "This project has no default branch, so there is nothing to compare this branch with."
        );
    }

    #[test]
    fn an_agent_that_said_nothing_is_worded_by_its_exit_status() {
        let silent = RenameFailure::AgentFailed {
            status: 2,
            said: String::new(),
        };
        let spoke = RenameFailure::AgentFailed {
            status: 2,
            said: "not logged in".to_owned(),
        };
        assert!(failure_message(&silent, "Codex").contains("exit status"));
        assert!(failure_message(&spoke, "Codex").contains("not logged in"));
    }

    /// A script stands in for the agent, under the operation a stop names.
    fn scratch_renaming() -> (Scratch, WorktreeId, PathBuf) {
        let mut scratch = scratch();
        let worktree = WorktreeId::new(&scratch.repository);
        let (started, stopped) = (scratch.root.join("started"), scratch.root.join("stopped"));
        let standing_in = HookRun {
            script: format!(
                "trap ': > \"{}\"; exit 1' HUP\n: > \"{}\"\n{}",
                stopped.display(),
                started.display(),
                shell_wait_for(&stopped)
            ),
            directory: worktree.to_path_buf(),
            environment: vec![("HISTFILE".to_owned(), String::new())],
            unset: Vec::new(),
            timeout: None,
            directory_if_gone: None,
            shell: Some(PathBuf::from("/bin/sh")),
        };
        let operation = Uuid::new_v4();
        let run = Run {
            operation,
            host: None,
            agent_name: "Claude Code",
            branch: None,
            name_at_start: None,
        };
        scratch.cx.update(|cx| {
            let client = Hosts::client(None, cx).unwrap();
            let renames = cx.default_global::<AutoRenames>();
            renames.runs.insert(worktree.clone(), run);
            cx.spawn(async move |_| client.run_hook(operation, standing_in).await)
                .detach();
        });
        scratch.until(|_| started.exists());
        (scratch, worktree, stopped)
    }

    #[test]
    fn a_worktree_gone_from_the_list_has_its_agent_stopped_and_one_still_listed_does_not() {
        let (mut scratch, worktree, stopped) = scratch_renaming();

        scratch
            .cx
            .update(|cx| forget_auto_renames_but(|it| *it == worktree, cx));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!stopped.exists());

        scratch
            .cx
            .update(|cx| forget_auto_renames_but(|_| false, cx));
        scratch.until(|_| stopped.exists());
    }

    #[test]
    fn quitting_stops_the_agent_of_a_rename_under_way() {
        let (mut scratch, _, stopped) = scratch_renaming();
        scratch.cx.update(stop_runs_on_quit);

        scratch.cx.quit();

        scratch.until(|_| stopped.exists());
    }
}
