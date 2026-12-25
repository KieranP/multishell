//! The helper's requests about worktrees. See docs/develop/helper.md.

use multishell_core::model::project::ProjectId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, AsyncApp};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::on_disk::comparable_path;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, NewWorktreeOrder, ProjectControlId, ProjectReference,
    WorktreeControlId, WorktreeRemovalOrder, WorktreeUpdateOrder, control_id,
};
use multishell_daemon::worktrees::BaseUpdateOutcome;
use multishell_git::BranchDeletion;
use serde_json::{Value, json};

use super::pending_answer::PendingAnswer;
use super::project_requests::named_project;
use super::worktree_description::{GitDescription, worktree_description, worktree_entry};
use super::{json_reply, unless_alerted};
use crate::agent_launch::{self, FirstTab};
use crate::alerts::alert_in_main_window;
use crate::ask_failure::client_or_alert;
use crate::git_state;
use crate::hosts::{Hosts, host_of_project};
use crate::services;
use crate::workspace::{close_name_field_of, uncovered_selected_worktree, workspace_window};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{
    self, AutoRenameRefusal, BranchChoice, CreatedWorktree, CreationFailure, EndedUpdate,
    NewWorktree, RemovalFailure, RemovalNotice, RemovalOrder, WorktreeTabs,
};

pub(super) fn known_worktree(
    id: &WorktreeControlId,
    cx: &App,
) -> Result<WorktreeId, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| worktrees::worktree_with_control_id(workspace, id))
        .map(|worktree| worktree.id().clone())
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.to_owned() })
}

pub(super) fn named_or_in_view(
    id: Option<&WorktreeControlId>,
    cx: &App,
) -> Result<WorktreeId, ControlRefusal> {
    match id {
        Some(id) => known_worktree(id, cx),
        None => uncovered_selected_worktree(cx)
            .cloned()
            .ok_or(ControlRefusal::NothingInView {}),
    }
}

/// The worktree the helper names, refused where it is mid-stage or its folder
/// is not there.
pub(super) fn ready_worktree(
    id: &WorktreeControlId,
    cx: &mut App,
) -> Result<WorktreeId, ControlRefusal> {
    let worktree = known_worktree(id, cx)?;
    if worktrees::stage_of(&worktree, cx).is_some() {
        return Err(ControlRefusal::WorktreeNotReady { id: id.to_owned() });
    }
    refuse_missing_folder(&worktree, cx)?;
    Ok(worktree)
}

fn refuse_missing_folder(worktree: &WorktreeId, cx: &mut App) -> Result<(), ControlRefusal> {
    match worktrees::folder_refusal(worktree, cx) {
        Some(words) => Err(words.into()),
        None => Ok(()),
    }
}

pub(super) fn list_worktrees(
    project: Option<&ProjectControlId>,
    cx: &App,
) -> Result<ControlReply, ControlRefusal> {
    let Some(workspace) = saved_workspace(cx) else {
        return Ok(json_reply(&json!([])));
    };
    let project = project.map(|id| named_project(id, cx)).transpose()?;
    let tabs = worktree_tabs(cx);
    let entries: Vec<Value> = workspace
        .worktrees
        .iter()
        .filter(|worktree| {
            project
                .as_ref()
                .is_none_or(|project| worktree.project_id == *project)
        })
        .map(|worktree| {
            let id = worktree.id();
            let is_busy = worktrees::stage_of(id, cx).is_some();
            let tabs = tabs.get(id).copied().unwrap_or_default();
            worktree_entry(workspace, worktree, tabs, is_busy)
        })
        .collect();
    Ok(json_reply(&Value::Array(entries)))
}

fn worktree_tabs(cx: &App) -> HashMap<WorktreeId, WorktreeTabs> {
    workspace_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map(|workspace| workspace.worktree_tabs(cx))
        .unwrap_or_default()
}

/// Git is read first, past the pace and in the background too, unless the
/// worktree is mid-stage.
pub(super) fn describe_worktree(id: WorktreeControlId, pending: PendingAnswer, cx: &mut App) {
    let known = known_worktree(&id, cx);
    let is_busy = known
        .as_ref()
        .is_ok_and(|folder| worktrees::stage_of(folder, cx).is_some());
    cx.spawn(async move |cx| {
        let reply = match known {
            Err(refusal) => Err(refusal),
            Ok(folder) => {
                let worktree_host = cx.update(|cx| Hosts::of_worktree(&folder, cx));
                let is_status_fresh = match worktree_host {
                    Some(host) if !is_busy => git_state::read_status_now(folder, host, cx).await,
                    _ => false,
                };
                cx.update(|cx| description(&id, is_status_fresh, cx))
            }
        };
        pending.answer(reply.into());
    })
    .detach();
}

