//! The helper's pane and tab requests: opening, splitting, selecting, closing, moving
//! and resizing, as `panes` and `tabs` ask. See docs/develop/helper.md.

use gpui::App;
use multishell_core::model::tabs::{TabId, TabRef, TerminalTab};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::TabPlacement;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, NewTabOrder, SplitPaneOrder, WorktreeControlId,
};
use serde_json::json;
use uuid::Uuid;

use super::shell_start::OpenedPane;
use super::tab_descriptions::show_tab;
use super::worktree_requests::ready_worktree;
use super::{not_ready, unless_alerted};
use crate::agent_launch;
use crate::shared_settings::turned_to_selected_worktree;
use crate::tabs::{
    MINIMUM_PANE_LENGTH, PanePlace, SPLIT_DIVIDER_THICKNESS, ShareRefusal, drawn_length,
    share_refusal, split_room,
};
use crate::workspace::{Shown, uncovered_selected_worktree, workspace_window};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees;

/// The agent a new tab or pane starts: a command wins over an agent; an agent
/// named or a task alone starts one.
fn requested_agent(
    has_command: bool,
    agent_id: Option<&str>,
    task: Option<&str>,
    worktree: &WorktreeId,
    cx: &App,
) -> Result<Option<String>, ControlRefusal> {
    if has_command {
        return Ok(None);
    }
    agent_launch::agent_to_start(
        agent_id,
        task,
        agent_launch::preferred_agent(worktree, cx).as_deref(),
        agent_launch::agents_of_worktree(worktree, cx),
    )
}

/// In its worktree's tabs, which need not be the ones shown.
pub(super) fn new_tab(order: &NewTabOrder, cx: &mut App) -> Result<OpenedPane, ControlRefusal> {
    let worktree = ready_worktree(&order.worktree, cx)?;
    let agent = requested_agent(
        order.command.is_some(),
        order.agent_id.as_deref(),
        order.task.as_deref(),
        &worktree,
        cx,
    )?;
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let command = order.command.clone();
    let task = order.task.clone();
    let open = |cx: &mut App| {
        handle.update(cx, |workspace, _, cx| {
            workspace.tab_area_of(&worktree, cx)?;
            match &agent {
                Some(agent) => {
                    agent_launch::open_agent_tab(&worktree, None, agent, task.as_deref(), cx)
                }
                None => change(cx, |store| store.open_tab(&worktree, None, command)).flatten(),
            }
        })
    };
    match unless_alerted(open, cx)? {
        Ok(Some(tab)) => Ok(OpenedPane {
            pane: tab.focused_session_id,
            printed: json!({
                "pane": tab.focused_session_id.to_string(),
                "tab": tab.id.to_string(),
            }),
        }),
        Ok(None) => Err(ControlRefusal::NoWorktree {
            id: order.worktree.clone(),
        }),
        Err(_) => Err(ControlRefusal::NoWindow {}),
    }
}

fn refused_unless_in_view(shown: Shown, gone: ControlRefusal) -> Result<(), ControlRefusal> {
    match shown {
        Shown::InView => Ok(()),
        Shown::Gone => Err(gone),
        Shown::FolderRefused(words) => Err(words.into()),
    }
}

pub(super) fn select_tab(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let select =
        |cx: &mut App| match handle.update(cx, |it, _, cx| it.show_tab(TabId::from_uuid(id), cx)) {
            Ok(shown) => refused_unless_in_view(shown, ControlRefusal::NoTab { id }),
            Err(_) => Err(ControlRefusal::NoWindow {}),
        };
    unless_alerted(select, cx)?
}

/// A terminal tab, which has panes and a title of its own to set.
pub(super) fn reach_terminal_tab(id: Uuid, cx: &App) -> Result<&TerminalTab, ControlRefusal> {
    saved_workspace(cx)
        .ok_or(ControlRefusal::NoTab { id })
        .and_then(|workspace| terminal_tab(id, workspace))
}

fn terminal_tab(id: Uuid, workspace: &SavedWorkspace) -> Result<&TerminalTab, ControlRefusal> {
    match workspace.tab_ref(TabId::from_uuid(id)) {
        Some(TabRef::Terminal(tab)) => Ok(tab),
        Some(TabRef::File(_)) => Err(ControlRefusal::TabShowsAFile { id }),
        Some(TabRef::AllChanges(_)) => Err(ControlRefusal::TabShowsAllChanges { id }),
        None => Err(ControlRefusal::NoTab { id }),
    }
}

