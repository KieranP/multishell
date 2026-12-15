//! The helper's pane and tab requests: splitting, selecting, closing, moving
//! and resizing, as `panes` and `tabs` ask. See Docs/develop/rust-helper.md.

use std::path::Path;

use gpui::{App, Bounds, Pixels};
use multishell_core::model::tabs::{PaneNode, TabId, TabRef, TerminalTab};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::id::SessionId;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_core::store::WorkspaceStore;
use multishell_daemon::control::{ControlRefusal, ControlReply, SplitPaneOrder, wire_uuid};
use serde_json::json;
use uuid::Uuid;

use super::tab_descriptions::show_tab;
use super::{json_reply, main_window, no_window, not_ready, requested_agent, shown_reply};
use crate::agent_launch;
use crate::shared_settings::turned_to_selected_worktree;
use crate::tabs::{
    MINIMUM_PANE_LENGTH, PanePlace, SPLIT_DIVIDER_THICKNESS, ShareRefusal, share_refusal,
    split_room,
};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees;

fn refused(refusal: ControlRefusal) -> ControlReply {
    ControlReply::refused(refusal)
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
/// pane, as a debug helper run in a release app's tab; Swift's helper asked first.
fn calling_pane(order: &SplitPaneOrder, workspace: &SavedWorkspace) -> Option<SessionId> {
    let pane = SessionId::from_uuid(order.pane_id?);
    workspace.tab_owning(pane).is_some().then_some(pane)
}

/// The tab to split: the calling pane's, the one named, else the one in view.
fn tab_to_split(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
) -> Result<TerminalTab, ControlRefusal> {
    if let Some(tab) = calling_pane(order, workspace).and_then(|it| workspace.tab_owning(it)) {
        return Ok(tab.clone());
    }
    if let Some(tab) = order.tab_id {
        return terminal_tab(tab, workspace).cloned();
    }
    let shown = workspace
        .selected_worktree_id
        .as_ref()
        .and_then(|worktree| workspace.focused_group(worktree))
        .and_then(|group| workspace.shown_tab_ref(group))
        .ok_or(ControlRefusal::NothingInView {})?;
    terminal_tab(shown.id().uuid(), workspace).cloned()
}

/// The tab a split order may split, or Swift's refusal, checked in its order.
fn splittable_tab(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
    is_staged: impl Fn(&Path) -> bool,
) -> Result<TerminalTab, ControlRefusal> {
    let tab = tab_to_split(order, workspace)?;
    if is_staged(&tab.worktree_id) {
        return Err(not_ready(&tab.worktree_id));
    }
    Ok(tab)
}

/// The new pane takes the focus only in the tab in view, so a user coming
/// back to another keeps theirs.
pub(super) fn split_pane(order: &SplitPaneOrder, cx: &mut App) -> ControlReply {
    let Some(workspace) = saved_workspace(cx) else {
        return no_window();
    };
    let tab = match splittable_tab(order, workspace, |id| worktrees::stage_of(id, cx).is_some()) {
        Ok(tab) => tab,
        Err(refusal) => return refused(refusal),
    };
    if !worktrees::require_folder(&tab.worktree_id, cx) {
        return refused(not_ready(&tab.worktree_id));
    }
    let agent = match requested_agent(
        order.command.is_some(),
        order.agent_id.as_deref(),
        order.task.as_deref(),
        &tab.worktree_id,
        cx,
    ) {
        Ok(agent) => agent,
        Err(refusal) => return refused(refusal),
    };
    let Some(workspace) = saved_workspace(cx) else {
        return no_window();
    };
    let is_in_view = workspace.selected_worktree_id.as_ref() == Some(&tab.worktree_id)
        && workspace.active_tab(&tab.worktree_id).map(|it| it.id) == Some(tab.id);
    let target = calling_pane(order, workspace).unwrap_or(tab.focused_session_id);
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let command = order.command.clone();
    let task = order.task.clone();
    let axis = order.axis;
    let split = handle.update(cx, |workspace, _, cx| {
        workspace.tab_area_of(&tab.worktree_id, cx);
        match &agent {
            Some(agent) => {
                agent_launch::split_agent_pane(target, axis, agent, task.as_deref(), is_in_view, cx)
            }
            None => change(cx, |store| {
                store.split_pane(target, axis, command, is_in_view)
            })
            .flatten(),
        }
    });
    match split {
        Ok(Some(pane)) => json_reply(&json!({ "pane": wire_uuid::text(pane.uuid()) })),
        Ok(None) => refused(ControlRefusal::NoTab { id: tab.id.uuid() }),
        Err(_) => no_window(),
    }
}

pub(super) fn select_pane(id: Uuid, cx: &mut App) -> ControlReply {
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    match handle.update(cx, |workspace, _, cx| workspace.show_pane(id, cx)) {
        Ok(shown) => shown_reply(shown, ControlRefusal::NoPane { id }),
        Err(_) => no_window(),
    }
}

/// Refused over a working agent unless `force`, as quitting is.
pub(super) fn close_pane(id: Uuid, force: bool, cx: &mut App) -> ControlReply {
    let session = SessionId::from_uuid(id);
    if saved_workspace(cx)
        .and_then(|it| it.tab_owning(session))
        .is_none()
    {
        return refused(ControlRefusal::NoPane { id });
    }
    if !force && agent_launch::is_agent_working_in(&[session], cx) {
        return refused(ControlRefusal::AgentWorking {});
    }
    change(cx, |store| store.close_session(session));
    ControlReply::done()
}

pub(super) fn close_tab(id: Uuid, force: bool, cx: &mut App) -> ControlReply {
    let tab = TabId::from_uuid(id);
    let Some(found) = saved_workspace(cx).and_then(|it| it.tab_ref(tab)) else {
        return refused(ControlRefusal::NoTab { id });
    };
    let sessions = match found {
        TabRef::Terminal(terminal) => terminal.session_ids(),
        TabRef::AllChanges(_) | TabRef::File(_) => Vec::new(),
    };
    if !force && agent_launch::is_agent_working_in(&sessions, cx) {
        return refused(ControlRefusal::AgentWorking {});
    }
    change(cx, |store| store.close_tab(tab));
    ControlReply::done()
}

pub(super) fn move_tab(
    id: Uuid,
    placement: TabPlacement,
    anchor: Uuid,
    cx: &mut App,
) -> ControlReply {
    match change(cx, |store| moved_beside(store, id, placement, anchor)) {
        Some(Ok(())) => ControlReply::done(),
        Some(Err(refusal)) => refused(refusal),
        None => no_window(),
    }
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
    // A move that changes nothing, beside itself say, is done, as Swift's was.
    store.move_tab(tab, placement, other);
    Ok(())
}

pub(super) fn move_tab_to_new_group(id: Uuid, cx: &mut App) -> ControlReply {
    let tab = TabId::from_uuid(id);
    let Some(workspace) = saved_workspace(cx) else {
        return no_window();
    };
    let Some(group) = workspace.tab_ref(tab).map(|it| it.group_id()) else {
        return refused(ControlRefusal::NoTab { id });
    };
    if workspace.tabs_in_group(group).len() < 2 {
        return refused(ControlRefusal::OnlyTabInGroup { id });
    }
    let made = change(cx, |store| {
        store.move_tab_to_new_group(tab, TabPlacement::After, group)
    });
    match made.flatten() {
        Some(_) => ControlReply::done(),
        None => refused(ControlRefusal::TabNotMoved { id }),
    }
}

pub(super) fn move_tab_to_worktree(id: Uuid, worktree: &str, cx: &mut App) -> ControlReply {
    let tab = TabId::from_uuid(id);
    let Some(workspace) = saved_workspace(cx) else {
        return no_window();
    };
    let from = match terminal_tab(id, workspace) {
        Ok(tab) => tab.worktree_id.clone(),
        Err(refusal) => return refused(refusal),
    };
    let Some(to) =
        worktrees::worktree_with_control_id(workspace, worktree).map(|it| it.id().clone())
    else {
        return refused(ControlRefusal::NoWorktree {
            id: worktree.to_owned(),
        });
    };
    if from == to {
        return refused(ControlRefusal::TabAlreadyThere { id });
    }
    for busy in [&from, &to] {
        if worktrees::stage_of(busy, cx).is_some() {
            return refused(not_ready(busy));
        }
    }
    if !worktrees::require_folder(&to, cx) {
        return refused(not_ready(&to));
    }
    match change(cx, |store| store.move_tab_to_worktree(tab, &to)) {
        Some(true) => {
            turned_to_selected_worktree(cx);
            ControlReply::done()
        }
        _ => refused(ControlRefusal::TabNotMoved { id }),
    }
}

fn share_reply(refusal: ShareRefusal, shares: &[f64]) -> ControlReply {
    refused(match refusal {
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
    })
}

/// The width the groups share, from the area as last laid out.
fn group_room(worktree: &Path, count: usize, cx: &App) -> Option<f64> {
    let handle = main_window(cx)?;
    let workspace = handle.read(cx).ok()?;
    let (_, area) = workspace
        .tab_areas()
        .find(|(id, _)| id.as_path() == worktree)?;
    let width = f64::from(area.read(cx).width());
    (width > 0.0).then(|| split_room(width, count, f64::from(SPLIT_DIVIDER_THICKNESS)))
}

pub(super) fn resize_groups(worktree: &str, shares: &[f64], cx: &mut App) -> ControlReply {
    let Some(workspace) = saved_workspace(cx) else {
        return no_window();
    };
    let Some(id) =
        worktrees::worktree_with_control_id(workspace, worktree).map(|it| it.id().clone())
    else {
        return refused(ControlRefusal::NoWorktree {
            id: worktree.to_owned(),
        });
    };
    let count = workspace.groups_in(&id).count();
    if count == 0 {
        return refused(ControlRefusal::NoGroups {
            id: worktree.to_owned(),
        });
    }
    if let Some(refusal) = share_refusal(shares, count, group_room(&id, count, cx)) {
        return share_reply(refusal, shares);
    }
    change(cx, |store| store.set_group_weights(shares, &id));
    ControlReply::done()
}

/// The sides' lengths along `axis` as drawn, summed so the dividers between
/// them are left out; `None` where a pane is not drawn now.
fn drawn_length(sides: &[PaneNode], axis: SplitAxis, cx: &App) -> Option<f64> {
    let handle = main_window(cx)?;
    let workspace = handle.read(cx).ok()?;
    let mut total = 0.0;
    for side in sides {
        let frames: Vec<Bounds<Pixels>> = side
            .session_ids()
            .into_iter()
            .map(|id| match workspace.place_of_pane(id.uuid(), cx) {
                PanePlace::Shown(bounds) => bounds,
                PanePlace::Nowhere | PanePlace::OffScreen => None,
            })
            .collect::<Option<_>>()?;
        let span = frames
            .iter()
            .skip(1)
            .fold(*frames.first()?, |span, frame| span.union(frame));
        total += f64::from(match axis {
            SplitAxis::Horizontal => span.size.width,
            SplitAxis::Vertical => span.size.height,
        });
    }
    Some(total)
}

pub(super) fn resize_split(
    tab: Uuid,
    path: &[usize],
    shares: &[f64],
    cx: &mut App,
) -> ControlReply {
    let found = match reach_terminal_tab(tab, cx) {
        Ok(found) => found.clone(),
        Err(refusal) => return refused(refusal),
    };
    let Some((axis, children)) = found.root.split_at(path) else {
        return refused(ControlRefusal::NoSplit {
            id: tab,
            path: path.to_vec(),
        });
    };
    let length = drawn_length(children, axis, cx);
    if let Some(refusal) = share_refusal(shares, children.len(), length) {
        return share_reply(refusal, shares);
    }
    change(cx, |store| store.set_split_weights(shares, path, found.id));
    show_tab(tab, cx)
}

pub(super) fn rename_tab(id: Uuid, title: Option<&str>, cx: &mut App) -> ControlReply {
    let (tab, worktree) = match reach_terminal_tab(id, cx) {
        Ok(tab) => (tab.id, tab.worktree_id.clone()),
        Err(refusal) => return refused(refusal),
    };
    let renamed_in_its_area = main_window(cx).and_then(|handle| {
        handle
            .update(cx, |workspace, window, cx| {
                let (_, area) = workspace.tab_areas().find(|(id, _)| **id == worktree)?;
                let area = area.clone();
                area.update(cx, |area, cx| {
                    area.rename_from_helper(tab, title, window, cx);
                });
                Some(())
            })
            .ok()
            .flatten()
    });
    if renamed_in_its_area.is_none() {
        change(cx, |store| store.set_custom_title(tab, title));
    }
    ControlReply::done()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::StateFile;

    use super::*;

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

        let split = splittable_tab(&unknown, store.workspace(), |_| false);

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
            tab_to_split(&order(None, None), store.workspace()).map(|tab| tab.id),
            Err(ControlRefusal::TabShowsAFile { id: file })
        );
    }
}