fn description(
    id: &WorktreeControlId,
    is_status_fresh: bool,
    cx: &App,
) -> Result<ControlReply, ControlRefusal> {
    let (workspace, worktree) = saved_workspace(cx)
        .and_then(|workspace| {
            let worktree = worktrees::worktree_with_control_id(workspace, id)?;
            Some((workspace, worktree))
        })
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.to_owned() })?;
    let folder = worktree.id();
    let stage = worktrees::stage_of(folder, cx);
    let tabs = worktree_tabs(cx).get(folder).copied().unwrap_or_default();
    let entry = worktree_entry(workspace, worktree, tabs, stage.is_some());
    let merge = git_state::merge_state_of(worktree, cx);
    let git = GitDescription {
        status: git_state::status_of(folder, cx),
        is_status_fresh,
        merge: merge.as_deref(),
        last_commit: git_state::last_commit_of(worktree, cx),
        stop: worktrees::update_stop(folder, cx),
        base_update_step: worktrees::base_update_step(folder, cx),
        services: services::of_worktree(worktree, cx),
    };
    Ok(json_reply(&worktree_description(
        entry,
        workspace.port_of(folder),
        stage,
        &git,
    )))
}

/// Replied once git has made it; the post-create hook runs on in the pane.
/// The helper's exit, Ctrl-C included, stops the pre-create hook or git's add.
pub(super) fn new_worktree(
    order: NewWorktreeOrder,
    withdrawn: impl Future<Output = ()> + 'static,
    pending: PendingAnswer,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let planned = match new_worktree_project(&order.project, cx).await {
            Ok(project) => cx
                .update(|cx| first_tab(&order, &project, cx))
                .map(|first_tab| (first_tab, project)),
            Err(refusal) => Err(refusal),
        };
        let (first_tab, project) = match planned {
            Ok(planned) => planned,
            Err(refusal) => {
                return pending.refuse(refusal);
            }
        };
        let branch = if order.creates_branch {
            BranchChoice::New {
                typed: order.branch,
                start_point: order.start_point,
            }
        } else {
            BranchChoice::Existing(order.branch)
        };
        let order = NewWorktree {
            project,
            branch,
            selects: order.selects_worktree,
            first_tab,
        };
        let creating = cx.update(|cx| worktrees::create_worktree(order, |_, _| {}, withdrawn, cx));
        let created = creating.await;
        let reply = cx.update(|cx| creation_reply(created, cx));
        pending.answer(reply);
    })
    .detach();
}

async fn new_worktree_project(
    reference: &ProjectReference,
    cx: &mut AsyncApp,
) -> Result<ProjectId, ControlRefusal> {
    match reference {
        ProjectReference::Id { id } => cx.update(|cx| named_project(id, cx)),
        ProjectReference::Holding { directory } => {
            let folders = cx.update(|cx| saved_workspace(cx).map(project_folders));
            let inside = PathBuf::from(directory);
            let holding = cx.background_spawn(async move { project_holding(&folders?, &inside) });
            let not_held = || ControlRefusal::NoProjectHolding {
                path: directory.clone(),
            };
            holding.await.ok_or_else(not_held)
        }
    }
}

/// A folder of a project's, its own or a worktree's.
struct ProjectFolder {
    folder: PathBuf,
    project: ProjectId,
    is_worktree: bool,
    is_on_this_machine: bool,
}

fn project_folders(workspace: &SavedWorkspace) -> Vec<ProjectFolder> {
    let folder_of = |folder: &Path, project: &ProjectId, is_worktree| ProjectFolder {
        folder: folder.to_path_buf(),
        project: project.clone(),
        is_worktree,
        is_on_this_machine: workspace
            .project(project)
            .is_none_or(|it| it.host.is_none()),
    };
    let worktrees = workspace
        .worktrees
        .iter()
        .map(|worktree| folder_of(worktree.folder(), &worktree.project_id, true));
    let projects = workspace
        .projects
        .iter()
        .map(|project| folder_of(project.folder(), project.id(), false));
    worktrees.chain(projects).collect()
}