/// The pane the helper was called from, `None` where this app holds no such
/// pane, as a debug helper run in a release app's tab.
fn calling_pane(order: &SplitPaneOrder, workspace: &SavedWorkspace) -> Option<PaneId> {
    let pane = PaneId::from_uuid(order.pane_id?);
    workspace.tab_owning(pane).is_some().then_some(pane)
}

/// The tab to split: the calling pane's, the one named, else the one shown in
/// the worktree in view.
fn tab_to_split(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
    in_view: Option<&WorktreeId>,
) -> Result<TerminalTab, ControlRefusal> {
    if let Some(tab) = calling_pane(order, workspace).and_then(|it| workspace.tab_owning(it)) {
        return Ok(tab.clone());
    }
    if let Some(tab) = order.tab_id {
        return terminal_tab(tab, workspace).cloned();
    }
    let shown = in_view
        .and_then(|worktree| workspace.focused_group(worktree))
        .and_then(|group| workspace.shown_tab_ref(group))
        .ok_or(ControlRefusal::NothingInView {})?;
    terminal_tab(shown.id().uuid(), workspace).cloned()
}

/// The tab a split order may split. A missing one is refused before one mid-stage is.
fn splittable_tab(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
    in_view: Option<&WorktreeId>,
    is_staged: impl Fn(&WorktreeId) -> bool,
) -> Result<TerminalTab, ControlRefusal> {
    let tab = tab_to_split(order, workspace, in_view)?;
    if is_staged(&tab.worktree_id) {
        return Err(not_ready(&tab.worktree_id));
    }
    Ok(tab)
}

/// The new pane takes the focus only in the tab in view, so a user coming
/// back to another keeps theirs.
pub(super) fn split_pane(
    order: &SplitPaneOrder,
    cx: &mut App,
) -> Result<OpenedPane, ControlRefusal> {
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let in_view = uncovered_selected_worktree(cx);
    let is_staged = |id: &WorktreeId| worktrees::stage_of(id, cx).is_some();
    let tab = splittable_tab(order, workspace, in_view, is_staged)?;
    if let Some(words) = worktrees::folder_refusal(&tab.worktree_id, cx) {
        return Err(words.into());
    }
    let agent = requested_agent(
        order.command.is_some(),
        order.agent_id.as_deref(),
        order.task.as_deref(),
        &tab.worktree_id,
        cx,
    )?;
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let is_in_view = uncovered_selected_worktree(cx) == Some(&tab.worktree_id)
        && workspace.active_tab(&tab.worktree_id).map(|it| it.id) == Some(tab.id);
    let target = calling_pane(order, workspace).unwrap_or(tab.focused_session_id);
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let command = order.command.clone();
    let task = order.task.clone();
    let axis = order.axis;
    let split = |cx: &mut App| {
        handle.update(cx, |workspace, _, cx| {
            workspace.tab_area_of(&tab.worktree_id, cx);
            match &agent {
                Some(agent) => {
                    let task = task.as_deref();
                    agent_launch::split_agent_pane(target, axis, agent, task, is_in_view, cx)
                }
                None => change(cx, |store| {
                    store.split_pane(target, axis, command, is_in_view)
                })
                .flatten(),
            }
        })
    };
    match unless_alerted(split, cx)? {
        Ok(Some(pane)) => Ok(OpenedPane {
            pane,
            printed: json!({ "pane": pane.to_string() }),
        }),
        Ok(None) => Err(ControlRefusal::NoTab { id: tab.id.uuid() }),
        Err(_) => Err(ControlRefusal::NoWindow {}),
    }
}

pub(super) fn select_pane(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let select = |cx: &mut App| match handle
        .update(cx, |it, _, cx| it.show_pane(PaneId::from_uuid(id), cx))
    {
        Ok(shown) => refused_unless_in_view(shown, ControlRefusal::NoPane { id }),
        Err(_) => Err(ControlRefusal::NoWindow {}),
    };
    unless_alerted(select, cx)?
}

/// Refused over a working agent unless `force`, as quitting is.
pub(super) fn close_pane(id: Uuid, force: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    let session = PaneId::from_uuid(id);
    if saved_workspace(cx)
        .and_then(|it| it.tab_owning(session))
        .is_none()
    {
        return Err(ControlRefusal::NoPane { id });
    }
    if !force && agent_launch::is_agent_working_in(&[session], cx) {
        return Err(ControlRefusal::AgentWorking {});
    }
    change(cx, |store| store.close_session(session));
    Ok(())
}