/// The project whose folder most closely holds `directory`, a worktree's before its own. Links
/// are followed: a shell's directory is the real one of a folder saved through a link. Blocking.
fn project_holding(folders: &[ProjectFolder], directory: &Path) -> Option<ProjectId> {
    let real_directory = comparable_path(directory);
    let depth_holding = |held: &ProjectFolder| {
        let (folder, inside) = match held.is_on_this_machine {
            true => (comparable_path(&held.folder), real_directory.as_path()),
            false => (held.folder.clone(), directory),
        };
        inside
            .starts_with(&folder)
            .then(|| folder.components().count())
    };
    folders
        .iter()
        .filter_map(|held| Some(((held.is_worktree, depth_holding(held)?), held)))
        .max_by_key(|(closeness, _)| *closeness)
        .map(|(_, held)| held.project.clone())
}

/// The first tab's agent, the project's own where a task comes alone.
fn first_tab(
    order: &NewWorktreeOrder,
    project: &ProjectId,
    cx: &App,
) -> Result<FirstTab, ControlRefusal> {
    let preferred = saved_workspace(cx)
        .and_then(|workspace| workspace.effective_agent_id(workspace.project(project)?))
        .map(str::to_owned);
    let host = host_of_project(project, cx).ok_or(ControlRefusal::WorktreeNotCreated {})?;
    let agent = agent_launch::agent_to_start(
        order.agent_id.as_deref(),
        order.task.as_deref(),
        preferred.as_deref(),
        agent_launch::known_agents(host.remote_name(), cx),
    )?;
    Ok(match agent {
        Some(id) => FirstTab::Agent {
            id,
            task: order.task.clone(),
        },
        None => FirstTab::BySettings,
    })
}

/// Refused over an alert though the worktree is made. One
/// made with no port is a success, which the window says; worktrees/ports.md.
fn creation_reply(created: Result<CreatedWorktree, CreationFailure>, cx: &mut App) -> ControlReply {
    let id = match created {
        Ok(CreatedWorktree {
            id,
            alert: None,
            missing_port,
        }) => {
            if let Some(words) = missing_port {
                alert_in_main_window(&words, cx);
            }
            id
        }
        Ok(CreatedWorktree {
            alert: Some(words), ..
        }) => return ControlReply::refused(words.into()),
        Err(failure) => return ControlReply::refused(creation_refusal(failure)),
    };
    let branch_or_commit = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(&id))
        .map(Worktree::name);
    json_reply(&json!({
        "branch": branch_or_commit,
        "id": control_id::worktree(&id),
    }))
}

fn creation_refusal(failure: CreationFailure) -> ControlRefusal {
    match failure {
        CreationFailure::InvalidBranchName(name) => ControlRefusal::InvalidBranchName { name },
        CreationFailure::HostAway(words) | CreationFailure::Refused(words) => words.into(),
        CreationFailure::NoProject | CreationFailure::Busy | CreationFailure::Stopped => {
            ControlRefusal::WorktreeNotCreated {}
        }
    }
}

/// Replied once it is gone and its hooks have run, or refused.
pub(super) fn remove_worktree(order: WorktreeRemovalOrder, pending: PendingAnswer, cx: &mut App) {
    cx.spawn(async move |cx| {
        let reply = match remove_unless_refused(&order, cx).await {
            Ok(notices) => match notices.into_iter().next() {
                None => ControlReply::done(),
                Some(notice) => ControlReply::refused(notice.words.into()),
            },
            Err(refusal) => ControlReply::refused(refusal),
        };
        pending.answer(reply);
    })
    .detach();
}

async fn remove_unless_refused(
    order: &WorktreeRemovalOrder,
    cx: &mut AsyncApp,
) -> Result<Vec<RemovalNotice>, ControlRefusal> {
    let worktree = cx.update(|cx| removable_worktree(order, cx))?;
    let count = match worktree.is_detached() && !order.force {
        true => commits_on_no_branch(worktree.id(), cx).await,
        false => Some(0),
    };
    // Again, as it may have gone, be at work or be updating since git began to count.
    let removal = cx.update(|cx| {
        let worktree = removable_worktree(order, cx)?;
        Ok::<_, ControlRefusal>(removal_order(order, &worktree, cx))
    })?;
    if count != Some(0) {
        return Err(ControlRefusal::CommitsOnNoBranch {
            id: order.worktree.clone(),
            count: count.and_then(|count| i64::try_from(count).ok()),
        });
    }
    let removing = cx.update(|cx| worktrees::remove_worktree(removal, cx));
    removing
        .await
        .map_err(|failure| removal_refusal(failure, order.worktree.clone()))
}

fn removable_worktree(order: &WorktreeRemovalOrder, cx: &App) -> Result<Worktree, ControlRefusal> {
    let id = &order.worktree;
    let (worktree, host) = saved_workspace(cx)
        .and_then(|workspace| worktrees::worktree_with_control_id(workspace, id))
        .and_then(|worktree| Some((worktree, host_of_project(&worktree.project_id, cx)?)))
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.clone() })?;
    if let Some(refusal) = refusal_to_remove(worktree.id(), order.force, cx) {
        return Err(refusal);
    }
    client_or_alert(host.remote_name(), cx)?;
    Ok(worktree.clone())
}

/// `None` where git could not count them.
async fn commits_on_no_branch(worktree: &WorktreeId, cx: &mut AsyncApp) -> Option<usize> {
    let client = cx.update(|cx| Hosts::of_worktree(worktree, cx))?;
    let facts = client.removal_facts(worktree.to_path_buf(), true).await;
    facts.ok()?.commits_on_no_branch
}

fn removal_order(order: &WorktreeRemovalOrder, worktree: &Worktree, cx: &App) -> RemovalOrder {
    let deletes_branch = order.deletes_branch && !worktrees::is_on_trunk(worktree, cx);
    let deletion = match order.forces_branch_deletion {
        true => BranchDeletion::Forced,
        false => BranchDeletion::Merged,
    };
    RemovalOrder {
        worktree: worktree.id().clone(),
        branch: worktree.branch.clone(),
        deletes_branch: deletes_branch.then_some(deletion),
        moves_to_trash: saved_workspace(cx).is_some_and(|it| it.trashes_removed_worktrees),
    }
}

/// An agent is named last: `--force` goes past it alone.
fn refusal_to_remove(worktree: &WorktreeId, force: bool, cx: &App) -> Option<ControlRefusal> {
    let workspace = saved_workspace(cx)?;
    if let Some(failure) = worktrees::refusal_to_begin_removal(workspace.worktree(worktree)?, cx) {
        let id = control_id::worktree(worktree);
        return Some(removal_refusal(failure, id));
    }
    let sessions: Vec<_> = workspace.sessions_in(worktree).map(|it| it.id).collect();
    let is_refused = !force && agent_launch::is_agent_working_in(&sessions, cx);
    is_refused.then_some(ControlRefusal::AgentWorking {})
}

fn removal_refusal(failure: RemovalFailure, id: WorktreeControlId) -> ControlRefusal {
    match failure {
        RemovalFailure::NoWorktree => ControlRefusal::NoWorktree { id },
        RemovalFailure::NotRemovable => ControlRefusal::WorktreeNotRemovable { id },
        RemovalFailure::NotReady => ControlRefusal::WorktreeNotReady { id },
        RemovalFailure::UpdateUnderWay => ControlRefusal::UpdateUnderWay { id },
        RemovalFailure::Vetoed(message) => ControlRefusal::RemovalVetoed { id, message },
        RemovalFailure::Stopped => ControlRefusal::WorktreeNotRemoved { id },
        RemovalFailure::Refused(words) => words.into(),
    }
}

/// Replied once git is done. Ctrl-C on the helper stops it before git writes.
pub(super) fn update_worktree(
    order: WorktreeUpdateOrder,
    is_withdrawn: impl Fn() -> bool + 'static,
    pending: PendingAnswer,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let updated = worktrees::update_on_request(&order, &is_withdrawn, cx).await;
        let reply = updated.map(|ended| json_reply(&update_receipt(&ended)));
        pending.answer(reply.into());
    })
    .detach();
}

/// `pane` only where one was opened on the conflicts.
fn update_receipt(ended: &EndedUpdate) -> Value {
    let (word, conflicts) = match &ended.outcome {
        BaseUpdateOutcome::Updated => ("updated", &[][..]),
        BaseUpdateOutcome::Stopped { conflicted_paths } => {
            ("conflicts", conflicted_paths.as_slice())
        }
    };
    let mut receipt = json!({"conflicts": conflicts, "outcome": word});
    if let Some(pane) = ended.opened_pane() {
        receipt["pane"] = pane.to_string().into();
    }
    receipt
}

pub(super) fn rename_worktree(
    id: &WorktreeControlId,
    name: Option<&str>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let worktree = known_worktree(id, cx)?;
    close_name_field_of(&worktree, cx);
    change(cx, |store| store.set_custom_name(&worktree, name));
    Ok(())
}