pub(super) fn close_tab(id: Uuid, force: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let Some(found) = saved_workspace(cx).and_then(|it| it.tab_ref(tab)) else {
        return Err(ControlRefusal::NoTab { id });
    };
    let sessions = match found {
        TabRef::Terminal(terminal) => terminal.session_ids(),
        TabRef::AllChanges(_) | TabRef::File(_) => Vec::new(),
    };
    if !force && agent_launch::is_agent_working_in(&sessions, cx) {
        return Err(ControlRefusal::AgentWorking {});
    }
    change(cx, |store| store.close_tab(tab));
    Ok(())
}

pub(super) fn move_tab(
    id: Uuid,
    placement: TabPlacement,
    anchor: Uuid,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    change(cx, |store| moved_beside(store, id, placement, anchor))
        .ok_or(ControlRefusal::NoWindow {})?
}

fn moved_beside(
    store: &mut WorkspaceStore,
    id: Uuid,
    placement: TabPlacement,
    anchor: Uuid,
) -> Result<(), ControlRefusal> {
    let (tab, other) = (TabId::from_uuid(id), TabId::from_uuid(anchor));
    let workspace = store.workspace();
    let moving = workspace.tab_ref(tab).ok_or(ControlRefusal::NoTab { id })?;
    let beside = workspace
        .tab_ref(other)
        .ok_or(ControlRefusal::NoTab { id: anchor })?;
    if moving.worktree_id() != beside.worktree_id() {
        return Err(ControlRefusal::TabInAnotherWorktree { id: anchor });
    }
    // A move that changes nothing, beside itself say, is done.
    store.move_tab(tab, placement, other);
    Ok(())
}

pub(super) fn move_tab_to_new_group(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let Some(group) = workspace.tab_ref(tab).map(|it| it.group_id()) else {
        return Err(ControlRefusal::NoTab { id });
    };
    if workspace.tabs_in_group(group).len() < 2 {
        return Err(ControlRefusal::OnlyTabInGroup { id });
    }
    let made = change(cx, |store| {
        store.move_tab_to_new_group(tab, TabPlacement::After, group)
    });
    match made.flatten() {
        Some(_) => Ok(()),
        None => Err(ControlRefusal::TabNotMoved { id }),
    }
}

pub(super) fn move_tab_to_worktree(
    id: Uuid,
    worktree: &WorktreeControlId,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let from = terminal_tab(id, workspace)?.worktree_id.clone();
    let Some(to) =
        worktrees::worktree_with_control_id(workspace, worktree).map(|it| it.id().clone())
    else {
        return Err(ControlRefusal::NoWorktree {
            id: worktree.to_owned(),
        });
    };
    if from == to {
        return Err(ControlRefusal::TabAlreadyThere { id });
    }
    for busy in [&from, &to] {
        if worktrees::stage_of(busy, cx).is_some() {
            return Err(not_ready(busy));
        }
    }
    if let Some(words) = worktrees::folder_refusal(&to, cx) {
        return Err(words.into());
    }
    let move_tab = |cx: &mut App| match change(cx, |store| store.move_tab_to_worktree(tab, &to)) {
        Some(true) => {
            turned_to_selected_worktree(cx);
            Ok(())
        }
        _ => Err(ControlRefusal::TabNotMoved { id }),
    };
    unless_alerted(move_tab, cx)?
}

fn refusal_of_shares(refusal: ShareRefusal, shares: &[f64]) -> ControlRefusal {
    match refusal {
        ShareRefusal::WrongCount { expected } => ControlRefusal::WrongShareCount { expected },
        ShareRefusal::Unusable => ControlRefusal::InvalidValue {
            key: "SHARE".to_owned(),
            value: shares
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(" "),
        },
        ShareRefusal::BelowMinimum => ControlRefusal::ShareBelowMinimum {
            points: MINIMUM_PANE_LENGTH,
        },
    }
}

/// The width the groups share, from the area as last laid out.
fn group_room(worktree: &WorktreeId, count: usize, cx: &App) -> Option<f64> {
    let handle = workspace_window(cx)?;
    let workspace = handle.read(cx).ok()?;
    let (_, area) = workspace.tab_areas().find(|(id, _)| *id == worktree)?;
    let width = f64::from(area.read(cx).width());
    (width > 0.0).then(|| split_room(width, count, f64::from(SPLIT_DIVIDER_THICKNESS)))
}