/// Answered once it starts; the name lands when the agent answers.
pub(super) fn auto_rename_worktree(
    id: &WorktreeControlId,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let worktree = known_worktree(id, cx)?;
    worktrees::auto_rename(&worktree, cx).map_err(|refusal| match refusal {
        AutoRenameRefusal::Unavailable => {
            ControlRefusal::AutoRenameUnavailable { id: id.to_owned() }
        }
        AutoRenameRefusal::HostAway(words) => words.into(),
    })
}

/// As a click on its row, which turns to a stage's pane too.
pub(super) fn select_worktree(id: &WorktreeControlId, cx: &mut App) -> Result<(), ControlRefusal> {
    let worktree = known_worktree(id, cx)?;
    refuse_missing_folder(&worktree, cx)?;
    let select = |cx: &mut App| {
        worktrees::select_in_view(&worktree, cx);
        worktrees::owe_first_tab(&worktree, cx);
    };
    unless_alerted(select, cx)
}

pub(super) fn set_worktree_hidden(
    id: &WorktreeControlId,
    is_hidden: bool,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let worktree = known_worktree(id, cx)?;
    let is_hideable = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(&worktree))
        .is_some_and(|worktree| worktree.is_hideable());
    if !is_hideable {
        return Err(ControlRefusal::WorktreeNotHideable { id: id.to_owned() });
    }
    let is_done_by_window = workspace_window(cx).is_some_and(|window| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.set_worktree_hidden(&worktree, is_hidden, cx)
            })
            .is_ok()
    });
    if !is_done_by_window {
        change(cx, |store| store.set_hidden(&worktree, is_hidden));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Waker};

    use gpui::VisualTestContext;
    use multishell_core::shared::id::PaneId;
    use multishell_daemon::SessionSummary;

    use super::*;
    use crate::alert_words::{git_not_found, no_port_block};
    use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
    use crate::scratch_project::{
        Scratch, cut_link, git, host_not_connected, scratch, scratch_on_a_host,
    };
    use crate::window_requests::tests::{FEATURE, REPOSITORY, a_pane_in_each_worktree};
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::worktrees::ConflictTab;

    #[test]
    fn a_selected_worktree_whose_first_tab_lacks_its_agent_is_refused_with_the_alerts_words_once() {
        let (_folder, mut store) = store_with_one_project();
        store.set_opens_terminal_on_select(true);
        store.set_auto_starts_agent(true);
        store.set_preferred_agent(Some("claude"));
        let (cx, _window) = window_over(store);
        cx.run_until_parked();
        cx.update(agent_launch::hear_that_no_agent_is_installed);
        let id = control_id::worktree("/repos/demo");

        let first = cx.update(|cx| select_worktree(&id, cx));
        cx.run_until_parked();
        let second = cx.update(|cx| select_worktree(&id, cx));
        cx.run_until_parked();

        assert!(
            matches!(&first, Err(ControlRefusal::Alert { title, .. })
                if title == "Claude Code is not installed"),
            "{first:?}"
        );
        assert_eq!(second, Ok(()));
        assert!(!cx.has_pending_prompt());
        let opened = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
        assert_eq!(opened, 1);
    }

    #[test]
    fn a_worktree_with_a_stage_is_turned_to_and_shows_it() {
        let opened = a_pane_in_each_worktree();
        let feature = &WorktreeId::new(FEATURE);
        opened.cx.update(|cx| {
            worktrees::begin_creation_for_test(feature, &ProjectId::new(REPOSITORY), cx);
        });

        let reply = opened
            .cx
            .update(|cx| select_worktree(&control_id::worktree(FEATURE), cx));
        opened.cx.run_until_parked();

        assert_eq!(reply, Ok(()));
        opened.cx.update(|cx| {
            let selected = saved_workspace(cx).unwrap().selected_worktree_id.clone();
            assert_eq!(selected.as_ref(), Some(feature));
            assert!(worktrees::stage_of(feature, cx).is_some());
        });
    }

    #[test]
    fn a_create_from_a_tag_is_answered_with_its_short_commit_as_the_branch() {
        let mut scratch = scratch();
        let project = scratch.repository.clone();
        git(&project, &["tag", "v1"]);
        let short_commit = git(&project, &["rev-parse", "HEAD"])[..7].to_owned();
        let order = NewWorktree {
            branch: BranchChoice::Existing("v1".to_owned()),
            ..scratch.order("v1")
        };
        let creating = scratch
            .cx
            .update(|cx| worktrees::create_worktree(order, |_, _| {}, std::future::pending(), cx));
        let created = scratch.finish(creating);

        let reply = scratch.cx.update(|cx| creation_reply(created, cx));

        let reply: Value = serde_json::from_str(&reply.output.unwrap()).unwrap();
        assert_eq!(reply["branch"], short_commit.as_str());
    }

    #[test]
    fn a_rename_from_the_command_line_closes_its_own_rows_name_field_and_not_anothers() {
        for (edited, names) in [
            (FEATURE, vec![(FEATURE, "API rework")]),
            (
                REPOSITORY,
                vec![(REPOSITORY, "Typed"), (FEATURE, "API rework")],
            ),
        ] {
            let (_folder, store) = store_with_one_project();
            let (cx, window) = window_over(store);
            let mut cx = VisualTestContext::from_window(window.into(), &cx);
            window
                .update(&mut cx, |workspace, window, cx| {
                    window.activate_window();
                    workspace.sidebar().clone().update(cx, |sidebar, cx| {
                        sidebar.rename_for_test(&WorktreeId::new(edited), window, cx);
                    });
                })
                .unwrap();
            cx.run_until_parked();
            cx.simulate_input("Typed");
            let id = control_id::worktree(FEATURE);

            let renamed = cx
                .cx
                .update(|cx| rename_worktree(&id, Some("API rework"), cx));
            cx.run_until_parked();
            cx.update(|window, cx| window.blur(cx));
            cx.run_until_parked();

            assert_eq!(renamed, Ok(()));
            let saved = cx.update(|_, cx| {
                let workspace = saved_workspace(cx).unwrap();
                let names = workspace.custom_worktree_names.iter();
                let mut names: Vec<_> = names.map(|(id, it)| (id.clone(), it.clone())).collect();
                names.sort();
                names
            });
            let expected: Vec<_> = names
                .iter()
                .map(|(id, name)| (WorktreeId::new(id), (*name).to_owned()))
                .collect();
            assert_eq!(saved, expected, "{edited}");
        }
    }

    #[test]
    fn a_create_is_answered_with_what_it_alerted_though_the_worktree_is_made() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);
        let words = git_not_found(None);
        let created = |alert| {
            let created = CreatedWorktree {
                id: WorktreeId::new("/repos/feature"),
                alert,
                missing_port: None,
            };
            cx.update(|cx| creation_reply(Ok(created), cx))
        };

        assert_eq!(created(None).refusal, None);
        assert_eq!(created(Some(words.clone())).refusal, Some(words.into()));
    }

    #[test]
    fn a_create_with_no_port_block_left_is_answered_as_made_and_the_window_says_it() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);
        let words = no_port_block("feature");
        let created = CreatedWorktree {
            id: WorktreeId::new("/repos/feature"),
            alert: None,
            missing_port: Some(words.clone()),
        };

        let reply = cx.update(|cx| creation_reply(Ok(created), cx));
        cx.run_until_parked();

        assert_eq!(reply.refusal, None);
        assert_eq!(cx.pending_prompt(), Some((words.title, words.message)));
    }

    #[test]
    fn a_removal_that_cannot_start_says_so_before_naming_the_agent_force_would_go_past() {
        let mut opened = a_pane_in_each_worktree();
        let working = SessionSummary {
            agent: Some("claude".to_owned()),
            is_agent_working: true,
            ..SessionSummary::default()
        };
        for pane in [opened.in_view, opened.out_of_view] {
            opened.start_a_shell_in(pane, &working);
        }
        let feature = &WorktreeId::new(FEATURE);
        let id = control_id::worktree(FEATURE);

        opened.cx.update(|cx| {
            let refusal = |force, cx: &App| refusal_to_remove(feature, force, cx);
            assert_eq!(refusal(false, cx), Some(ControlRefusal::AgentWorking {}));
            assert_eq!(refusal(true, cx), None);

            let mut worktrees = saved_workspace(cx).unwrap().worktrees.clone();
            worktrees[0].is_primary = true;
            assert_eq!(worktrees[0].folder(), Path::new(REPOSITORY));
            change(cx, |store| {
                store.replace_worktrees(worktrees, &ProjectId::new(REPOSITORY), &Default::default())
            });
            assert_eq!(
                refusal_to_remove(&WorktreeId::new(REPOSITORY), false, cx),
                Some(ControlRefusal::WorktreeNotRemovable {
                    id: control_id::worktree(REPOSITORY)
                })
            );
            let step = worktrees::BaseUpdateStep::Fetching;
            worktrees::set_base_update_step_for_test(feature, Some(step), cx);
            assert_eq!(
                refusal(false, cx),
                Some(ControlRefusal::UpdateUnderWay { id: id.clone() })
            );
            worktrees::set_base_update_step_for_test(feature, None, cx);
            let project = ProjectId::new(REPOSITORY);
            worktrees::begin_creation_for_test(feature, &project, cx);
            assert_eq!(
                refusal(false, cx),
                Some(ControlRefusal::WorktreeNotReady { id })
            );
        });
    }

    #[test]
    fn a_detached_worktree_gone_while_its_commits_are_counted_is_refused_as_no_worktree() {
        let mut scratch = scratch();
        let made = scratch.create("feat");
        git(&made, &["checkout", "-q", "--detach"]);
        let project = ProjectId::new(&scratch.repository);
        let list_again = |scratch: &mut Scratch| {
            let project = project.clone();
            let listing = scratch
                .cx
                .update(|cx| worktrees::refresh_project(project, cx));
            scratch.finish(listing);
        };
        list_again(&mut scratch);
        git(&made, &["commit", "-q", "--allow-empty", "-m", "nowhere"]);
        let id = control_id::worktree(&made);
        let order = WorktreeRemovalOrder {
            worktree: id.clone(),
            deletes_branch: false,
            forces_branch_deletion: false,
            force: false,
        };
        let mut async_cx = scratch.cx.to_async();
        let mut removing =
            Box::pin(async move { remove_unless_refused(&order, &mut async_cx).await });
        let is_counting = removing
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending();
        assert!(is_counting);

        let folder = made.to_str().unwrap();
        git(&project, &["worktree", "remove", "--force", folder]);
        list_again(&mut scratch);
        let removing = scratch
            .cx
            .update(|cx| cx.spawn(async move |_| removing.await));

        let refusal = scratch.finish(removing).unwrap_err();
        assert_eq!(refusal, ControlRefusal::NoWorktree { id });
    }

    #[test]
    fn a_create_a_removal_and_an_auto_rename_are_refused_as_their_host_is_away() {
        let (mut scratch, daemon) = scratch_on_a_host();
        let on_branch = scratch.create("feat");
        let detached = scratch.create("pinned");
        git(&detached, &["checkout", "-q", "--detach"]);
        let project = ProjectId::new(&scratch.repository);
        let listing = scratch.cx.update(|cx| {
            change(cx, |store| store.set_preferred_agent(Some("claude")));
            worktrees::refresh_project(project.clone(), cx)
        });
        scratch.finish(listing);
        let order = scratch.order("other");
        let away = ControlRefusal::from(host_not_connected());
        scratch.cx.update(|cx| cut_link(&daemon, cx));

        for (worktree, force) in [(&on_branch, false), (&detached, false), (&detached, true)] {
            let order = WorktreeRemovalOrder {
                worktree: control_id::worktree(worktree),
                deletes_branch: false,
                forces_branch_deletion: false,
                force,
            };
            let removing = scratch.cx.update(|cx| {
                cx.spawn(async move |cx| remove_unless_refused(&order, cx).await.map(drop))
            });
            let refused = scratch.finish(removing);
            assert_eq!(refused, Err(away.clone()), "{worktree:?} {force}");
        }

        let creating = scratch
            .cx
            .update(|cx| worktrees::create_worktree(order, |_, _| {}, std::future::pending(), cx));
        let created = scratch.finish(creating);
        let reply = scratch.cx.update(|cx| creation_reply(created, cx));
        assert_eq!(reply.refusal, Some(away.clone()));

        let renamed = scratch.cx.update(|cx| {
            let base = default_branch_for_test("origin/main");
            hear_default_branch_for_test(project, Some(base), cx);
            let id = control_id::worktree(&on_branch);
            auto_rename_worktree(&id, cx)
        });
        assert_eq!(renamed, Err(away));
    }

    #[test]
    fn show_prints_the_worktrees_stop_and_once_an_update_is_under_way_its_step() {
        use multishell_git::{UpdateMethod, WorktreeStatus};

        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);
        let feature = &WorktreeId::new("/repos/feature");
        let id = control_id::worktree("/repos/feature");
        let stopped = WorktreeStatus {
            unfinished_update: Some(UpdateMethod::Merge),
            conflicted: 1,
            ..WorktreeStatus::default()
        };

        cx.update(|cx| {
            crate::git_state::hear_status_for_test(feature.clone(), stopped, cx);
            let shown = |cx: &App| -> Value {
                let reply = description(&id, true, cx).unwrap();
                serde_json::from_str(&reply.output.unwrap()).unwrap()
            };
            assert_eq!(
                shown(cx)["status"]["unfinishedUpdate"],
                json!({"conflicts": 1, "method": "merge"})
            );

            let step = worktrees::BaseUpdateStep::Fetching;
            worktrees::set_base_update_step_for_test(feature, Some(step), cx);
            assert_eq!(shown(cx)["baseUpdateStep"], "fetching");
        });
    }

    #[test]
    fn an_updates_receipt_says_how_it_ended_its_conflicts_and_the_pane_opened_on_them() {
        let stopped = |conflict_tab| EndedUpdate {
            outcome: BaseUpdateOutcome::Stopped {
                conflicted_paths: vec!["a.txt".to_owned()],
            },
            conflict_tab,
        };
        let updated = EndedUpdate {
            outcome: BaseUpdateOutcome::Updated,
            conflict_tab: ConflictTab::NotWanted,
        };
        let pane = PaneId::new();

        assert_eq!(
            update_receipt(&stopped(ConflictTab::NotWanted)),
            json!({"conflicts": ["a.txt"], "outcome": "conflicts"})
        );
        assert_eq!(
            update_receipt(&stopped(ConflictTab::Opened(pane))),
            json!({
                "conflicts": ["a.txt"],
                "outcome": "conflicts",
                "pane": pane.to_string(),
            })
        );
        assert_eq!(
            update_receipt(&updated),
            json!({"conflicts": [], "outcome": "updated"})
        );
    }

    #[test]
    fn a_folder_inside_a_linked_worktree_names_that_worktrees_project() {
        let mut workspace = SavedWorkspace::default();
        workspace
            .projects
            .push(multishell_core::model::project::Project::new(Path::new(
                "/code/widgets",
            )));
        workspace
            .worktrees
            .push(multishell_core::model::worktree::Worktree::new(
                Path::new("/code/widgets-worktrees/feat"),
                ProjectId::new("/code/widgets"),
                "a".to_owned(),
            ));

        assert_eq!(
            project_holding(
                &project_folders(&workspace),
                Path::new("/code/widgets-worktrees/feat/src")
            ),
            Some(ProjectId::new("/code/widgets"))
        );
        assert_eq!(
            project_holding(&project_folders(&workspace), Path::new("/code/widgets/src")),
            Some(ProjectId::new("/code/widgets"))
        );
        assert_eq!(
            project_holding(&project_folders(&workspace), Path::new("/elsewhere")),
            None
        );
    }

    #[test]
    fn the_inner_of_two_projects_holds_a_folder_named_through_a_long_link_to_the_outer() {
        let scratch = multishell_test_support::scratch::scratch_dir("nested-projects");
        let real = scratch.path().join("real");
        let link = scratch.path().join("a/longer/way/to/link");
        std::fs::create_dir_all(real.join("inner/src")).unwrap();
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let inner = real.join("inner");
        let workspace = SavedWorkspace {
            projects: [&inner, &link]
                .map(|it| multishell_core::model::project::Project::new(it))
                .into(),
            ..SavedWorkspace::default()
        };

        let held_by = project_holding(&project_folders(&workspace), &link.join("inner/src"));

        assert_eq!(held_by, Some(ProjectId::new(&inner)));
    }

    #[test]
    fn a_folder_is_held_by_a_project_or_worktree_saved_through_a_link_to_it() {
        let scratch = multishell_test_support::scratch::scratch_dir("held-through-a-link");
        let real = scratch.path().join("real");
        let link = scratch.path().join("link");
        std::fs::create_dir_all(real.join("widgets/src")).unwrap();
        std::fs::create_dir_all(real.join("feat/src")).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let project = link.join("widgets");
        let mut workspace = SavedWorkspace::default();
        workspace
            .projects
            .push(multishell_core::model::project::Project::new(&project));
        workspace
            .worktrees
            .push(multishell_core::model::worktree::Worktree::new(
                &link.join("feat"),
                ProjectId::new(&project),
                "a".to_owned(),
            ));

        for inside in ["widgets", "widgets/src", "feat/src"] {
            let held_by = project_holding(&project_folders(&workspace), &real.join(inside));
            assert_eq!(
                held_by.as_ref(),
                Some(&ProjectId::new(&project)),
                "{inside}"
            );
        }
        assert_eq!(project_holding(&project_folders(&workspace), &real), None);
    }
}