pub(super) fn resize_groups(
    worktree: &WorktreeControlId,
    shares: &[f64],
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let Some(id) =
        worktrees::worktree_with_control_id(workspace, worktree).map(|it| it.id().clone())
    else {
        return Err(ControlRefusal::NoWorktree {
            id: worktree.to_owned(),
        });
    };
    let count = workspace.groups_in(&id).count();
    if count == 0 {
        return Err(ControlRefusal::NoGroups {
            id: worktree.to_owned(),
        });
    }
    if let Some(refusal) = share_refusal(shares, count, group_room(&id, count, cx)) {
        return Err(refusal_of_shares(refusal, shares));
    }
    change(cx, |store| store.set_group_weights(shares, &id));
    Ok(())
}

pub(super) fn resize_split(
    tab: Uuid,
    path: &[usize],
    shares: &[f64],
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    let found = reach_terminal_tab(tab, cx)?.clone();
    let Some((axis, children)) = found.root.split_at(path) else {
        return Err(ControlRefusal::NoSplit {
            id: tab,
            path: path.to_vec(),
        });
    };
    let workspace = workspace_window(cx).and_then(|handle| handle.read(cx).ok());
    let length = workspace.and_then(|workspace| {
        drawn_length(children, axis, |pane| {
            match workspace.place_of_pane(pane, cx) {
                PanePlace::Shown(bounds) => bounds,
                PanePlace::Nowhere | PanePlace::OffScreen => None,
            }
        })
    });
    if let Some(refusal) = share_refusal(shares, children.len(), length) {
        return Err(refusal_of_shares(refusal, shares));
    }
    change(cx, |store| store.set_split_weights(shares, path, found.id));
    show_tab(tab, cx)
}

pub(super) fn rename_tab(
    id: Uuid,
    title: Option<&str>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let found = reach_terminal_tab(id, cx)?;
    let (tab, worktree) = (found.id, found.worktree_id.clone());
    let renamed_in_its_area = workspace_window(cx).and_then(|handle| {
        handle
            .update(cx, |workspace, window, cx| {
                let (_, area) = workspace.tab_areas().find(|(id, _)| **id == worktree)?;
                let area = area.clone();
                area.update(cx, |area, cx| {
                    area.rename_from_outside(tab, title, window, cx);
                });
                Some(())
            })
            .ok()
            .flatten()
    });
    if renamed_in_its_area.is_none() {
        change(cx, |store| store.set_custom_title(tab, title));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::{Project, ProjectId};
    use multishell_core::model::worktree::Worktree;
    use multishell_core::shared::layout::SplitAxis;
    use multishell_core::store::StateFile;
    use std::path::Path;

    use super::*;
    use crate::window_requests::tests::{FEATURE, REPOSITORY, a_pane_in_each_worktree};
    use crate::worktrees::{Stage, begin_stage_for_test};

    fn order(tab_id: Option<Uuid>, agent_id: Option<&str>) -> SplitPaneOrder {
        SplitPaneOrder {
            axis: SplitAxis::Horizontal,
            tab_id,
            pane_id: None,
            agent_id: agent_id.map(str::to_owned),
            task: None,
            command: None,
        }
    }

    fn store_of_one_worktree(folder: &Path) -> (WorkspaceStore, Worktree) {
        let project = Project::new(Path::new("/code/widgets"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let state = StateFile::new(folder.join("state.json"));
        let workspace = SavedWorkspace {
            projects: vec![project],
            worktrees: vec![worktree.clone()],
            ..SavedWorkspace::default()
        };
        state.save(&workspace).unwrap();
        let (store, error) =
            WorkspaceStore::restored_from(StateFile::new(folder.join("state.json")));
        assert!(error.is_none(), "{error:?}");
        (store, worktree)
    }

    #[test]
    fn a_split_of_a_missing_tab_is_refused_for_the_tab_before_its_agent() {
        let missing = Uuid::new_v4();
        let refusal = splittable_tab(
            &order(Some(missing), Some("claude")),
            &SavedWorkspace::default(),
            None,
            |_| false,
        );
        assert_eq!(refusal.err(), Some(ControlRefusal::NoTab { id: missing }));
    }

    #[test]
    fn a_calling_pane_the_app_does_not_hold_splits_the_tab_in_view() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, worktree) = store_of_one_worktree(folder.path());
        let tab = store.open_tab(worktree.id(), None, None).unwrap();
        store.select_worktree(Some(worktree.id()));
        let unknown = SplitPaneOrder {
            pane_id: Some(Uuid::new_v4()),
            ..order(None, None)
        };

        let split = splittable_tab(&unknown, store.workspace(), Some(worktree.id()), |_| false);

        assert_eq!(split.map(|it| it.id), Ok(tab.id));
        assert_eq!(calling_pane(&unknown, store.workspace()), None);
    }

    #[test]
    fn a_tab_moved_beside_itself_is_done_with_nothing_moved() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, worktree) = store_of_one_worktree(folder.path());
        let tab = store.open_tab(worktree.id(), None, None).unwrap();

        let moved = moved_beside(
            &mut store,
            tab.id.uuid(),
            TabPlacement::Before,
            tab.id.uuid(),
        );

        assert_eq!(moved, Ok(()));
    }

    #[test]
    fn a_file_or_all_changes_tab_is_refused_for_what_it_shows_where_a_terminals_is_needed() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, worktree) = store_of_one_worktree(folder.path());
        let terminal = store.open_tab(worktree.id(), None, None).unwrap().id;
        let all_changes = store.open_all_changes_tab(worktree.id()).unwrap().id.uuid();
        let file = store
            .open_file_tab("a.rs", worktree.id())
            .unwrap()
            .id
            .uuid();
        store.select_worktree(Some(worktree.id()));
        let reached = |id| terminal_tab(id, store.workspace()).map(|tab| tab.id);

        assert_eq!(reached(terminal.uuid()), Ok(terminal));
        assert_eq!(
            reached(file),
            Err(ControlRefusal::TabShowsAFile { id: file })
        );
        assert_eq!(
            reached(all_changes),
            Err(ControlRefusal::TabShowsAllChanges { id: all_changes })
        );
        assert_eq!(
            tab_to_split(&order(None, None), store.workspace(), Some(worktree.id()))
                .map(|tab| tab.id),
            Err(ControlRefusal::TabShowsAFile { id: file })
        );
    }

    #[test]
    fn a_split_in_a_worktree_elsewhere_mid_removal_is_refused_with_the_view_left_where_it_was() {
        let opened = a_pane_in_each_worktree();
        opened.cx.update(|cx| {
            let feature = &WorktreeId::new(FEATURE);
            let stage = Stage::RemovingWorktree {
                moves_to_trash: false,
            };
            begin_stage_for_test(feature, &ProjectId::new(REPOSITORY), "feat", stage, cx);
            let workspace = saved_workspace(cx).unwrap();
            let tab = workspace.tab_owning(opened.out_of_view).unwrap().id.uuid();

            let refusal = split_pane(&order(Some(tab), None), cx).err();

            assert_eq!(refusal, Some(not_ready(feature)));
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.sessions.len(), 2);
            let selected = workspace.selected_worktree_id.as_deref();
            assert_eq!(selected, Some(Path::new(REPOSITORY)));
        });
    }

    #[test]
    fn a_tab_or_pane_whose_agent_works_is_closed_only_when_forced() {
        type Close = fn(PaneId, bool, &mut App) -> Result<(), ControlRefusal>;
        let closes: [(&str, Close); 2] = [
            ("tabs close", |pane, force, cx| {
                let tab = saved_workspace(cx).unwrap().tab_owning(pane).unwrap().id;
                close_tab(tab.uuid(), force, cx)
            }),
            ("panes close", |pane, force, cx| {
                close_pane(pane.uuid(), force, cx)
            }),
        ];
        for (command, close) in closes {
            let mut opened = a_pane_in_each_worktree();
            let pane = opened.out_of_view;
            let working = multishell_daemon::SessionSummary {
                is_agent_working: true,
                ..Default::default()
            };
            opened.start_a_shell_in(pane, &working);
            let is_open = |cx: &App| saved_workspace(cx).unwrap().tab_owning(pane).is_some();

            opened.cx.update(|cx| {
                let refused = close(pane, false, cx);
                assert_eq!(refused, Err(ControlRefusal::AgentWorking {}), "{command}");
                assert!(is_open(cx), "{command}");
                assert_eq!(close(pane, true, cx), Ok(()), "{command}");
                assert!(!is_open(cx), "{command}");
            });
        }
    }
}
